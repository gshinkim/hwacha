"""Rate-law checker (Check > Check Rate Laws), a Python port of Iridium's ModelCheckerLib (Delphi, MIT,
UW Sauro Lab; reference/src/ModelCheckerLib). Read its README for the design; the rules kept here:

* The laws are data: server/features/ratelaws/*.json (the 18 built-ins, extracted verbatim from
  RateLaw.BuiltInLaws.pas), then ~/Library/Application Support/Hwacha/ratelaws/*.json (user layer,
  overrides by id). Every entry is validated on load; one that fails its own invariants (R015) does not take part.
* Structural pass: canonicalise writing (not algebra: like terms in a sum are NOT collected, products are NOT
  distributed over sums), bind roles by shape first and names last, then classify the tree diff (S003..S017).
* Behavioural pass (opt-in): sample the bound rate law over a grid and test the law's declared invariants
  (D001..D007), compare it numerically with the law (D006/D008), and evaluate every rate at t0 (D101).
  Every D finding carries a witness: the exact values where the claim broke.
* "Nothing was checked" and "nothing was wrong" never look alike: the report lists the passes that ran and
  the laws applied, and is "inconclusive" when no reaction matched a law.

Handler: val.ratelaws.run {behavioural?: bool} -> Report (docs/CONTRACTS.md) + passes/associations/registry.
"""
import ast
import glob
import itertools
import json
import keyword
import math
import os
import re
import time
import xml.etree.ElementTree as ET
from functools import lru_cache

import numpy as np

TOOL = {"id": "ratelaws", "name": "Check rate laws",
        "question": "Is each reaction's kinetic law a correctly written instance of a known rate law?",
        "inputs": ["model"], "status": "port"}

BUILTIN_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "ratelaws")
USER_DIR = os.path.expanduser("~/Library/Application Support/Hwacha/ratelaws")

FLOOR, MARGIN, AMBIGUITY_CEILING = 0.55, 0.05, 0.25      # RateLaw.Associate.pas
MAX_BINDINGS = 20000                                      # ponytail: brute-force binder; prune if laws get wide
GRID_CAP = 300                                            # sampled parameter combinations per invariant
BUILTIN_SYMBOLS = {"time", "pi", "exponentiale", "avogadro", "inf", "INF", "NaN", "true", "false"}
INVARIANT_TYPES = {"zero_at", "value_at", "zero_at_any_zero", "nonnegative", "monotonic", "limit",
                   "bounded_above", "sigmoidal", "symmetric", "homogeneous"}
INHIBITOR_SBO, ACTIVATOR_SBO = {"SBO:0000020"}, {"SBO:0000459", "SBO:0000461", "SBO:0000013", "SBO:0000021"}


# ---------------------------------------------------------------- expression trees
# A node is a tuple: ("n", value) | ("id", name) | (kind, (children...)) with kind in
# add mul pow (canonical and raw), sub div neg (raw only), "fn:<name>". Tuples are hashable, so cached.

_KW = set(keyword.kwlist)


def parse(text):
    """Antimony infix -> raw tree. ^ binds tighter than unary minus and is right-associative, as in Python's **."""
    s = text.replace("^", "**")
    s = re.sub(r"[A-Za-z_]\w*", lambda m: "kw__" + m.group(0) if m.group(0) in _KW else m.group(0), s)
    return _conv(ast.parse(s.strip(), mode="eval").body)


def _unkw(name):
    return name[4:] if name.startswith("kw__") else name


def _conv(n):
    if isinstance(n, ast.Constant) and isinstance(n.value, (int, float)) and not isinstance(n.value, bool):
        return ("n", float(n.value))
    if isinstance(n, ast.Name):
        return ("id", _unkw(n.id))
    if isinstance(n, ast.UnaryOp) and isinstance(n.op, (ast.USub, ast.UAdd)):
        return ("neg", (_conv(n.operand),)) if isinstance(n.op, ast.USub) else _conv(n.operand)
    if isinstance(n, ast.BinOp):
        op = {ast.Add: "add", ast.Sub: "sub", ast.Mult: "mul", ast.Div: "div", ast.Pow: "pow"}.get(type(n.op))
        if op:
            return (op, (_conv(n.left), _conv(n.right)))
    if isinstance(n, ast.Call) and isinstance(n.func, ast.Name) and not n.keywords:
        return ("fn:" + _unkw(n.func.id), tuple(_conv(a) for a in n.args))
    raise ValueError(f"unsupported construct {type(n).__name__}")


def kids(t):
    return () if t[0] in ("n", "id") else t[1]


@lru_cache(maxsize=200000)
def sig(t):
    """Canonical signature: a total order independent of hashing (README invariant 6)."""
    if t[0] == "n":
        return format(t[1], ".12g")
    if t[0] == "id":
        return t[1]
    return t[0] + "(" + ",".join(sig(c) for c in t[1]) + ")"


@lru_cache(maxsize=200000)
def size(t):
    return 1 + sum(size(c) for c in kids(t))


def idents(t, out=None):
    out = [] if out is None else out
    if t[0] == "id":
        out.append(t[1])
    for c in kids(t):
        idents(c, out)
    return out


def rename(t, m):
    if t[0] == "id":
        return ("id", m.get(t[1], t[1]))
    if t[0] == "n":
        return t
    return (t[0], tuple(rename(c, m) for c in t[1]))


N1, N0 = ("n", 1.0), ("n", 0.0)


@lru_cache(maxsize=200000)
def canon(t):
    k = t[0]
    if k in ("n", "id"):
        return t
    c = t[1]
    if k == "neg":
        return canon(("mul", (("n", -1.0), c[0])))
    if k == "sub":
        return canon(("add", (c[0], ("mul", (("n", -1.0), c[1])))))
    if k == "div":
        return canon(("mul", (c[0], ("pow", (c[1], ("n", -1.0))))))
    if k in ("pow", "fn:pow") and len(c) == 2:
        return _pow(canon(c[0]), canon(c[1]))
    if k == "add":
        return _add([canon(x) for x in c])
    if k == "mul":
        return _mul([canon(x) for x in c])
    return (k, tuple(canon(x) for x in c))


def _pow(b, e):
    if e == N1:
        return b
    if e == N0 or b == N1:
        return N1
    if b[0] == "n" and e[0] == "n" and (b[1] > 0 or float(e[1]).is_integer()):
        try:
            v = b[1] ** e[1]
            if isinstance(v, float) and math.isfinite(v):
                return ("n", v)
        except (OverflowError, ZeroDivisionError):
            pass
    if b[0] == "pow":                        # powers ARE collected: (x^a)^b = x^(a*b)
        return _pow(b[1][0], _mul([b[1][1], e]))
    if b[0] == "mul":                        # (a*b)^e = a^e * b^e  (not distribution over a sum)
        return _mul([_pow(f, e) for f in b[1]])
    return ("pow", (b, e))


