"""BioBit check: an exact duplicate species is flagged redundant. Run: python3 tests/test_val_biobit.py"""
import pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
import tellurium_nitro as te
from features import val_biobit as vb, HANDLERS

# D1 follows exactly the same law and start as S1, so it carries no extra information.
ANT = """J1: S1 -> S2; k1*S1; J2: S2 -> ; k2*S2; J3: D1 -> ; k1*D1; J4: -> S3; k3; J5: S3 -> ; k4*S3
k1 = 0.3; k2 = 0.1; k3 = 1; k4 = 0.2; S1 = 10; D1 = 10; S2 = 0; S3 = 0"""

class Ctx:
    cancelled = False
    source = ANT
    def model(self): return te.loada(ANT)
    def fresh_model(self): return te.loada(ANT)
    def progress(self, d): pass

assert HANDLERS["val.biobit.run"] is vb.run and vb.TOOL["status"] == "proposed"
r = vb.run(Ctx(), {"target": "S2", "horizon": 1, "tEnd": 30, "points": 121})
assert r["verdict"] == "pass", r["summary"]
assert r["settings"]["search"] == "exhaustive"
red = set(r["redundant"])
assert red & {"S1", "D1"}, r["redundant"]  # one of the twin pair must be flagged
assert "S3" not in red, r["redundant"]       # independent species is not a duplicate
twin = next(p for p in r["species"] if p["species"] == "D1")["mostSimilar"]
assert twin["species"] == "S1" and twin["corr"] > 0.9999, twin
assert r["limitations"] and isinstance(r["runtimeSec"], float)
assert vb.run(Ctx(), {})["verdict"] == "error"
print("ok:", r["summary"], f"({r['runtimeSec']}s)")
for row in r["ranking"]: print("  ", row)
