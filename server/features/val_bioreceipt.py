"""BioReceipt adapter: find a minimal set of contradictory linear assertions about a model.

Port of the idea in davidson/biorecepit (which needs z3 + sympy, unavailable here). Assertions come from
the model (parameter values, species initial values, compartment sizes, linear assignment rules and initial
assignments, read from the SBML that tellurium_nitro exports) plus user-supplied ones in the payload:
  {"assertions": [{"id": "sum", "expr": "A + B == 70", "source": "lab notebook p.3"}]}
Feasibility is a linear program (scipy.optimize.linprog, HiGHS, floating point). When infeasible, a
deletion filter yields one inclusion-minimal infeasible subset (a "core": these cannot all hold together;
it does not say which one is wrong).
"""
import ast
import math
import re
import time
import xml.etree.ElementTree as ET

import numpy as np
from scipy.optimize import linprog

TOOL = {"id": "bioreceipt", "name": "BioReceipt",
        "question": "Do the model's values, linear rules and stated assertions contradict each other?",
        "inputs": ["model"], "status": "port"}

LIMITATIONS = [
    "Linear fragment only: nonlinear rules and assertions are listed as not analysed, never approximated.",
    "No dynamics: rate rules, reactions, events and delays are not encoded; a model can be dynamically impossible and still pass.",
    "Floating-point LP (HiGHS) with tolerance ~1e-9, not exact rational arithmetic as in the original BioReceipt.",
    "One deletion-minimal core is reported; other, alternative cores may exist (no MUS enumeration).",
    "A core says these assertions cannot all hold; it does not say which one is wrong.",
    "Conservation laws and unit consistency from the original tool are not ported.",
]


class NonLinear(Exception):
    pass


# Linear expressions are dicts {symbol: coef, "": constant}.
def _add(a, b, s=1.0):
    out = dict(a)
    for k, v in b.items():
        out[k] = out.get(k, 0.0) + s * v
    return out


def _scale(a, c):
    return {k: v * c for k, v in a.items()}


def _const(a):
    return all(k == "" for k in a)


def _mul(a, b):
    if _const(a):
        return _scale(b, a.get("", 0.0))
    if _const(b):
        return _scale(a, b.get("", 0.0))
    raise NonLinear("product of variables")


def _div(a, b):
    if not _const(b) or b.get("", 0.0) == 0:
        raise NonLinear("division by a variable or zero")
    return _scale(a, 1.0 / b[""])


# ---- user expressions (Python-like syntax, parsed with ast, never eval'd) ----
_OPS = {ast.Eq: "eq", ast.LtE: "le", ast.GtE: "ge", ast.Lt: "lt", ast.Gt: "gt"}


def _lin_ast(n):
    if isinstance(n, ast.Constant) and isinstance(n.value, (int, float)) and not isinstance(n.value, bool):
        return {"": float(n.value)}
    if isinstance(n, ast.Name):
        return {n.id: 1.0}
    if isinstance(n, ast.UnaryOp) and isinstance(n.op, (ast.USub, ast.UAdd)):
        v = _lin_ast(n.operand)
        return _scale(v, -1.0) if isinstance(n.op, ast.USub) else v
    if isinstance(n, ast.BinOp):
        a, b = _lin_ast(n.left), _lin_ast(n.right)
        if isinstance(n.op, ast.Add):
            return _add(a, b)
        if isinstance(n.op, ast.Sub):
            return _add(a, b, -1.0)
        if isinstance(n.op, ast.Mult):
            return _mul(a, b)
        if isinstance(n.op, ast.Div):
            return _div(a, b)
    raise NonLinear(f"unsupported term {ast.dump(n)[:60]}")


def parse_assertion(expr):
    """'A + B == 70' -> list of atoms (lhs - rhs) REL 0, each atom = (linear dict, rel). Chains allowed."""
    src = re.sub(r"(?<![<>=!])=(?!=)", "==", expr.strip())  # accept a single '=' too
    try:
        tree = ast.parse(src, mode="eval").body
    except SyntaxError as e:
        raise ValueError(f"cannot parse: {e.msg}")
    if not isinstance(tree, ast.Compare):
        raise ValueError("not a relation (use ==, <=, >=, <, >)")
    atoms, left = [], tree.left
    for op, right in zip(tree.ops, tree.comparators):
        if type(op) not in _OPS:
            raise ValueError("unsupported relation")
        atoms.append((_add(_lin_ast(left), _lin_ast(right), -1.0), _OPS[type(op)]))
        left = right
    return atoms


# ---- model extraction from SBML (stdlib XML) ----
def _local(tag):
    return tag.rsplit("}", 1)[-1]