def _add(items):
    flat = []
    for x in items:
        flat.extend(x[1] if x[0] == "add" else [x])
    total = sum(x[1] for x in flat if x[0] == "n")
    rest = [x for x in flat if x[0] != "n"]  # like terms deliberately NOT collected (Km + Km stays visible)
    if total != 0 or not rest:
        rest.append(("n", float(total)))
    return rest[0] if len(rest) == 1 else ("add", tuple(sorted(rest, key=sig)))


def _mul(items):
    flat = []
    for x in items:
        flat.extend(x[1] if x[0] == "mul" else [x])
    coef, groups = 1.0, {}
    for x in flat:
        if x[0] == "n":
            coef *= x[1]
            continue
        base, exp = (x[1][0], x[1][1]) if x[0] == "pow" else (x, N1)
        groups.setdefault(sig(base), (base, []))[1].append(exp)
    if coef == 0:
        return N0
    factors = []
    for base, exps in groups.values():
        f = _pow(base, exps[0] if len(exps) == 1 else _add(exps))
        if f[0] == "n":
            coef *= f[1]
        else:
            factors.extend(f[1] if f[0] == "mul" else [f])
    if coef != 1 or not factors:
        factors.append(("n", coef))
    return factors[0] if len(factors) == 1 else ("mul", tuple(sorted(factors, key=sig)))


def _fmt(v):
    return format(v, ".6g")


def infix(t, prec=0):
    """Readable printer for both raw and canonical trees."""
    k, out, p = t[0], None, 4
    if k == "n":
        out, p = _fmt(t[1]), (2 if t[1] < 0 else 4)
    elif k == "id":
        out = t[1]
    elif k in ("add", "sub"):
        parts = [infix(t[1][0], 1)]
        for c in t[1][1:]:
            if k == "sub":
                parts.append("- " + infix(c, 2))
            elif c[0] == "mul" and c[1][0] == ("n", -1.0):
                parts.append("- " + infix(_mul(list(c[1][1:])), 2))
            elif c[0] == "n" and c[1] < 0:
                parts.append("- " + _fmt(-c[1]))
            else:
                parts.append("+ " + infix(c, 1))
        out, p = " ".join(parts), 1
    elif k == "mul":
        num = [f for f in t[1] if not (f[0] == "pow" and f[1][1][0] == "n" and f[1][1][1] < 0)]
        den = [_pow(f[1][0], ("n", -f[1][1][1])) for f in t[1] if f not in num]
        if num and num[0] == ("n", -1.0):
            s = "-" + ("*".join(infix(f, 3) for f in num[1:]) or "1")
        else:
            s = "*".join(infix(f, 2) for f in num) or "1"
        if den:
            s += "/" + (infix(den[0], 3) if len(den) == 1 else "(" + "*".join(infix(f, 2) for f in den) + ")")
        out, p = s, 2
    elif k == "div":
        out, p = infix(t[1][0], 2) + "/" + infix(t[1][1], 3), 2
    elif k == "neg":
        out, p = "-" + infix(t[1][0], 3), 2
    elif k == "pow":
        out, p = infix(t[1][0], 4) + "^" + infix(t[1][1], 4), 3
    else:
        out = k[3:] + "(" + ", ".join(infix(c) for c in t[1]) + ")"
    return "(" + out + ")" if p < prec else out


# ---------------------------------------------------------------- diff and cost (RateLaw.Diff.pas)

def _comm(t):
    return t[0] in ("add", "mul")


def _unmatched(a, b):
    left_b = list(b)
    left_a = []
    for x in a:
        s = sig(x)
        for j, y in enumerate(left_b):
            if sig(y) == s:
                del left_b[j]
                break
        else:
            left_a.append(x)
    return left_a, left_b


def diff_trees(m, e, mp=None, ep=None, in_exp=False, out=None):
    out = [] if out is None else out
    if sig(m) == sig(e):
        return out
    D = lambda kind, a, b, pa, pb: out.append({"kind": kind, "model": a, "expect": b, "mparent": pa, "eparent": pb})
    if m[0] != e[0]:
        # x against x^a (or the reverse) is a missing or extra power, not a different operator.
        bare_power = (m[0] == "pow" and sig(m[1][0]) == sig(e)) or (e[0] == "pow" and sig(e[1][0]) == sig(m))
        D("exponent" if in_exp or bare_power else "operator", m, e, mp, ep)
    elif in_exp and m[0] in ("id", "n"):
        D("exponent", m, e, mp, ep)
    elif m[0] == "id":
        D("ident", m, e, mp, ep)
    elif m[0] == "n":
        D("literal", m, e, mp, ep)
    elif m[0] == "pow":
        diff_trees(m[1][0], e[1][0], m, e, in_exp, out)
        diff_trees(m[1][1], e[1][1], m, e, True, out)
    elif _comm(m):
        ma, eb = _unmatched(m[1], e[1])
        if len(ma) == 1 and len(eb) == 1:
            if sum(sig(c) == sig(ma[0]) for c in m[1]) > 1:
                D("duplicate", ma[0], eb[0], m, e)
            else:
                diff_trees(ma[0], eb[0], m, e, in_exp, out)
        else:
            for x in ma:
                D("extra", x, None, m, e)
            for x in eb:
                D("missing", None, x, m, e)
    elif len(m[1]) != len(e[1]):
        D("arity", m, e, mp, ep)
    else:
        for a, b in zip(m[1], e[1]):
            diff_trees(a, b, m, e, in_exp, out)
    return out


def _align_cost(a, b):
    ma, eb = _unmatched(kids(a), kids(b))
    cost = 0
    while ma and eb:
        costs = [_subtree_cost(ma[0], y) for y in eb]
        j = int(np.argmin(costs))
        cost += costs[j]
        ma.pop(0)
        eb.pop(j)
    return cost + sum(size(x) for x in ma) + sum(size(x) for x in eb)


@lru_cache(maxsize=200000)
def _subtree_cost(a, b):
    if sig(a) == sig(b):
        return 0
    if a[0] != b[0]:
        if not kids(a) or not kids(b):
            return max(size(a), size(b))
        return 1 + _align_cost(a, b)
    if not kids(a):
        return 1
    if _comm(a):
        return _align_cost(a, b)
    if len(a[1]) != len(b[1]):
        return 1 + _align_cost(a, b)
    return sum(_subtree_cost(x, y) for x, y in zip(a[1], b[1]))


def diff_cost(m, e):
    if sig(m) == sig(e):
        return 0.0
    return min(1.0, 2.0 * _subtree_cost(m, e) / (size(m) + size(e)))


def same_child_multiset(a, b):
    return a is not None and b is not None and bool(kids(a)) and \
        sorted(map(sig, kids(a))) == sorted(map(sig, kids(b)))


# ---------------------------------------------------------------- numeric evaluation (total: never raises on maths)

class Unevaluable(Exception):
    pass


