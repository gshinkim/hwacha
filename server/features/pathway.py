"""Pathway editing on the Antimony text (ctx.source).

Structure is read from the SBML that roadrunner_nitro.antimony_to_sbml produces (graph extraction follows
quickmodeleditor/sbml.py). Edits are careful text edits, so comments and Iridium metadata survive.
Annotations are Antimony CV-term lines (`S1 identity "http://identifiers.org/chebi/CHEBI:17234"`); qualifier
names are the MIRIAM bqbiol names (as in PathwayAnnotator), `is` written as Antimony's `identity`.
Imported Layout and Render packages and node position overrides are stored in Antimony comments.
"""
import difflib
import json
import math
import re
import sys
import time
import xml.etree.ElementTree as ET

import numpy as np
import roadrunner_nitro as rn

from . import pathway_layout, pathway_render

# bqbiol qualifier -> every Antimony keyword that means it (first is what we write)
QUALIFIERS = {
    "is": ["identity", "biological_entity_is"], "hasPart": ["hasPart", "part"], "isPartOf": ["isPartOf", "parthood"],
    "isVersionOf": ["isVersionOf", "hypernym"], "hasVersion": ["hasVersion", "version"],
    "isHomologTo": ["isHomologTo", "homolog"], "isDescribedBy": ["isDescribedBy", "description"],
    "isEncodedBy": ["isEncodedBy", "encoder"], "encodes": ["encodes", "encodement"],
    "occursIn": ["occursIn", "container"], "hasProperty": ["hasProperty", "property"],
    "isPropertyOf": ["isPropertyOf", "propertyBearer"], "hasTaxon": ["hasTaxon", "taxon"],
}
_KW2Q = {kw: q for q, kws in QUALIFIERS.items() for kw in kws}
_ID = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
_LAYOUT = re.compile(r"/\*\s*@layout\s*(\{.*?\})\s*\*/", re.S)
_DECL = ("species", "const", "var", "compartment", "substanceOnly")


# ---------------------------------------------------------------- structure (from SBML)

def _l(tag):
    return tag.rsplit("}", 1)[-1]


def _all(el, name):
    return [e for e in el.iter() if _l(e.tag) == name]


def _annotations(el):
    out = []
    for desc in _all(el, "Description"):
        for q in desc:
            for li in _all(q, "li"):
                uri = next((v for k, v in li.attrib.items() if _l(k) == "resource"), None)
                if uri:
                    out.append({"qualifier": _l(q.tag), "uri": uri})
    return out


def structure(antimony):
    """Antimony -> {species:{id:{compartment,boundary,annotations}}, reactions:{id:{reactants,products,modifiers}}}."""
    return _structure(ET.fromstring(rn.antimony_to_sbml(antimony)))


def _structure(root):
    species, reactions, params = {}, {}, set()
    for s in _all(root, "species"):
        species[s.get("id")] = {"compartment": s.get("compartment"), "annotations": _annotations(s),
                                "boundary": s.get("boundaryCondition") == "true"}
    for p in _all(root, "parameter"):
        params.add(p.get("id"))
    for r in _all(root, "reaction"):
        side = lambda lst: [(sr.get("species"), float(sr.get("stoichiometry") or 1))
                            for l in r if _l(l.tag) == lst for sr in l]
        reactions[r.get("id")] = {"reactants": side("listOfReactants"), "products": side("listOfProducts"),
                                  "modifiers": [m for m, _ in side("listOfModifiers")], "annotations": _annotations(r)}
    return {"species": species, "reactions": reactions, "parameters": params}


# ---------------------------------------------------------------- text helpers

