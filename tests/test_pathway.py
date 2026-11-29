"""Checks server/features/pathway.py with a fake ctx. Run: python3 tests/test_pathway.py"""
import pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
import features
from features import pathway as P

ANT = """// toy chain, comment must survive
J1: X0 -> S1; k1*X0   // inflow
J2: S1 -> S2; k2*S1
k1 = 0.5; k2 = 0.2; X0 = 10; S1 = 0; S2 = 0; const X0
/* @iridium {"note": "metadata block stays"} */
"""
CHEBI = "http://identifiers.org/chebi/CHEBI:17234"


class Ctx:
    def __init__(self, source): self.source, self.cancelled = source, False


def edit(ops, src=ANT):
    return features.HANDLERS["pathway.edit"](Ctx(src), {"ops": ops})


def ok(r):
    assert r["validation"]["verdict"] == "pass", r["validation"]
    assert "// toy chain, comment must survive" in r["antimony"] and "@iridium" in r["antimony"] and "// inflow" in r["antimony"]
    return r["antimony"]


def raises(ops, text, src=ANT):
    try:
        edit(ops, src)
    except ValueError as e:
        assert text in str(e), e
        return
    raise AssertionError(f"expected error {text!r}")


g = features.HANDLERS["pathway.graph"](Ctx(ANT), {})
kinds = {n["id"]: n["kind"] for n in g["nodes"]}
assert kinds == {"X0": "boundary", "S1": "species", "S2": "species", "J1": "reaction", "J2": "reaction"}, kinds
assert {"source": "S1", "target": "J2", "role": "reactant", "stoich": 1.0} in g["edges"], g["edges"]

# addSpecies + addReaction (with stoichiometry and a modifier in the rate law)
a = ok(edit([{"op": "addSpecies", "id": "E", "initial": 2},
             {"op": "addReaction", "id": "J3", "reactants": [{"id": "S2", "stoich": 2}], "products": [], "rate": "k3*E*S2"},
             {"op": "setValue", "id": "k3", "value": 0.1}]))
g = P.graph(Ctx(a), {})
assert {"source": "S2", "target": "J3", "role": "reactant", "stoich": 2.0} in g["edges"], g["edges"]
assert {"source": "E", "target": "J3", "role": "modifier", "stoich": 0} in g["edges"], g["edges"]
raises([{"op": "addSpecies", "id": "S1"}], "already exists")
raises([{"op": "addSpecies", "id": "1bad"}], "not a valid id")

# setValue replaces the existing number in place; setRateLaw keeps the trailing comment
r = edit([{"op": "setValue", "id": "k1", "value": 0.75}, {"op": "setRateLaw", "id": "J1", "rate": "k1*X0/(1+S1)"}])
a = ok(r)
assert "k1 = 0.75; k2 = 0.2" in a and "J1: X0 -> S1; k1*X0/(1+S1)   // inflow" in a, a
assert [d["kind"] for d in r["diff"]] == ["change", "change"], r["diff"]
raises([{"op": "setValue", "id": "k1", "value": float("nan")}], "finite")

# renameSpecies touches code, not comments
a = ok(edit([{"op": "renameSpecies", "id": "S1", "newId": "Glc"}]))
assert "J1: X0 -> Glc; k1*X0" in a and "Glc = 0" in a and "S1" not in a.replace("must survive", ""), a
raises([{"op": "renameSpecies", "id": "S1", "newId": "S2"}], "already used")

# removeReaction / removeSpecies (refused while used, cascade removes reactions, declarations cleaned)
a = ok(edit([{"op": "removeReaction", "id": "J2"}]))
assert "J2" not in a and "J1:" in a
raises([{"op": "removeSpecies", "id": "S2"}], "takes part in J2")
r = edit([{"op": "removeSpecies", "id": "S2", "cascade": True}])
a = r["antimony"]
assert "S2" not in a and "J2" not in a and "S1 = 0; const X0" in a, a
src = "species $X0, S1, S9;\nJ1: X0 -> S1; k*X0; k = 1; X0 = 1; S9 = 3\n"
a = edit([{"op": "removeSpecies", "id": "S9"}], src)["antimony"]
assert "S9" not in a and "species $X0, S1;" in a, a