_FN = {"exp": np.exp, "ln": np.log, "log": np.log, "log10": np.log10, "sqrt": np.sqrt, "abs": np.abs,
       "sin": np.sin, "cos": np.cos, "tan": np.tan, "floor": np.floor, "ceil": np.ceil}


def evaluate(t, env):
    k = t[0]
    if k == "n":
        return np.float64(t[1])
    if k == "id":
        if t[1] in env:
            return env[t[1]]
        if t[1] == "pi":
            return np.float64(np.pi)
        if t[1] == "exponentiale":
            return np.float64(np.e)
        raise Unevaluable(f'no value for "{t[1]}"')
    a = [evaluate(c, env) for c in t[1]]
    if k == "add":
        return sum(a[1:], a[0])
    if k == "mul":
        r = a[0]
        for x in a[1:]:
            r = r * x
        return r
    if k == "sub":
        return a[0] - a[1]
    if k == "div":
        return a[0] / a[1]
    if k == "neg":
        return -a[0]
    if k in ("pow", "fn:pow") and len(a) == 2:
        return np.power(a[0], a[1])
    if k in ("fn:min", "fn:max") and a:
        return (np.minimum if k == "fn:min" else np.maximum).reduce(np.broadcast_arrays(*a))
    if k == "fn:log" and len(a) == 2:                 # SBML log(base, x)
        return np.log(a[1]) / np.log(a[0])
    if k[3:] in _FN and len(a) == 1:
        return _FN[k[3:]](a[0])
    raise Unevaluable(f"{k[3:]}() is not evaluated by the checker")


def ev(t, env):
    with np.errstate(all="ignore"):
        return np.asarray(evaluate(t, env), dtype=float)


@lru_cache(maxsize=4096)
def _parse_cached(text):
    return parse(str(text))


# ---------------------------------------------------------------- registry

def _role_values(law, role, sweep):
    spec = law.get("sampling", {}).get(role)
    info = law["roles"].get(role, {"kind": "species"})
    if spec:
        lo, hi = (float(x) for x in spec["range"])
        n, scale = int(spec.get("n", 8)), spec.get("scale", "log")
    elif info.get("kind") == "species":
        lo, hi, n, scale = 1e-3, 1e3, 64, "log"
    else:
        lo, hi, n, scale = 1e-2, 1e2, 4, "log"
    n = max(n, 2) if sweep else min(n, 6)
    v = np.logspace(math.log10(lo), math.log10(hi), n) if scale == "log" else np.linspace(lo, hi, n)
    return np.unique(np.round(v)) if info.get("integer") else v


def _grid(law, roles, rng, sweep=None):
    """env: each non-swept role a (K,1) column of sampled combinations, the swept role a (1,M) row."""
    others = [r for r in roles if r != sweep]
    vals = [_role_values(law, r, False) for r in others]
    total = int(np.prod([len(v) for v in vals])) if vals else 1
    if total <= GRID_CAP:
        cols = list(zip(*itertools.product(*vals))) if vals else []
    else:
        cols = [v[rng.integers(len(v), size=GRID_CAP)] for v in vals]
    k = len(cols[0]) if cols else 1
    env = {r: np.asarray(c, dtype=float).reshape(k, 1) for r, c in zip(others, cols)}
    if sweep:
        env[sweep] = _role_values(law, sweep, True).reshape(1, -1)
    return env


def _witness(env, idx, shape, names):
    out = {}
    for r in names:
        if r in env:
            out[r] = float(np.broadcast_to(env[r], shape)[idx])
    return out


def _vars(inv, family):
    vs = inv.get("vars") or ([inv["var"]] if "var" in inv else [])
    return [s for v in vs for s in family.get(v, [v])]


def _when_mask(inv, env, shape):
    w = inv.get("when")
    if not w:
        return np.ones(shape, bool)
    m = re.match(r"(.+?)(>=|<=|==|!=|>|<)(.+)", w)
    a, b = ev(_parse_cached(m.group(1)), env), ev(_parse_cached(m.group(3)), env)
    op = {">=": np.greater_equal, "<=": np.less_equal, "==": np.equal, "!=": np.not_equal,
          ">": np.greater, "<": np.less}[m.group(2)]
    return np.broadcast_to(op(a, b), shape)