def _mask(text):
    """Same-length copy with comments blanked and string contents as "___", so regexes only see code."""
    out, i, n = list(text), 0, len(text)
    while i < n:
        if text.startswith("//", i) or text.startswith("#", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
        elif text.startswith("/*", i):
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
        elif text[i] == '"':
            j = text.find('"', i + 1)
            j = n if j < 0 else j + 1
        else:
            i += 1
            continue
        fill = "_" if text[i] == '"' else " "  # strings stay part of the statement, comments do not
        for k in range(i, j):
            if out[k] != "\n" and out[k] != '"':
                out[k] = fill
        i = j
    return "".join(out)


def _stmt_end(m, i):
    """End of the statement starting at or before i: next ';' or newline (masked text)."""
    j = min([k for k in (m.find(";", i), m.find("\n", i)) if k >= 0] or [len(m)])
    while j > i and m[j - 1] in " \t":  # stop before a trailing comment (blanked in the mask)
        j -= 1
    return j


def _delete(text, s, e):
    """Delete text[s:e] plus a following ';', and the whole line if nothing else is left on it."""
    m = _mask(text)
    e2 = e
    while e2 < len(text) and text[e2] in " \t":
        e2 += 1
    if e2 < len(text) and m[e2] == ";":
        e = e2 + 1
    ls = text.rfind("\n", 0, s) + 1
    le = text.find("\n", e)
    le = len(text) if le < 0 else le
    if not (text[ls:s] + text[e:le]).strip():
        return text[:ls] + text[le + 1:]
    return text[:s] + text[e:].lstrip(" \t")


def _statements(text, head):
    """Yield (start, end) of statements whose code starts with regex `head` (masked)."""
    m = _mask(text)
    for mt in re.finditer(r"(?:^|(?<=[;\n]))[ \t]*(?P<h>" + head + ")", m, re.M):
        yield mt.start("h"), mt


def _insert(text, line):
    """Add a line at the end of the main model block (before its `end`), else at the end of the code."""
    m = _mask(text)
    ends = list(re.finditer(r"^[ \t]*end\b", m, re.M))
    lay = _LAYOUT.search(text)
    if ends:
        at = ends[-1].start()
        indent = "  "
    else:
        at = lay.start() if lay else len(text)
        indent = ""
    before = text[:at]
    if before and not before.endswith("\n"):
        before += "\n"
    return before + indent + line + "\n" + text[at:]


def _fmt(v):
    v = float(v)
    if not math.isfinite(v):
        raise ValueError(f"value must be finite, got {v}")
    return str(int(v)) if v == int(v) and abs(v) < 1e15 else repr(v)


def _side(items):
    if isinstance(items, str):
        return items.strip()
    parts = []
    for it in items or []:
        if isinstance(it, str):
            it = {"id": it}
        _need_id(it["id"])
        st = float(it.get("stoich", 1))
        parts.append(it["id"] if st == 1 else f"{_fmt(st)} {it['id']}")
    return " + ".join(parts)


def _need_id(i):
    if not isinstance(i, str) or not _ID.match(i):
        raise ValueError(f"{i!r} is not a valid id (letters, digits, _; not starting with a digit)")


def _reaction_span(text, rid):
    """(start, arrow_end, rate_start|None, end) of reaction `rid: ... -> ...; rate`."""
    for s, mt in _statements(text, re.escape(rid) + r"[ \t]*:(?!=)"):
        m = _mask(text)
        nl = m.find("\n", s)
        nl = len(m) if nl < 0 else nl
        nl = s + len(m[s:nl].rstrip())
        semi = m.find(";", s, nl)
        if semi < 0:
            return s, nl, None, nl
        e = _stmt_end(m, semi + 1)
        return s, semi, semi + 1, e
    raise ValueError(f"reaction {rid} not found in the Antimony text")


def layout_of(text):
    mt = _LAYOUT.search(text)
    try:
        value = json.loads(mt.group(1)) if mt else {}
        return value if isinstance(value, dict) else {}
    except ValueError:
        return {}


# ---------------------------------------------------------------- ops

def _add_species(t, op, st):
    sid = op["id"]
    _need_id(sid)
    if sid in st["species"] or sid in st["reactions"] or sid in st["parameters"]:
        raise ValueError(f"{sid} already exists")
    comp = op.get("compartment")
    if comp:
        _need_id(comp)
    decl = "species " + ("$" if op.get("boundary") else "") + sid + (f" in {comp}" if comp else "")
    return _insert(t, f"{decl}; {sid} = {_fmt(op.get('initial', 0))}")


def _remove_species(t, op, st):
    sid = op["id"]
    if sid not in st["species"]:
        raise ValueError(f"species {sid} not found")
    uses = [r for r, d in st["reactions"].items()
            if sid in [x for x, _ in d["reactants"] + d["products"]] + d["modifiers"]]
    if uses and not op.get("cascade"):
        raise ValueError(f"{sid} takes part in {', '.join(uses)}; remove those reactions first or pass cascade: true")
    for r in uses:
        t = _remove_reaction(t, {"id": r}, st)
    t = _strip_id(t, sid)
    left = [mt.start() for mt in re.finditer(r"(?<![\w.$])\$?" + re.escape(sid) + r"\b", _mask(t))]
    if left:
        line = t.count("\n", 0, left[0]) + 1
        raise ValueError(f"{sid} is still referred to (line {line}, e.g. a rule or event); edit that by hand first")
    lay = layout_of(t)
    if sid in lay:
        del lay[sid]
        t = _write_layout(t, lay)
    return t


def _strip_id(t, sid):
    """Remove assignments, declarations and CV terms of `sid`."""
    w = re.escape(sid)
    while True:  # assignments `S1 = 5`, CV-term lines `S1 identity "..."`
        hit = next(iter(_statements(t, r"\$?" + w + r"[ \t]*(?:=(?!=)|(?:" + "|".join(_KW2Q) + r")\b)")), None)
        if not hit:
            break
        s = hit[0]
        e = _stmt_end(_mask(t), s)
        t = _delete(t, s, e)
    changed = True
    while changed:  # `species $X0, S1 in c` -> drop the S1 item
        changed = False
        for s, mt in _statements(t, "(?:" + "|".join(_DECL) + r")\b"):
            e = _stmt_end(_mask(t), s)
            body_s = mt.end("h")
            items = t[body_s:e].split(",")
            keep = [it for it in items if not re.match(r"\s*\$?" + w + r"\b", it)]
            if len(keep) < len(items):
                t = _delete(t, s, e) if not keep else t[:body_s] + " " + ",".join(keep).strip() + t[e:]
                changed = True
                break
    return t


def _rename_species(t, op, st):
    old, new = op["id"], op["newId"]
    _need_id(new)
    if old not in st["species"]:
        raise ValueError(f"species {old} not found")
    if new in st["species"] or new in st["reactions"] or new in st["parameters"]:
        raise ValueError(f"{new} is already used in this model")
    m = _mask(t)
    hits = [mt.start() for mt in re.finditer(r"(?<![\w.])" + re.escape(old) + r"\b", m)]
    for h in reversed(hits):
        t = t[:h] + new + t[h + len(old):]
    lay = layout_of(t)
    if old in lay:
        lay[new] = lay.pop(old)
        t = _write_layout(t, lay)
    return pathway_layout.rename_species(t, old, new)


def _add_reaction(t, op, st):
    rid = op["id"]
    _need_id(rid)
    if rid in st["reactions"] or rid in st["species"] or rid in st["parameters"]:
        raise ValueError(f"{rid} already exists")
    arrow = "=>" if op.get("reversible") is False or op.get("irreversible") else "->"
    rate = (op.get("rate") or "").strip()
    if not rate:
        raise ValueError(f"reaction {rid} needs a rate law")
    return _insert(t, f"{rid}: {_side(op.get('reactants'))} {arrow} {_side(op.get('products'))}; {rate};")


def _remove_reaction(t, op, st):
    s, _, _, e = _reaction_span(t, op["id"])
    t = _delete(t, s, e)
    lay = layout_of(t)
    if op["id"] in lay:
        lay.pop(op["id"])
        t = _write_layout(t, lay)
    return t


def _set_rate(t, op, st):
    rate = (op.get("rate") or "").strip()
    if not rate or ";" in rate or "\n" in rate:
        raise ValueError("rate law must be one non-empty expression")
    s, a, rs, e = _reaction_span(t, op["id"])
    if rs is None:
        return t[:a] + "; " + rate + t[a:]
    return t[:rs] + " " + rate + t[e:]


def _set_value(t, op, st):
    vid = op["id"]
    _need_id(vid)
    val = _fmt(op["value"])
    hits = list(_statements(t, re.escape(vid) + r"[ \t]*(?::=|=(?!=))"))
    if any(":=" in mt.group("h") for _, mt in hits):
        raise ValueError(f"{vid} is set by an assignment rule (:=); edit the rule instead")
    if not hits:
        return _insert(t, f"{vid} = {val};")
    s, mt = hits[-1]  # Antimony: the last assignment wins
    vs = mt.end("h")
    e = _stmt_end(_mask(t), vs)
    return t[:vs] + " " + val + t[e:]


def _annotate(t, op, st):
    eid, uri, q = op["id"], op["uri"], op.get("qualifier", "is")
    if q not in QUALIFIERS:
        raise ValueError(f"unknown qualifier {q!r}; one of {', '.join(QUALIFIERS)}")
    if eid not in st["species"] and eid not in st["reactions"]:
        raise ValueError(f"{eid} not found")
    if not isinstance(uri, str) or '"' in uri or not uri.strip():
        raise ValueError("uri must be a non-empty string without quotes")
    have = (st["species"].get(eid) or st["reactions"].get(eid))["annotations"]
    if any(a["qualifier"] == q and a["uri"] == uri for a in have):
        return t
    return _insert(t, f'{eid} {QUALIFIERS[q][0]} "{uri}"')


def _unannotate(t, op, st):
    eid, uri, q = op["id"], op["uri"], op.get("qualifier")
    kws = QUALIFIERS[q] if q else list(_KW2Q)
    for s, mt in list(_statements(t, re.escape(eid) + r"[ \t]+(?:" + "|".join(kws) + r")\b")):
        e = _stmt_end(_mask(t), s)
        while True:  # CV terms may continue over lines: `S1 identity "a",\n  "b"`
            nxt = t[e:e + 1]
            if nxt == "\n" and t[:e].rstrip().endswith(","):
                e = _stmt_end(_mask(t), e + 1)
            else:
                break
        seg = t[s:e]
        uris = re.findall(r'"([^"]*)"', seg)
        if uri not in uris:
            continue
        rest = [u for u in uris if u != uri]
        if not rest:
            return _delete(t, s, e)
        head = seg[:seg.index('"')]
        return t[:s] + head + ", ".join(f'"{u}"' for u in rest) + t[e:]
    return t  # nothing to remove: no-op


def _write_layout(t, lay):
    block = "/* @layout " + json.dumps(lay, sort_keys=True, separators=(",", ":")) + " */"
    if _LAYOUT.search(t):
        return _LAYOUT.sub(lambda _: block, t, count=1)
    return t + ("" if t.endswith("\n") or not t else "\n") + block + "\n"


def _set_layout(t, op, st):
    lay = layout_of(t)
    for k, p in (op.get("positions") or {}).items():
        if p is None:
            lay.pop(k, None)
        else:
            x, y = float(p["x"]), float(p["y"])
            if not (math.isfinite(x) and math.isfinite(y)):
                raise ValueError("layout positions must be finite")
            lay[k] = {"x": x, "y": y}
    return _write_layout(t, lay)


OPS = {"addSpecies": _add_species, "removeSpecies": _remove_species, "renameSpecies": _rename_species,
       "addReaction": _add_reaction, "removeReaction": _remove_reaction, "setRateLaw": _set_rate,
       "setValue": _set_value, "annotate": _annotate, "unannotate": _unannotate, "setLayout": _set_layout}


def apply_ops(text, ops):
    for i, op in enumerate(ops):
        fn = OPS.get(op.get("op"))
        if fn is None:
            raise ValueError(f"op {i}: unknown op {op.get('op')!r}")
        st = structure(text) if op["op"] != "setLayout" else None
        try:
            text = fn(text, op, st)
        except (KeyError, TypeError) as e:
            raise ValueError(f"op {i} ({op['op']}): missing or bad field {e}") from None
        except ValueError as e:
            raise ValueError(f"op {i} ({op['op']}): {e}") from None
    return text


def diff(old, new):
    """[{kind:"add"|"remove"|"change", oldLine, newLine, old, new}] with 1-based line numbers."""
    a, b, out = old.splitlines(), new.splitlines(), []
    for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        if tag == "replace" and i2 - i1 == j2 - j1:
            out += [{"kind": "change", "oldLine": i + 1, "newLine": j + 1, "old": a[i], "new": b[j]}
                    for i, j in zip(range(i1, i2), range(j1, j2))]
            continue
        if tag in ("delete", "replace"):
            out += [{"kind": "remove", "oldLine": i + 1, "newLine": None, "old": a[i], "new": None} for i in range(i1, i2)]
        if tag in ("insert", "replace"):
            out += [{"kind": "add", "oldLine": None, "newLine": j + 1, "old": None, "new": b[j]} for j in range(j1, j2)]
    return out


# ---------------------------------------------------------------- validation

class _SubCtx:
    """Ctx for running fast val.* tools on a candidate model that is not loaded in the editor."""

    def __init__(self, ctx, source):
        self.source, self._ctx, self._rr = source, ctx, None
        self.cancelled = getattr(ctx, "cancelled", False)

    def model(self):
        if self._rr is None:
            self._rr = self.fresh_model()
        return self._rr

    def fresh_model(self):
        import tellurium_nitro as te

        return te.loada(self.source)

    def progress(self, data):
        pass


FAST_TOOLS = ["val.structure.run"]


def validate(antimony, ctx=None):
    t0, findings, limitations = time.time(), [], []
    rep = lambda verdict, summary: {"tool": "pathway.validateEdit", "verdict": verdict, "summary": summary,
                                    "findings": findings, "limitations": limitations,
                                    "runtimeSec": round(time.time() - t0, 4)}
    try:
        import tellurium_nitro as te

        st = structure(antimony)
        rr = te.loada(antimony)
    except Exception as e:
        findings.append({"severity": "error", "message": f"does not compile: {e}", "where": None, "evidence": {}})
        return rep("fail", "The edited model does not compile.")

    used = set()
    for r, d in st["reactions"].items():
        used |= {x for x, _ in d["reactants"] + d["products"]} | set(d["modifiers"])
    for s, d in st["species"].items():
        if s not in used and not d["boundary"]:
            findings.append({"severity": "warning", "message": f"{s} is in no reaction (dangling species)",
                             "where": f"species {s}", "evidence": {}})
    for r, d in st["reactions"].items():
        if not d["reactants"] and not d["products"]:
            findings.append({"severity": "warning", "message": f"{r} has no reactants or products",
                             "where": f"reaction {r}", "evidence": {}})

    try:
        res = np.asarray(rr.simulate(0, 10, 51))
        cols = list(rr.timeCourseSelections)
        bad = [c for k, c in enumerate(cols) if not np.all(np.isfinite(res[:, k]))]
        if bad:
            findings.append({"severity": "error", "message": f"non-finite values (NaN/Inf) in {', '.join(bad)}",
                             "where": None, "evidence": {"columns": bad}})
        for k, c in enumerate(cols[1:], 1):
            col = res[:, k]
            lo = float(np.nanmin(col)) if np.isfinite(col).any() else 0.0
            if lo < -1e-9 * max(1.0, float(np.nanmax(np.abs(col)))):
                findings.append({"severity": "warning", "message": f"{c} goes negative (min {lo:.3g})",
                                 "where": c, "evidence": {"min": lo}})
    except Exception as e:
        findings.append({"severity": "error", "message": f"simulation 0..10 failed: {e}", "where": None, "evidence": {}})
    limitations.append("Short simulation only (t = 0..10, 51 points); later failures are not detected.")
    limitations.append("Mass balance is not checked: no offline formula source for annotated species.")

    handlers = getattr(sys.modules.get(__package__ or ""), "HANDLERS", {}) or {}
    for name in FAST_TOOLS:
        fn = handlers.get(name)
        if fn is None:
            limitations.append(f"{name} is not installed; skipped.")
            continue
        try:
            sub = fn(_SubCtx(ctx, antimony), {})
            for f in sub.get("findings", []):
                findings.append({**f, "message": f"[{sub.get('tool', name)}] {f.get('message', '')}"})
            if sub.get("verdict") in ("fail", "error") and not sub.get("findings"):
                findings.append({"severity": "error", "message": f"[{name}] {sub.get('summary', '')}",
                                 "where": None, "evidence": {}})
        except Exception as e:
            findings.append({"severity": "warning", "message": f"{name} failed: {e}", "where": None, "evidence": {}})

    errs = sum(f["severity"] == "error" for f in findings)
    warns = sum(f["severity"] == "warning" for f in findings)
    if errs:
        return rep("fail", f"{errs} error(s), {warns} warning(s).")
    return rep("pass", f"Compiles and simulates; {warns} warning(s).")


# ---------------------------------------------------------------- handlers

def _source(ctx, payload):
    src = payload.get("antimony") or ctx.source
    if not src:
        raise RuntimeError("No model loaded.")
    return src


def graph(ctx, payload):
    src = _source(ctx, payload)
    root = ET.fromstring(rn.antimony_to_sbml(src))
    st = _structure(root)
    layouts, layout, glyphs, centers, edge_glyphs = pathway_layout.prepare(root, src, layout_of(src))
    nodes, edges = [], []
    pos = lambda i: {k: centers[i][k] for k in ("x", "y")}
    for s, d in st["species"].items():
        nodes.append({"id": s, "kind": "boundary" if d["boundary"] else "species", "label": s,
                      "compartment": d["compartment"], "annotations": d["annotations"], **pos(s)})
    for r, d in st["reactions"].items():
        nodes.append({"id": r, "kind": "reaction", "label": r, "compartment": None, "annotations": d["annotations"], **pos(r)})
        edges += [{"source": x, "target": r, "role": "reactant", "stoich": n} for x, n in d["reactants"]]
        edges += [{"source": r, "target": x, "role": "product", "stoich": n} for x, n in d["products"]]
        edges += [{"source": x, "target": r, "role": "modifier", "stoich": 0} for x in d["modifiers"]]
    return {"nodes": nodes, "edges": edges,
            "drawing": pathway_render.drawing(root, layouts, layout, glyphs, edge_glyphs, edges)}


def export_sbml(sbml, source):
    root = ET.fromstring(sbml)
    layouts, *_ = pathway_layout.prepare(root, source, layout_of(source or ""))
    return pathway_layout.write_sbml(root, layouts)


def edit(ctx, payload):
    old = _source(ctx, payload)
    new = apply_ops(old, payload.get("ops") or [])
    return {"antimony": new, "diff": diff(old, new), "validation": validate(new, ctx)}


def validate_edit(ctx, payload):
    if not payload.get("antimony"):
        raise ValueError("antimony is required")
    return validate(payload["antimony"], ctx)


HANDLERS = {"pathway.graph": graph, "pathway.edit": edit, "pathway.validateEdit": validate_edit}
