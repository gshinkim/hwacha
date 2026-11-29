"""Rate-law checker: python3 tests/test_val_ratelaws.py (plain asserts, fake ctx, real tellurium_nitro)."""
import json
import os
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "server"))

import tellurium_nitro as te
from features import val_ratelaws as v


class Ctx:
    def __init__(self, source):
        self.source, self.cancelled = source, False

    def fresh_model(self):
        return te.loada(self.source)

    def progress(self, _):
        pass


def run(src, behavioural=False):
    return v.run(Ctx(src), {"behavioural": behavioural})


def codes(rep, rid=None):
    return sorted(f["evidence"]["code"] for f in rep["findings"]
                  if f.get("where") and (rid is None or f["where"] == f"reaction {rid}"))


PARAMS = "S = 10; P = 0; Vmax = 2; Km = 0.5; k = 0.1;"

# 1. Registry: the 18 shipped laws load and satisfy their own invariants (no R015).
laws, rejected = v.load_registry("/nonexistent")
assert len(laws) == 18 and not rejected, rejected

# 2. A clean Michaelis-Menten model: associated, nothing reported, both passes say so.
clean = f"J1: S -> P; Vmax*S/(Km + S)\nJ2: P -> ; k*P\n{PARAMS}"
rep = run(clean)
assert rep["verdict"] == "pass", rep["findings"]
assert rep["passes"] == ["structural"] and "Structure only" in rep["summary"]
assert {a["reaction"]: a["law"] for a in rep["associations"]} == {"J1": "michaelis_menten_irrev",
                                                                  "J2": "mass_action_irrev"}
assert codes(rep) == [], codes(rep)
rep = run(clean, behavioural=True)
assert rep["verdict"] == "pass" and rep["passes"] == ["structural", "behavioural"], rep["findings"]
assert codes(rep) == [], codes(rep)

# 3. Transposed Km/Vmax: the shape is perfect only if the names are swapped -> S007 error.
rep = run(f"J1: S -> P; Km*S/(Vmax + S)\n{PARAMS}")
assert rep["verdict"] == "fail" and codes(rep, "J1") == ["S007"], rep["findings"]
assert "Km" in rep["findings"][0]["evidence"]["found"]

# 4. The founding defect Vm*S/(Km + Km): duplicated operand.
rep = run(f"J1: S -> P; Vmax*S/(Km + Km)\n{PARAMS}")
assert "S004" in codes(rep, "J1"), rep["findings"]

# 5. '*' for '+' in the denominator, with behaviour: structural S003/S010 plus witnessed behavioural failures.
rep = run(f"J1: S -> P; Vmax*S/(Km*S + S)\n{PARAMS}", behavioural=True)
c = codes(rep, "J1")
assert {"S003", "S010"} & set(c) and {"D005", "D006"} <= set(c), c
d = [f for f in rep["findings"] if f["evidence"]["code"] == "D006"][0]
assert d["evidence"]["witness"], d

# 6. Annotation forces a law; an unregistered law id is reported.
rep = run(f"# @ratelaw no_such_law\nJ1: S -> P; Vmax*S/(Km + S)\n{PARAMS}")
assert codes(rep, "J1") == ["S013"], rep["findings"]

# 7. Mass action on two substrates and a dropped substrate.
rep = run("J1: A + B -> C; k*A*B\nA=1; B=1; k=1")
assert rep["verdict"] == "pass" and codes(rep) == [], rep["findings"]
rep = run("J1: A + B -> C; k*A\nA=1; B=1; k=1")
assert "S017" in codes(rep, "J1"), rep["findings"]

# 8. D101: a correct MM with Km = 0 and S starting at 0 cannot start.
rep = run("J1: S -> P; Vmax*S/(Km + S)\nS = 0; Vmax = 1; Km = 0", behavioural=True)
assert "D101" in codes(rep, "J1"), rep["findings"]

# 9. Nothing registered fits -> inconclusive, not pass.
rep = run("J1: S -> P; k*exp(-S)*sin(S)\nS=1; k=1")
assert rep["verdict"] == "inconclusive" and codes(rep) == ["S001"], rep

# 9b. An undeclared catalyst times MM: S006 (a warning) but no behavioural accusations of a correct model.
rep = run("J1: S -> P; Vmax*E*S/(Km + S)\nS=1; E=1; Vmax=1; Km=1", behavioural=True)
assert rep["verdict"] == "pass" and "S006" in codes(rep) and "D000" in codes(rep), rep["findings"]
assert not [c for c in codes(rep) if c.startswith("D00") and c != "D000"], rep["findings"]

# 10. User layer: a law that breaks its own invariants is rejected (R015); a valid one overrides by id.
with tempfile.TemporaryDirectory() as d:
    mm = json.load(open(os.path.join(v.BUILTIN_DIR, "michaelis_menten_irrev.json")))
    bad = dict(mm, id="bad_mm", invariants=[{"type": "value_at", "point": {"S": "Km"}, "equals": "Vm/3"}])
    json.dump(bad, open(os.path.join(d, "bad.json"), "w"))
    json.dump(dict(mm, name="My MM"), open(os.path.join(d, "mm.json"), "w"))
    open(os.path.join(d, "broken.json"), "w").write("{not json")
    laws, rejected = v.load_registry(d)
    assert sorted(r["code"] for r in rejected) == ["R001", "R015"], rejected
    assert laws["michaelis_menten_irrev"]["name"] == "My MM" and laws["michaelis_menten_irrev"]["layer"] == "user"

print("test_val_ratelaws: all passed")