def check_invariants(f, law, roles, family, base_env):
    """Probe each declared invariant of `law` against f(env) -> rate. Returns [(code, message, witness)]."""
    rng = np.random.default_rng(0)
    out = []

    def fail(code, msg, env, idx, shape):
        out.append((code, msg, _witness(env, idx, shape, roles)))

    def first(mask):
        return np.unravel_index(int(np.argmax(mask)), mask.shape)

    def at_point(point, equals, inv, label):
        env = {**base_env, **_grid(law, [r for r in roles if r not in point], rng)}
        for r, expr in point.items():
            env[r] = ev(_parse_cached(expr), env)
        v = ev(f, env)
        shape = np.broadcast_shapes(v.shape, *(np.shape(x) for x in env.values()))
        v = np.broadcast_to(v, shape)
        t = np.broadcast_to(ev(_parse_cached(equals), env), shape) if equals is not None else np.zeros(shape)
        ok = _when_mask(inv, env, shape)
        bad_nan = ok & ~np.isfinite(v)
        bad = ok & np.isfinite(v) & (np.abs(v - t) > 1e-6 * np.abs(t) + 1e-9)
        if bad_nan.any():
            fail("D001", f"the rate law cannot be evaluated at {label}", env, first(bad_nan), shape)
        elif bad.any():
            i = first(bad)
            fail("D005", f"the rate is {_fmt(v[i])} at {label}, where the law promises "
                         f"{equals if equals is not None else '0'} ({_fmt(t[i])})", env, i, shape)

    def swept(var, inv):
        env = {**base_env, **_grid(law, roles, rng, sweep=var)}
        v = ev(f, env)
        shape = np.broadcast_shapes(v.shape, env[var].shape, *(np.shape(x) for x in env.values()))
        return env, np.broadcast_to(v, shape), shape, _when_mask(inv, env, shape)

    for inv in law.get("invariants", []):
        typ = inv["type"]
        try:
            if typ == "zero_at":
                at_point(inv["point"], None, inv, ", ".join(f"{k} = {v}" for k, v in inv["point"].items()))
            elif typ == "value_at":
                at_point(inv["point"], inv["equals"], inv, ", ".join(f"{k} = {v}" for k, v in inv["point"].items()))
            elif typ == "zero_at_any_zero":
                for var in _vars(inv, family):
                    at_point({var: "0"}, None, inv, f"{var} = 0")
            elif typ == "nonnegative":
                env = {**base_env, **_grid(law, roles, rng)}
                v = ev(f, env)
                shape = np.broadcast_shapes(v.shape, *(np.shape(x) for x in env.values()))
                v = np.broadcast_to(v, shape)
                bad = _when_mask(inv, env, shape) & np.isfinite(v) & (v < -1e-12)
                if bad.any():
                    i = first(bad)
                    fail("D002", f"the rate goes negative ({_fmt(v[i])})", env, i, shape)
            elif typ in ("monotonic", "bounded_above", "sigmoidal", "limit"):
                for var in (_vars(inv, family) if typ == "monotonic" else [inv["var"]]):
                    env, v, shape, ok = swept(var, inv)
                    rowscale = np.nanmax(np.where(np.isfinite(v), np.abs(v), np.nan), axis=1, keepdims=True)
                    rowscale = np.nan_to_num(rowscale)
                    if typ == "monotonic":
                        d = np.diff(v, axis=1)
                        sgn = 1 if inv.get("direction", "increasing") == "increasing" else -1
                        bad = ok[:, 1:] & np.isfinite(d) & (sgn * d < -1e-9 * rowscale - 1e-15)
                        if bad.any():
                            i, j = first(bad)
                            word = "falls" if sgn > 0 else "rises"
                            fail("D003", f"the rate {word} as {var} increases ({_fmt(v[i, j])} -> "
                                         f"{_fmt(v[i, j + 1])}), but the law says it is "
                                         f"{inv.get('direction', 'increasing')} in {var}", env, (i, j + 1), shape)
                            break
                    elif typ == "bounded_above":
                        t = np.broadcast_to(ev(_parse_cached(inv["equals"]), env), shape)
                        bad = ok & np.isfinite(v) & (v > t * (1 + 1e-9) + 1e-12)
                        if bad.any():
                            i = first(bad)
                            fail("D004", f"the rate {_fmt(v[i])} exceeds its ceiling {inv['equals']} "
                                         f"({_fmt(t[i])})", env, i, shape)
                    elif typ == "sigmoidal":
                        x = np.broadcast_to(env[var], shape)
                        for r in range(shape[0]):
                            if not ok[r].all() or not np.isfinite(v[r]).all():
                                continue
                            d2 = np.gradient(np.gradient(v[r], x[r]), x[r])
                            sig_pts = np.abs(d2) > 1e-6 * np.max(np.abs(d2))
                            changes = int(np.sum(np.diff(np.sign(d2[sig_pts])) != 0))
                            if changes != 1:
                                fail("D007", f"the curve in {var} has {changes} inflections, "
                                             "where the law promises a sigmoid (exactly one)", env, (r, 0), shape)
                                break
                    else:  # limit
                        far = 1e12 if str(inv.get("to", "inf")) == "inf" else 1e-12
                        env2 = {**env, var: np.full((1, 1), far)}
                        lv = np.broadcast_to(ev(f, env2), (shape[0], 1))
                        t = np.broadcast_to(ev(_parse_cached(inv["equals"]), env2), (shape[0], 1))
                        okr = ok[:, :1]
                        tol = 1e-3 * np.maximum(np.abs(t), rowscale) + 1e-12
                        bad_nan = okr & ~np.isfinite(lv)
                        bad = okr & np.isfinite(lv) & (np.abs(lv - t) > tol)
                        if bad_nan.any() or bad.any():
                            i = first(bad_nan if bad_nan.any() else bad)
                            w = {**_witness(env2, i, (shape[0], 1), roles), var: far}
                            msg = (f"the rate law cannot be evaluated as {var} -> {inv.get('to', 'inf')}"
                                   if bad_nan.any() else
                                   f"as {var} -> {inv.get('to', 'inf')} the rate settles at {_fmt(lv[i])}, "
                                   f"not {inv['equals']} ({_fmt(t[i])})")
                            out.append(("D001" if bad_nan.any() else "D004", msg, w))
            elif typ in ("symmetric", "homogeneous"):
                vs = _vars(inv, family)
                env = {**base_env, **_grid(law, roles, rng)}
                v1 = ev(f, env)
                env2 = dict(env)
                if typ == "symmetric":
                    env2[vs[0]], env2[vs[1]] = env[vs[1]], env[vs[0]]
                    target = v1
                else:
                    for x in vs:
                        env2[x] = env[x] * 2.0
                    target = v1 * 2.0 ** ev(_parse_cached(str(inv.get("degree", "1"))), env)
                v2 = ev(f, env2)
                shape = np.broadcast_shapes(v1.shape, v2.shape, *(np.shape(x) for x in env.values()))
                v2, target = np.broadcast_to(v2, shape), np.broadcast_to(target, shape)
                bad = _when_mask(inv, env, shape) & np.isfinite(v2) & np.isfinite(target) & \
                    (np.abs(v2 - target) > 1e-6 * np.abs(target) + 1e-12)
                if bad.any():
                    i = first(bad)
                    msg = (f"exchanging {vs[0]} and {vs[1]} changes the rate" if typ == "symmetric" else
                           f"scaling {', '.join(vs)} by 2 does not scale the rate by 2^{inv.get('degree', '1')}")
                    fail("D007", msg, env, i, shape)
        except Unevaluable as e:
            out.append(("D001", f"the {typ} claim could not be tested: {e}", {}))
    return out


def _validate_law(spec):
    """-> (law, None) or (None, (code, message)). Codes from RATE_LAW_MANUAL.md section 9."""
    for f in ("id", "name", "version", "enabled", "expression", "roles"):
        if f not in spec:
            return None, ("R002", f'missing required field "{f}"')
    if not isinstance(spec["roles"], dict) or not spec["roles"]:
        return None, ("R003", '"roles" must be a non-empty object')
    try:
        tree = parse(spec["expression"])
    except (SyntaxError, ValueError) as e:
        return None, ("R005", f"expression will not parse: {e}")
    roles = spec["roles"]
    exps = {r.get("exponent") for r in roles.values() if r.get("exponent")}
    used = set(idents(tree))
    for s in used - set(roles) - exps - BUILTIN_SYMBOLS:
        return None, ("R006", f'"{s}" is used in the expression but has no role')
    for r in set(roles) - used:
        return None, ("R007", f'role "{r}" never appears in the expression')
    for inv in spec.get("invariants", []):
        if inv.get("type") not in INVARIANT_TYPES:
            return None, ("R011", f'unknown invariant type "{inv.get("type")}"')
        for v in (inv.get("vars") or []) + ([inv["var"]] if "var" in inv else []) + list(inv.get("point", {})):
            if v not in roles:
                return None, ("R009", f'invariant names "{v}", which is not a role')
        for expr in list(inv.get("point", {}).values()) + [inv[k] for k in ("equals", "degree") if k in inv]:
            try:
                _parse_cached(str(expr))
            except (SyntaxError, ValueError):
                return None, ("R010", f'invariant expression "{expr}" will not parse')
    for r in spec.get("sampling", {}):
        if r not in roles:
            return None, ("R012", f'sampling given for "{r}", which is not a role')
    for k, v in spec.get("applicability", {}).items():
        if k in ("reactants", "products", "modifiers") and not re.fullmatch(r"\s*(>=|<=|==|>|<)?\s*\d+\s*", str(v)):
            return None, ("R013", f'applicability "{k}": "{v}" is not a count')
    law = dict(spec, tree=tree)
    if not spec.get("generative"):
        law["canon"] = canon(tree)
        names = list(roles)
        fails = check_invariants(law["canon"], law, names, {}, {})
        if fails:
            code, msg, w = fails[0]
            return None, ("R015", f"the law does not satisfy its own invariants ({code}: {msg}; at "
                                  + ", ".join(f"{k}={_fmt(v)}" for k, v in w.items()) + ")")
    return law, None