# annotate / unannotate as Antimony CV terms, read back through SBML
a = ok(edit([{"op": "annotate", "id": "S1", "uri": CHEBI}, {"op": "annotate", "id": "S1", "uri": CHEBI},
             {"op": "annotate", "id": "J1", "qualifier": "isVersionOf", "uri": "http://identifiers.org/ec-code/2.7.1.1"}]))
assert a.count(CHEBI) == 1 and f'S1 identity "{CHEBI}"' in a, a
nodes = {n["id"]: n for n in P.graph(Ctx(a), {})["nodes"]}
assert nodes["S1"]["annotations"] == [{"qualifier": "is", "uri": CHEBI}], nodes["S1"]
assert nodes["J1"]["annotations"][0]["qualifier"] == "isVersionOf", nodes["J1"]
b = ok(edit([{"op": "unannotate", "id": "S1", "uri": CHEBI}], a))
assert CHEBI not in b and all(n["annotations"] == [] for n in P.graph(Ctx(b), {})["nodes"] if n["id"] == "S1")
multi = ANT + 'S1 identity "http://a/1", "http://a/2"\n'
b = edit([{"op": "unannotate", "id": "S1", "uri": "http://a/1"}], multi)["antimony"]
assert 'S1 identity "http://a/2"' in b and "http://a/1" not in b, b
raises([{"op": "annotate", "id": "S1", "qualifier": "bogus", "uri": CHEBI}], "unknown qualifier")

# layout round-trips through a comment, also through a later rename and an engine reload
a = ok(edit([{"op": "setLayout", "positions": {"S1": {"x": 10, "y": 20}, "J1": {"x": 5, "y": 6}}}]))
assert "/* @layout " in a
a = ok(edit([{"op": "setLayout", "positions": {"S2": {"x": 1, "y": 2}}}, {"op": "renameSpecies", "id": "S1", "newId": "A"}], a))
pos = {n["id"]: (n.get("x"), n.get("y")) for n in P.graph(Ctx(a), {})["nodes"]}
assert pos["A"] == (10, 20) and pos["S2"] == (1, 2) and pos["J1"] == (5, 6), pos
assert edit([], a)["antimony"] == a and edit([], a)["diff"] == []

# works on engine-regenerated Antimony (model ... end block) too
import tellurium_nitro as te
gen = te.loada(ANT).getCurrentAntimony()
a = edit([{"op": "addSpecies", "id": "Z", "initial": 1}, {"op": "addReaction", "id": "J9", "reactants": ["S2"], "products": ["Z"], "rate": "k2*S2"}], gen)
assert a["validation"]["verdict"] == "pass", a["validation"]
assert a["antimony"].rstrip().endswith("end"), a["antimony"][-200:]

# validateEdit: compile error, dangling species, NaN, negative
V = lambda s: features.HANDLERS["pathway.validateEdit"](Ctx(ANT), {"antimony": s})
rep = V("J1: S1 -> ; k*(; S1 = 1")
assert rep["verdict"] == "fail" and "compile" in rep["findings"][0]["message"], rep
rep = V(ANT + "species Lonely; Lonely = 1\n")
assert any("Lonely" in f["message"] and "dangling" in f["message"] for f in rep["findings"]), rep
rep = V("J1: S1 -> ; k/S1; k = 1; S1 = 0")
assert rep["verdict"] == "fail" and any(f["severity"] == "error" and ("non-finite" in f["message"] or "simulation" in f["message"]) for f in rep["findings"]), rep
rep = V("J1: S1 -> ; k; k = 1; S1 = 1")
assert any("negative" in f["message"] for f in rep["findings"]), rep
assert set(rep) >= {"tool", "verdict", "summary", "findings", "limitations", "runtimeSec"}
print("pathway OK")
