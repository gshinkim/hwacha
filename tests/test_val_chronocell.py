"""ChronoCell check: the two-tank 100 L example. Run: python3 tests/test_val_chronocell.py"""
import json, math, pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
import tellurium_nitro as te
from features import val_chronocell as vc, HANDLERS

# Tank B drains into tank A, 100 L total. Morning (t=0): A=20, B=80. Afternoon (t=5): A=80, B=20.
ANT = f"J1: B -> A; k*B\nA = 20; B = 80; k = {math.log(4) / 5}"

class Ctx:
    cancelled = False
    source = ANT
    def model(self): return te.loada(ANT)
    def fresh_model(self): return te.loada(ANT)
    def progress(self, d): pass

pt = lambda s, t, v: {"species": s, "time": t, "value": v, "sd": 1}
assert HANDLERS["val.chronocell.run"] is vc.run and vc.TOOL["id"] == "chronocell"

ok = vc.run(Ctx(), {"data": [pt("A", 0, 20), pt("B", 0, 80), pt("A", 5, 80), pt("B", 5, 20)]})
assert ok["verdict"] == "pass", ok["summary"]

# The morning B reading (80 L) is filed as an afternoon reading: the composite holds 160 L.
bad = vc.run(Ctx(), {"data": [pt("A", 0, 20), pt("B", 0, 80), pt("A", 5, 80), pt("B", 5, 80)]})
assert bad["verdict"] == "fail", bad["summary"]
assert any(f["where"] == "species B" for f in bad["findings"]), bad["findings"]       # contributing measurement
assert any((f["where"] or "").startswith("conservation") for f in bad["findings"])     # exact certificate
assert len(bad["limitations"]) >= len(vc.DOC_LIMITATIONS)
json.dumps(bad, allow_nan=False)  # browser-safe JSON

assert vc.run(Ctx(), {})["verdict"] == "error"
assert vc.run(Ctx(), {"data": [pt("Z", 0, 1)]})["verdict"] == "error"
assert vc.run(Ctx(), {"data": [{"species": "A", "time": 0, "value": 1}]})["verdict"] == "error"  # sd required
bad_opts = vc.run(Ctx(), {"data": [pt("A", 0, 20)], "options": {"starts": "bad"}})
assert bad_opts["verdict"] == "error" and "Bad ChronoCell options" in bad_opts["summary"], bad_opts
print("ok:", ok["summary"], f"({ok['runtimeSec']}s)")
print("ok:", bad["summary"], f"({bad['runtimeSec']}s)")
for f in bad["findings"]: print("  ", f["severity"], f["where"], "-", f["message"])