_LAW_CACHE = {}


def load_registry(user_dir=None):
    """Built-in layer, then user layer; later overrides earlier by id. Invalid entries are reported, not used."""
    laws, rejected = {}, []
    for layer, d in (("built-in", BUILTIN_DIR), ("user", user_dir or USER_DIR)):
        for path in sorted(glob.glob(os.path.join(d, "*.json"))):
            try:
                text = open(path, encoding="utf-8").read()
                spec = json.loads(text)
            except (OSError, ValueError) as e:
                rejected.append({"id": None, "file": path, "layer": layer, "code": "R001", "message": str(e)})
                continue
            if text not in _LAW_CACHE:
                _LAW_CACHE[text] = _validate_law(spec) if isinstance(spec, dict) else (None, ("R003", "not an object"))
            law, err = _LAW_CACHE[text]
            if err:
                rejected.append({"id": spec.get("id") if isinstance(spec, dict) else None, "file": path,
                                 "layer": layer, "code": err[0], "message": err[1]})
            else:
                laws[law["id"]] = dict(law, layer=layer, file=path)
    return laws, rejected


# ---------------------------------------------------------------- model snapshot

def _local(tag):
    return tag.rsplit("}", 1)[-1]


def snapshot(rr):
    """Copy everything out of the RoadRunner once (README: snapshot, do not query lazily)."""
    root = ET.fromstring(rr.getCurrentSBML())
    species, params, comps, rxs = {}, set(), set(), []
    for el in root.iter():
        tag = _local(el.tag)
        if tag == "species":
            species[el.get("id")] = {"boundary": el.get("boundaryCondition") == "true",
                                     "constant": el.get("constant") == "true"}
        elif tag == "parameter":
            params.add(el.get("id"))
        elif tag == "compartment":
            comps.add(el.get("id"))
        elif tag == "reaction":
            rx = {"id": el.get("id"), "reactants": [], "products": [], "modifiers": [], "locals": set(),
                  "hasLaw": False}
            for sub in el.iter():
                st = _local(sub.tag)
                if st in ("listOfReactants", "listOfProducts"):
                    for ref in sub:
                        s = ref.get("stoichiometry")
                        rx["reactants" if st == "listOfReactants" else "products"].append(
                            (ref.get("species"), float(s) if s is not None else float("nan"), ref.get("id") or ""))
                elif st == "modifierSpeciesReference":
                    rx["modifiers"].append((sub.get("species"), sub.get("sboTerm") or ""))
                elif st in ("localParameter",) or (st == "parameter" and sub is not el):
                    rx["locals"].add(sub.get("id"))
                elif st == "kineticLaw":
                    rx["hasLaw"] = True
            rxs.append(rx)
    for rx in rxs:
        try:
            rx["law"] = rr.getKineticLaw(rx["id"]) if rx["hasLaw"] else ""
        except Exception:  # noqa: BLE001 - an unreadable law is reported as missing, not raised
            rx["law"] = ""
    values = {}
    for name in list(params) + list(comps):
        try:
            values[name] = float(rr.getValue(name))
        except Exception:  # noqa: BLE001
            pass
    for s in species:
        try:
            values[s] = float(rr.getValue(f"[{s}]"))
        except Exception:  # noqa: BLE001
            pass
    try:
        rates = dict(zip(rr.getReactionIds(), (float(x) for x in rr.getReactionRates())))
    except Exception:  # noqa: BLE001
        rates = {}
    return {"species": species, "params": params, "comps": comps, "reactions": rxs, "values": values,
            "rates": rates}


def annotations(source):
    """'# @ratelaw <id>' or '// @ratelaw <id>' on the line above a reaction or at the end of its own line."""
    out, pending = {}, None
    for line in (source or "").splitlines():
        m = re.search(r"(?:#|//)\s*@ratelaw\s+([\w.-]+)", line)
        code = re.split(r"#|//", line, maxsplit=1)[0]
        rm = re.match(r"\s*(\w+)\s*:[^;]*(?:->|=>)", code)
        if rm:
            if m or pending:
                out[rm.group(1)] = m.group(1) if m else pending
            pending = None
        elif m and not code.strip():
            pending = m.group(1)
        elif code.strip():
            pending = None
    return out


# ---------------------------------------------------------------- association and binding

def _count_ok(spec, n):
    m = re.fullmatch(r"\s*(>=|<=|==|>|<)?\s*(\d+)\s*", str(spec))
    op, k = m.group(1) or "==", int(m.group(2))
    return {"==": n == k, ">=": n >= k, "<=": n <= k, ">": n > k, "<": n < k}[op]


def _reaction_view(rx, model, tree):
    real = lambda refs: [r for r in refs if r[0] and r[0] != "EmptySet"]
    reactants, products = real(rx["reactants"]), real(rx["products"])
    declared = [m[0] for m in rx["modifiers"]]
    in_law = set(idents(tree)) if tree else set()
    stoich_species = {r[0] for r in reactants + products}
    inferred = sorted(s for s in in_law if s in model["species"] and s not in stoich_species and s not in declared)
    return {"reactants": reactants, "products": products,
            "inhibitors": [m[0] for m in rx["modifiers"] if m[1] in INHIBITOR_SBO],
            "activators": [m[0] for m in rx["modifiers"] if m[1] in ACTIVATOR_SBO],
            "modifiers": declared + inferred}


def _applies(law, view):
    a = law.get("applicability", {})
    counts = {"reactants": len(view["reactants"]), "products": len(view["products"]),
              "modifiers": len(view["modifiers"])}
    for k in ("reactants", "products", "modifiers"):
        if k in a and not _count_ok(a[k], counts[k]):
            return False, f'needs {k} {a[k]}, the reaction has {counts[k]}'
    return True, ""


def effective_law(law, view):
    """A family law instantiated for this reaction; a plain law as is. -> (tree, roles, family)."""
    if not law.get("generative"):
        return law["tree"], law["roles"], {}
    roles = {k: v for k, v in law["roles"].items() if v.get("kind") != "species" or v.get("cardinality") != "n"}
    family = {}

    def expand(t):
        if t[0] == "fn:prod" and len(t[1]) == 1:
            arg = t[1][0]
            role = arg[1][0][1] if arg[0] == "pow" else arg[1]
            pos = law["roles"][role]["position"]
            refs = {"substrate": view["reactants"], "product": view["products"]}.get(pos)
            refs = refs if refs is not None else [(m, 1.0, "") for m in view["modifiers"]]
            family[role] = [r[0] for r in refs]
            factors = []
            for sp, st, txt in refs:
                roles[sp] = {"kind": "species", "position": pos, "fixed": True, "family": role}
                if arg[0] != "pow" or st == 1:
                    factors.append(("id", sp))
                else:
                    factors.append(("pow", (("id", sp), ("n", st) if math.isfinite(st) else ("id", txt or "n"))))
            return factors[0] if len(factors) == 1 else (("mul", tuple(factors)) if factors else N1)
        return t if t[0] in ("n", "id") else (t[0], tuple(expand(c) for c in t[1]))

    return expand(law["tree"]), roles, family


