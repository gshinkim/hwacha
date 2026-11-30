"""Golden pathway.graph / pathway.edit outputs from the old Python server (read-only use)."""
import json, sys, pathlib
ROOT = pathlib.Path("/Users/gio/Desktop/SB_Workspace")
sys.path.insert(0, str(ROOT / "server"))
import tellurium_nitro as te
from features import pathway as P
from features.pathway_layout import preserve
OUT = ROOT / "engine/features/pathway/tests/golden"

class Ctx:
    def __init__(s, src): s.source, s.cancelled = src, False

ANT = """// toy chain, comment must survive
J1: X0 -> S1; k1*X0   // inflow
J2: S1 -> S2; k2*S1
k1 = 0.5; k2 = 0.2; X0 = 10; S1 = 0; S2 = 0; const X0
/* @iridium {"note": "metadata block stays"} */
"""
models = {
    "toy": ANT,
    "chain": "J: A -> B; k*A; A = 1; B = 0; k = 0.2",
    "self_boundary": "J: A -> A; k*A; A = 1; k = 0.2; const A",
    "branch": """model branch
  compartment cell = 1;
  species A in cell, B in cell, C in cell, D in cell, E in cell;
  J1: A -> B; k1*A
  J2: B -> C + D; k2*B
  J3: C -> A; k3*C*E
  J4: 2 D -> ; k4*D
  J5: -> E; k5
  A = 5; B = 0; C = 0; D = 0; E = 1
  k1 = 0.1; k2 = 0.2; k3 = 0.3; k4 = 0.05; k5 = 0.01
end
""",
    "generated": te.loada(ANT).getCurrentAntimony(),
}
for f in ("render-l3v1.xml", "render-l2v4.xml", "layout-l3v1.xml"):
    sbml = (ROOT / "server/tests/data" / f).read_text()
    models[f.replace(".xml", "").replace("-", "_")] = preserve(te.sbmlToAntimony(sbml), sbml)

CHEBI = "http://identifiers.org/chebi/CHEBI:17234"
edits = [
    ("toy", [{"op": "addSpecies", "id": "E", "initial": 2},
             {"op": "addReaction", "id": "J3", "reactants": [{"id": "S2", "stoich": 2}], "products": [], "rate": "k3*E*S2"},
             {"op": "setValue", "id": "k3", "value": 0.1}]),
    ("toy", [{"op": "setValue", "id": "k1", "value": 0.75}, {"op": "setRateLaw", "id": "J1", "rate": "k1*X0/(1+S1)"}]),
    ("toy", [{"op": "renameSpecies", "id": "S1", "newId": "Glc"}]),
    ("toy", [{"op": "removeReaction", "id": "J2"}]),
    ("toy", [{"op": "removeSpecies", "id": "S2", "cascade": True}]),
    ("toy", [{"op": "annotate", "id": "S1", "uri": CHEBI}, {"op": "annotate", "id": "S1", "uri": CHEBI},
             {"op": "annotate", "id": "J1", "qualifier": "isVersionOf", "uri": "http://identifiers.org/ec-code/2.7.1.1"}]),
    ("toy", [{"op": "setLayout", "positions": {"S1": {"x": 10, "y": 20}, "J1": {"x": 5.5, "y": 6}}},
             {"op": "renameSpecies", "id": "S1", "newId": "A"}, {"op": "setLayout", "positions": {"J1": None, "S2": {"x": 1e-7, "y": 2.25}}}]),
    ("toy", [{"op": "addSpecies", "id": "B9", "boundary": True, "compartment": "default_compartment", "initial": 1.5}]),
    ("toy", [{"op": "addReaction", "id": "J7", "reactants": "S2", "products": ["S1"], "rate": "k2*S2", "reversible": False}]),
    ("toy", [{"op": "unannotate", "id": "S1", "uri": "http://a/1"}]),
    ("generated", [{"op": "addSpecies", "id": "Z", "initial": 1}, {"op": "addReaction", "id": "J9", "reactants": ["S2"], "products": ["Z"], "rate": "k2*S2"}]),
    ("generated", [{"op": "removeSpecies", "id": "S2", "cascade": True}, {"op": "setValue", "id": "k2", "value": 3}]),
    ("branch", [{"op": "removeSpecies", "id": "E", "cascade": True}, {"op": "setRateLaw", "id": "J1", "rate": "k1*A/(1+B)"}]),
    ("branch", [{"op": "renameSpecies", "id": "D", "newId": "Dimer"}, {"op": "setLayout", "positions": {"Dimer": {"x": 400, "y": 50}}}]),
    ("render_l3v1", [{"op": "setLayout", "positions": {"S": {"x": 70, "y": 180}}}]),
    ("render_l3v1", [{"op": "addSpecies", "id": "Q", "initial": 1}, {"op": "addReaction", "id": "J9", "reactants": ["P"], "products": ["Q"], "rate": "k*P"}, {"op": "setValue", "id": "k", "value": 0.1}]),
    ("layout_l3v1", [{"op": "removeReaction", "id": next(iter(P.structure(models["layout_l3v1"])["reactions"]))}]),
]
errors = [
    ("toy", [{"op": "addSpecies", "id": "S1"}]), ("toy", [{"op": "addSpecies", "id": "1bad"}]),
    ("toy", [{"op": "renameSpecies", "id": "S1", "newId": "S2"}]), ("toy", [{"op": "removeSpecies", "id": "S2"}]),
    ("toy", [{"op": "annotate", "id": "S1", "qualifier": "bogus", "uri": CHEBI}]), ("toy", [{"op": "nope"}]),
    ("toy", [{"op": "setRateLaw", "id": "J1", "rate": "a; b"}]), ("toy", [{"op": "setValue", "id": "k1"}]),
]
validate = ["J1: S1 -> ; k*(; S1 = 1", ANT + "species Lonely; Lonely = 1\n", "J1: S1 -> ; k/S1; k = 1; S1 = 0",
            "J1: S1 -> ; k; k = 1; S1 = 1", "J1: -> ; k; k = 1"]
models["toy_multi"] = ANT + 'S1 identity "http://a/1", "http://a/2"\n'
edits.append(("toy_multi", [{"op": "unannotate", "id": "S1", "uri": "http://a/1"}]))

def strip(v):
    v = dict(v); v.pop("runtimeSec", None); return v

(OUT / "models.json").write_text(json.dumps(models, indent=1))
(OUT / "graph.json").write_text(json.dumps({k: P.graph(Ctx(m), {}) for k, m in models.items()}))
out = []
for name, ops in edits:
    r = P.edit(Ctx(models[name]), {"ops": ops})
    out.append({"model": name, "ops": ops, "antimony": r["antimony"], "diff": r["diff"], "validation": strip(r["validation"]),
                "graph": P.graph(Ctx(r["antimony"]), {})})
for name, ops in errors:
    try:
        P.edit(Ctx(models[name]), {"ops": ops}); raise SystemExit("expected error")
    except ValueError as e:
        out.append({"model": name, "ops": ops, "error": str(e)})
(OUT / "edit.json").write_text(json.dumps(out, indent=1))
(OUT / "validate.json").write_text(json.dumps([{"antimony": s, "report": strip(P.validate(s))} for s in validate], indent=1))
print("ok", len(models), len(out))