def _lin_mathml(n):
    t = _local(n.tag)
    if t == "math":
        return _lin_mathml(list(n)[0])
    if t == "ci":
        return {n.text.strip(): 1.0}
    if t == "cn":
        parts = [p.strip() for p in n.itertext() if p.strip()]
        kind = n.get("type", "real")
        if kind == "e-notation":
            return {"": float(parts[0]) * 10 ** float(parts[1])}
        if kind == "rational":
            return {"": float(parts[0]) / float(parts[1])}
        return {"": float(parts[0])}
    if t in ("pi", "exponentiale"):
        return {"": math.pi if t == "pi" else math.e}
    if t == "apply":
        op, *args = list(n)
        op, vals = _local(op.tag), [_lin_mathml(a) for a in args]
        if op == "plus":
            out = {}
            for v in vals:
                out = _add(out, v)
            return out
        if op == "minus":
            return _scale(vals[0], -1.0) if len(vals) == 1 else _add(vals[0], vals[1], -1.0)
        if op == "times":
            out = {"": 1.0}
            for v in vals:
                out = _mul(out, v)
            return out
        if op == "divide":
            return _div(vals[0], vals[1])
        raise NonLinear(f"MathML <{op}>")
    raise NonLinear(f"MathML <{t}>")


def extract_model(sbml):
    """Return (assertions, symbols, notAnalysed). Each assertion: {id, expr, category, source, atoms}."""
    root = ET.fromstring(sbml)
    found, symbols, skipped = [], set(), []
    sizes = {}
    by = lambda name: [e for e in root.iter() if _local(e.tag) == name]

    def add(aid, sym, val, category, loc):
        found.append({"id": aid, "expr": f"{sym} == {val:g}", "category": category,
                      "source": f"model {loc}", "atoms": [({sym: 1.0, "": -float(val)}, "eq")]})

    for c in by("compartment"):
        symbols.add(c.get("id"))
        if c.get("size") is not None:
            sizes[c.get("id")] = float(c.get("size"))
            add(f"value:{c.get('id')}", c.get("id"), float(c.get("size")), "compartment_size",
                f"compartment {c.get('id')} size")
    for p in by("parameter"):
        symbols.add(p.get("id"))
        if p.get("value") is not None:
            add(f"value:{p.get('id')}", p.get("id"), float(p.get("value")), "parameter_value",
                f"parameter {p.get('id')} value")
    for s in by("species"):
        sid = s.get("id")
        symbols.add(sid)
        conc_basis = s.get("hasOnlySubstanceUnits") != "true"
        if s.get("initialConcentration") is not None:
            v = float(s.get("initialConcentration"))
            if not conc_basis:
                size = sizes.get(s.get("compartment"))
                if size is None:
                    skipped.append(f"init:{sid} (substance-only species with unknown compartment size)")
                    continue
                v *= size
            add(f"init:{sid}", sid, v, "initial_value", f"species {sid} initial value")
        elif s.get("initialAmount") is not None:
            v = float(s.get("initialAmount"))
            if conc_basis:
                size = sizes.get(s.get("compartment"))
                if not size:
                    skipped.append(f"init:{sid} (amount with unknown compartment size)")
                    continue
                v /= size
            add(f"init:{sid}", sid, v, "initial_value", f"species {sid} initial value")

    for tag, prefix, cat in (("assignmentRule", "rule", "assignment_rule"),
                             ("initialAssignment", "initassign", "initial_assignment")):
        for r in by(tag):
            var = r.get("variable") or r.get("symbol")
            math_el = next((c for c in r if _local(c.tag) == "math"), None)
            try:
                rhs = _lin_mathml(math_el)
            except (NonLinear, IndexError, ValueError, AttributeError) as e:
                skipped.append(f"{prefix}:{var} ({e})")
                continue
            terms = " + ".join(f"{v:g}*{k}" for k, v in rhs.items() if k) or ""
            c = rhs.get("", 0.0)
            shown = (terms + (f" + {c:g}" if c else "")) if terms else f"{c:g}"
            sep = ":=" if tag == "assignmentRule" else "= (at t0)"
            found.append({"id": f"{prefix}:{var}", "expr": f"{var} {sep} {shown}", "category": cat,
                          "source": f"model {tag} for {var}", "atoms": [(_add({var: 1.0}, rhs, -1.0), "eq")]})
    for r in by("rateRule"):
        skipped.append(f"rate rule d{r.get('variable')}/dt (differential, not algebraic)")
    return found, symbols, skipped