def _name_oddity(law, role, name):
    """0 = the role's own name or convention, 10 = another role's (the transposition signal), 1 = no opinion.
    Per-reaction decorations are ignored, so Vm1, Km_J1 and J1_Km read as Vm and Km."""
    conv = law.get("naming_conventions", {})
    stem = re.sub(r"^J\d+_|_?J?\d+$", "", name) or name   # ponytail: heuristic; extend if real models need more
    names = {name.lower(), stem.lower()}
    called = lambda r: bool(names & ({r.lower()} | {a.lower() for a in conv.get(r, [])}))
    if called(role):
        return 0, False
    if any(called(other) for other in law["roles"] if other != role):
        return 10, True
    return 1, False


def bind(law, rx, model, tree):
    """Every role assignment scored by shape (diff cost); names only break ties (README: names bind last)."""
    view = _reaction_view(rx, model, tree)
    etree, roles, family = effective_law(law, view)
    ecanon = canon(etree)
    law_ids = set(idents(etree))
    syms = list(dict.fromkeys(idents(tree)))
    has_comp_role = any(r.get("kind") == "compartment" for r in roles.values())
    params = [s for s in syms if s not in model["species"] and s not in BUILTIN_SYMBOLS
              and (s in model["params"] or s in rx["locals"] or (has_comp_role and s in model["comps"]))]
    slots = []
    for name, r in roles.items():
        if r.get("fixed"):
            slots.append((name, [name]))
        elif r.get("kind") == "species":
            pos = r.get("position", "substrate")
            cands = {"substrate": [x[0] for x in view["reactants"]], "product": [x[0] for x in view["products"]],
                     "inhibitor": view["inhibitors"], "activator": view["activators"],
                     "modifier": view["modifiers"]}.get(pos, [])
            slots.append((name, [c for c in dict.fromkeys(cands) if c in syms]))
        else:
            slots.append((name, [p for p in params if r.get("kind") != "compartment" or p in model["comps"]]))
    # Compartment volume factors are not kinetic roles (README invariant 8): strip them from a top-level product.
    base = canon(tree)
    stripped = []
    if not has_comp_role and base[0] == "mul":
        keep = [f for f in base[1] if not (f[0] == "id" and f[1] in model["comps"])]
        stripped = [f[1] for f in base[1] if f not in keep]
        base = _mul(keep) if stripped else base
    raw_ids = [i for i in idents(tree) if i not in stripped]

    def assignments(allow_none):
        def rec(i, used):
            if i == len(slots):
                yield {}
                return
            name, cands = slots[i]
            opts = [c for c in cands if c not in used] + ([None] if allow_none else [])
            for c in opts:
                for rest in rec(i + 1, used | ({c} if c else set())):
                    yield {name: c, **rest}
        return rec(0, frozenset())

    best, count = None, 0
    for allow_none in (False, True):
        for a in assignments(allow_none):
            count += 1
            if count > MAX_BINDINGS:
                return {"tooLarge": True, "view": view}
            m = {v: k for k, v in a.items() if v}
            for s in syms:                      # unbound model ids keep their names unless that collides
                if s not in m and s in roles:
                    m[s] = s + "__model"
            rc = canon(rename(base, m))
            dist = diff_cost(rc, ecanon)
            penalty, susp = 0, []
            for role, name in a.items():
                if name and not roles[role].get("fixed") and roles[role].get("kind") != "species":
                    o, s = _name_oddity(law, role, name)
                    penalty += o
                    if s:
                        susp.append(f"{role} = {name}")
            unbound = [r for r, n in a.items() if not n]
            score = dist + 0.001 * penalty + 10 * len(unbound)
            if best is None or score < best["score"]:
                best = {"score": score, "distance": dist, "map": m, "assign": a, "unbound": unbound,
                        "suspicious": susp, "canon": rc, "raw": rename(tree, m),
                        "sameSymbols": sorted(m.get(i, i) for i in raw_ids) == sorted(idents(etree))}
        if best is not None and not best["unbound"]:
            break
    if best is None:
        return {"none": True, "view": view}
    best.update(view=view, etree=etree, ecanon=ecanon, roles=roles, family=family, stripped=stripped,
                specificity=len(roles), lawIds=law_ids)
    return best


def decide(cands, annotated):
    """Port of DecideAssociation. cands: [{law, applies, why, b}] -> (outcome, chosen|None, detail)."""
    if annotated:
        for c in cands:
            if c["law"]["id"] == annotated and c.get("b"):
                if c["applies"]:
                    return "annotated", c, "declared by annotation; " + _fit(c)
                return "annotated but inapplicable", c, c["why"]
        return "annotated but inapplicable", None, f'the annotation names "{annotated}", which is not available here'
    floor = lambda c: c["law"].get("association_floor") or FLOOR
    ok = [c for c in cands if c["applies"] and c.get("b") and not c["b"]["unbound"] and
          (c["b"]["distance"] <= floor(c) or (c["b"]["sameSymbols"] and not c["law"].get("association_floor")))]
    if not ok:
        return "none", None, "no registered law matches"
    ok.sort(key=lambda c: c["b"]["score"])
    best = ok[0]
    if len(ok) > 1 and ok[1]["b"]["score"] - best["b"]["score"] < MARGIN:
        second = ok[1]
        if best["b"]["specificity"] != second["b"]["specificity"]:
            best = max((best, second), key=lambda c: c["b"]["specificity"])
            return "inferred", best, _fit(best) + ", and the more specific of two laws that fit equally well"
        if best["b"]["distance"] > AMBIGUITY_CEILING:
            return "none", None, "no registered law matches"
        return "ambiguous", None, (f'{best["law"]["id"]} and {second["law"]["id"]} fit equally well '
                                   f'(distance {best["b"]["distance"]:.3f} and {second["b"]["distance"]:.3f})')
    return "inferred", best, _fit(best)


def _fit(c):
    d = c["b"]["distance"]
    if d <= 0:
        return "an exact structural match"
    if d <= (c["law"].get("association_floor") or FLOOR):
        return f"a close structural match, distance {d:.3f}"
    if c["b"]["sameSymbols"]:
        return f"the same symbols as this law but a different shape, distance {d:.3f}"
    return f"distance {d:.3f}"


# ---------------------------------------------------------------- static classification (RateLaw.Static.pas)

def static_findings(law, b, rate_text):
    out = []
    law_text = infix(b["etree"]) if law.get("generative") else law["expression"]
    E = lambda code, sev, msg, found="", expected="", suggestion="": out.append(
        {"code": code, "severity": sev, "message": msg, "found": found, "expected": expected,
         "suggestion": suggestion})
    if b["suspicious"]:
        E("S007", "error", "the rate law has the right shape only if these names are read against their names; "
                           "they look transposed", ", ".join(b["suspicious"]), law_text,
          "check that each parameter is playing the role its name suggests")
    if sig(b["canon"]) != sig(b["ecanon"]):
        pre = diff_trees(b["raw"], b["etree"])
        pre_sub = any(d["kind"] in ("operator", "arity") and same_child_multiset(d["model"], d["expect"]) for d in pre)
        diffs = diff_trees(b["canon"], b["ecanon"])
        kinds = {d["kind"] for d in diffs}
        rearranged = b["sameSymbols"] and "extra" in kinds and "missing" in kinds
        before, handled = len(out), set()
        for d in diffs:
            k, mt, et = d["kind"], d["model"] and infix(d["model"]), d["expect"] and infix(d["expect"])
            if k == "duplicate":
                E("S004", "error", f'"{mt}" appears twice where "{mt}" and "{et}" were expected',
                  infix(d["mparent"]), infix(d["eparent"]), f'one of the two "{mt}" should be "{et}"')
                handled.add(et)
            elif k == "ident":
                E("S007", "error", f'"{mt}" appears where "{et}" was expected',
                  infix(d["mparent"]) if d["mparent"] else mt, infix(d["eparent"]) if d["eparent"] else et,
                  f'use "{et}" here')
                handled.add(et)
            elif k == "exponent":
                E("S008", "error", "the exponent is not the one this law calls for", mt, et, f"expected {et}")
            elif k == "literal":
                E("S012", "warning", "a number appears here where this law expects a different value", mt, et)
            elif k == "extra" and not rearranged:
                E("S006", "warning", "this term is not part of the law", mt, infix(d["eparent"]))
            elif k == "missing" and not rearranged and et not in handled:
                E("S005", "error", "this part of the law is missing from the rate law",
                  infix(d["mparent"]), et, f"add {et}")
            elif k in ("operator", "arity"):
                if pre_sub:
                    E("S003", "error", "the right quantities, combined the wrong way", mt, et, f"expected {et} here")
                else:
                    E("S010", "error", "the right quantities, but bracketed differently from this law",
                      rate_text, law_text, f'the law reads {law_text}')
        if rearranged:
            E("S010", "error", "the law's own quantities, but put together a different way",
              rate_text, law_text, f'the law reads {law_text}')
        if len(out) == before:
            for d in pre:
                if d["kind"] in ("operator", "arity"):
                    E("S003", "error", "a different arithmetic sign from the one this law uses",
                      infix(d["model"]), infix(d["expect"]), f'expected {infix(d["expect"])} here')
                    break
    for role in b["unbound"]:
        E("S005", "error", f"this law needs a {role}, and the rate law has nothing that could be one",
          rate_text, role)
    if not b["suspicious"]:
        conv = law.get("naming_conventions", {})
        for role, name in b["assign"].items():
            info = b["roles"][role]
            if name and info.get("kind") != "species" and conv.get(role) and _name_oddity(law, role, name)[0] == 1:
                E("S011", "info", f'"{name}" plays the {role} role, which is conventionally called '
                                     + " or ".join(conv[role]), name, role)
    return out


# ---------------------------------------------------------------- behavioural pass on the model

def behavioural_findings(law, b, model):
    roles = [r for r, i in b["roles"].items() if i.get("kind") in ("species", "parameter", "compartment")]
    base_env = {s: np.float64(v) for s, v in model["values"].items()}
    base_env = {b["map"].get(k, k): v for k, v in base_env.items() if b["map"].get(k, k) not in roles}
    elaw = {**law, "roles": b["roles"]}
    # A symbol the law has no role for (an undeclared catalyst, a lumped constant) makes every law claim fail by
    # construction; testing them would accuse a correct model. Say so instead (S006 already names the term).
    extra = sorted({i for i in idents(b["canon"]) if i not in roles and i not in b["lawIds"]
                    and i not in BUILTIN_SYMBOLS})
    if extra:
        return [{"code": "D000", "severity": "info", "witness": {},
                 "message": "behaviour not tested against " + law["id"] + ": the rate law also depends on "
                            + ", ".join('"' + x.replace("__model", "") + '"' for x in extra) + ", which the law has no role for"}]
    out = [{"code": c, "severity": "error", "message": m, "witness": w}
           for c, m, w in check_invariants(b["canon"], elaw, roles, b["family"], base_env)]
    rng = np.random.default_rng(1)
    env = {**base_env, **_grid(elaw, roles, rng)}
    try:
        vm, vl = ev(b["canon"], env), ev(b["ecanon"], env)
    except Unevaluable as e:
        return out + [{"code": "D001", "severity": "error", "message": f"could not compare with the law: {e}",
                       "witness": {}}]
    shape = np.broadcast_shapes(vm.shape, vl.shape, *(np.shape(x) for x in env.values()))
    vm, vl = np.broadcast_to(vm, shape), np.broadcast_to(vl, shape)
    fin = np.isfinite(vm) & np.isfinite(vl)
    rel = np.where(fin, np.abs(vm - vl) / (np.abs(vl) + 1e-12), 0.0)
    if fin.any() and rel.max() > 1e-6:
        i = np.unravel_index(int(np.argmax(rel)), shape)
        out.append({"code": "D006", "severity": "error",
                    "message": f"the rate law and {law['id']} diverge: up to {100 * min(rel[i], 1e6):.3g}% apart "
                               f"({_fmt(vm[i])} against {_fmt(vl[i])})",
                    "witness": _witness(env, i, shape, roles)})
    elif fin.any() and sig(b["canon"]) != sig(b["ecanon"]):
        out.append({"code": "D008", "severity": "info", "witness": {},
                    "message": f"numerically identical to {law['id']} over the sampled range, so any structural "
                               "difference is one of form only"})
    return out


# ---------------------------------------------------------------- the handler