# ---- feasibility ----
def feasible(assertions):
    """True / False / None (unknown). Strict inequalities via a bounded slack t that must be > 0."""
    rows = [(lin, rel) for a in assertions for lin, rel in a["atoms"]]
    if not rows:
        return True
    syms = sorted({k for lin, _ in rows for k in lin if k})
    col = {s: i for i, s in enumerate(syms)}
    n = len(syms) + 1  # last var = strict slack t in [0, 1]
    A_ub, b_ub, A_eq, b_eq = [], [], [], []
    strict = False
    for lin, rel in rows:
        r = np.zeros(n)
        for k, v in lin.items():
            if k:
                r[col[k]] = v
        c = -lin.get("", 0.0)  # sum(coef*x) REL c
        if rel == "eq":
            A_eq.append(r); b_eq.append(c)
            continue
        if rel in ("ge", "gt"):
            r, c = -r, -c
        if rel in ("lt", "gt"):
            r[-1] = 1.0
            strict = True
        A_ub.append(r); b_ub.append(c)
    obj = np.zeros(n); obj[-1] = -1.0
    res = linprog(obj, A_ub=np.array(A_ub) if A_ub else None, b_ub=b_ub or None,
                  A_eq=np.array(A_eq) if A_eq else None, b_eq=b_eq or None,
                  bounds=[(None, None)] * (n - 1) + [(0, 1)], method="highs")
    if res.status == 2:
        return False
    if res.status != 0:
        return None
    return (res.x[-1] > 1e-9) if strict else True


def deletion_core(assertions, cancelled=lambda: False):
    """Deletion filter: drop each assertion whose removal keeps the set infeasible. Result is inclusion-minimal."""
    core = list(assertions)
    for a in list(assertions):
        if cancelled():
            return core, False
        trial = [b for b in core if b is not a]
        if feasible(trial) is False:
            core = trial
    return core, True


def run(ctx, payload):
    t0 = time.time()
    payload = payload or {}
    findings = []
    model_items, symbols, skipped = [], None, []
    if ctx.source:
        try:
            model_items, symbols, skipped = extract_model(ctx.model().getSBML())
        except Exception as e:  # report, never fabricate
            return {"tool": "bioreceipt", "verdict": "error", "summary": f"Could not read the model: {e}",
                    "findings": [], "limitations": LIMITATIONS, "runtimeSec": time.time() - t0}

    user_items = []
    for i, u in enumerate(payload.get("assertions") or []):
        aid = str(u.get("id") or f"user{i + 1}")
        expr = u.get("expr") or u.get("expression") or ""
        try:
            atoms = parse_assertion(expr)
        except (ValueError, NonLinear) as e:
            findings.append({"severity": "warning", "message": f"Assertion {aid} '{expr}' rejected: {e}",
                             "where": aid, "evidence": {}})
            continue
        unknown = sorted({k for lin, _ in atoms for k in lin if k} - symbols) if symbols is not None else []
        if unknown:
            findings.append({"severity": "warning", "where": aid, "evidence": {"unknown": unknown},
                             "message": f"Assertion {aid} '{expr}' rejected: unknown symbol(s) {', '.join(unknown)}"})
            continue
        user_items.append({"id": f"claim:{aid}", "expr": expr, "category": "user_assertion",
                           "source": str(u.get("source") or "user-supplied, no source given"), "atoms": atoms})

    allitems = model_items + user_items
    for s in skipped:
        findings.append({"severity": "info", "message": f"Not analysed: {s}", "where": None, "evidence": {}})
    base = {"tool": "bioreceipt", "limitations": LIMITATIONS}
    counts = {"model": len(model_items), "user": len(user_items), "notAnalysed": len(skipped)}

    ok = feasible(allitems)
    if ok is None:
        return {**base, "verdict": "inconclusive", "findings": findings, "runtimeSec": time.time() - t0,
                "summary": f"LP solver could not decide feasibility of {len(allitems)} assertions.", "counts": counts}
    if ok:
        return {**base, "verdict": "pass", "findings": findings, "runtimeSec": time.time() - t0, "counts": counts,
                "summary": f"{len(allitems)} linear assertions ({len(user_items)} user-supplied) are jointly satisfiable."}

    core, complete = deletion_core(allitems, lambda: ctx.cancelled)
    public = [{k: a[k] for k in ("id", "expr", "category", "source")} for a in core]
    lines = "; ".join(f"{a['id']}: {a['expr']}" for a in core)
    findings.insert(0, {"severity": "error", "where": ", ".join(a["id"] for a in core),
                        "message": f"These {len(core)} assertions cannot all hold: {lines}",
                        "evidence": {"core": public, "minimality": "inclusion-minimal (deletion filter)" if complete
                                     else "not minimal (cancelled)"}})
    out = {**base, "verdict": "fail", "findings": findings, "runtimeSec": time.time() - t0, "counts": counts,
           "summary": f"Contradiction: {len(core)} of {len(allitems)} assertions cannot hold together ({lines})."}
    if not complete:
        out["cancelled"] = True
    return out


HANDLERS = {"val.bioreceipt.run": run}