def check(model, laws, source="", behavioural=False, cancelled=lambda: False, progress=lambda d: None):
    ann = annotations(source)
    findings, associations, applied = [], [], set()
    notes = set()
    F = lambda rid, f, law=None, rate="": findings.append(
        {"severity": f["severity"], "message": f'{f["code"]}: {f["message"]}', "where": f"reaction {rid}",
         "evidence": {k: v for k, v in {"code": f["code"], "law": law, "rateLaw": rate, "found": f.get("found"),
                                        "expected": f.get("expected"), "suggestion": f.get("suggestion"),
                                        "witness": f.get("witness")}.items() if v not in (None, "")}})
    enabled = [l for l in laws.values() if l.get("enabled", True)]
    rxs = model["reactions"]
    for n, rx in enumerate(rxs):
        if cancelled():
            return findings, associations, applied, notes, True
        progress({"done": n, "total": len(rxs), "reaction": rx["id"]})
        rid, text = rx["id"], rx["law"].strip()
        if not text:
            F(rid, {"code": "S015", "severity": "error", "message": "the reaction has no kinetic law"})
            continue
        try:
            tree = parse(text)
        except (SyntaxError, ValueError) as e:
            F(rid, {"code": "S016", "severity": "info",
                    "message": f"not checked: the checker cannot read this kinetic law ({e}); the engine can"}, rate=text)
            continue
        known = set(model["species"]) | model["params"] | model["comps"] | rx["locals"] | BUILTIN_SYMBOLS
        for s in sorted(set(idents(tree)) - known):
            F(rid, {"code": "S014", "severity": "error",
                    "message": f'"{s}" is used in the rate law but the model does not define it'}, rate=text)
        used = set(idents(tree))
        for sp, _, _ in rx["reactants"]:
            info = model["species"].get(sp, {})
            if sp and sp != "EmptySet" and sp not in used and not info.get("boundary") and not info.get("constant"):
                F(rid, {"code": "S017", "severity": "warning",
                        "message": f'reactant "{sp}" is consumed but the rate law does not depend on it'}, rate=text)
        cands = []
        for law in enabled:
            view = _reaction_view(rx, model, tree)
            ok, why = _applies(law, view)
            if not ok and ann.get(rid) != law["id"]:
                continue
            b = bind(law, rx, model, tree)
            if b.get("tooLarge"):
                notes.add(f"{law['id']} skipped on reaction {rid}: more than {MAX_BINDINGS} role bindings")
                continue
            if b.get("none"):
                continue
            cands.append({"law": law, "applies": ok, "why": why, "b": b})
        outcome, chosen, detail = decide(cands, ann.get(rid))
        associations.append({"reaction": rid, "law": chosen["law"]["id"] if chosen else None, "outcome": outcome,
                             "detail": detail, "rateLaw": text})
        if outcome == "ambiguous":
            F(rid, {"code": "S002", "severity": "warning", "message": f"association ambiguous: {detail}; "
                    "nothing was checked (add '# @ratelaw <id>' to say which you meant)"}, rate=text)
        elif outcome == "none" or chosen is None:
            if ann.get(rid):
                F(rid, {"code": "S013", "severity": "error", "message": detail}, rate=text)
            else:
                F(rid, {"code": "S001", "severity": "info", "message": "no registered law matches"}, rate=text)
            continue
        law, b = chosen["law"], chosen["b"]
        applied.add(law["id"])
        if outcome == "annotated but inapplicable":
            F(rid, {"code": "S013", "severity": "error", "message": f'annotated as {law["id"]}, but it {detail}'},
              law["id"], text)
        static = static_findings(law, b, text)
        for f in static:
            F(rid, f, law["id"], text)
        if behavioural:
            for f in behavioural_findings(law, b, model):
                F(rid, f, law["id"], text)
    if behavioural:
        for rx in rxs:
            r = model["rates"].get(rx["id"])
            if r is not None and not math.isfinite(r):
                try:
                    ids = sorted(set(idents(parse(rx["law"]))))
                except (SyntaxError, ValueError):
                    ids = []
                F(rx["id"], {"code": "D101", "severity": "error",
                             "message": f"the rate law evaluates to {r} at the model's starting values, so the "
                                        "reaction cannot be simulated from time zero",
                             "witness": {i: model["values"][i] for i in ids if i in model["values"]}}, rate=rx["law"])
    return findings, associations, applied, notes, False


def run(ctx, payload):
    t0 = time.time()
    behavioural = bool((payload or {}).get("behavioural", False))
    passes = ["structural"] + (["behavioural"] if behavioural else [])
    label = "Structure and behaviour" if behavioural else "Structure only"
    laws, rejected = load_registry()
    registry = {"laws": [{"id": l["id"], "name": l["name"], "layer": l["layer"], "enabled": l.get("enabled", True)}
                         for l in laws.values()], "rejected": rejected, "userDir": USER_DIR}
    limitations = [
        "Canonical form normalises writing, not algebra: an equivalent rewrite of a registered law can be reported "
        "as a regrouping (S010); the behavioural pass then says D008 (form only) or D006 (genuinely different).",
        "Inhibitor and activator roles bind only to modifiers declared with -| or -o; undeclared modifiers fill "
        "only 'modifier' roles.",
        "Rules are not resolved: a rate law that refers to an assignment-rule variable is compared as written.",
        "The project-folder law layer is not loaded (the server is not told where the model file lives).",
    ]
    if behavioural:
        limitations.append("Behavioural checks are heuristic: they sample a finite grid (log-spaced species "
                           "1e-3..1e3, parameters 1e-2..1e2 unless the law says otherwise); a claim that holds "
                           "on the grid can still fail elsewhere.")
    else:
        limitations.append("Behavioural pass not run (payload behavioural=false); 'no problems' covers structure only.")
    try:
        src, model = ctx.source or "", snapshot(ctx.fresh_model())  # ctx.source is live; pin it with the model
    except Exception as e:  # noqa: BLE001 - report, never fabricate
        return {"tool": "ratelaws", "verdict": "error", "summary": f"Could not load the model: {e}",
                "findings": [], "limitations": limitations, "runtimeSec": time.time() - t0, "passes": passes,
                "associations": [], "lawsApplied": [], "registry": registry}
    findings, assoc, applied, notes, was_cancelled = check(
        model, laws, src, behavioural, lambda: getattr(ctx, "cancelled", False), ctx.progress)
    limitations += sorted(notes)
    for r in rejected:
        findings.append({"severity": "warning", "where": None, "evidence": r,
                         "message": f'{r["code"]}: rate law {r["id"] or os.path.basename(r["file"])} '
                                    f'({r["layer"]}) was rejected and not used: {r["message"]}'})
    errors = sum(f["severity"] == "error" for f in findings)
    warns = sum(f["severity"] == "warning" for f in findings)
    nrx, nassoc = len(model["reactions"]), sum(a["law"] is not None for a in assoc)
    if nrx == 0:
        verdict, summary = "inconclusive", f"{label}: the model has no reactions to check."
    elif errors:
        verdict = "fail"
    elif not applied:
        verdict = "inconclusive"
    else:
        verdict = "pass"
    if nrx:
        summary = (f"{label}: {errors} error(s), {warns} warning(s) over {nrx} reaction(s); "
                   f"{nassoc} matched a registered law" + ("" if applied else ", so nothing was checked against one")
                   + ".")
    report = {"tool": "ratelaws", "verdict": verdict, "summary": summary, "findings": findings,
              "limitations": limitations, "runtimeSec": round(time.time() - t0, 3), "passes": passes,
              "associations": assoc, "lawsApplied": sorted(applied), "registry": registry}
    if was_cancelled:
        report["cancelled"] = True
    return report


HANDLERS = {"val.ratelaws.run": run}
