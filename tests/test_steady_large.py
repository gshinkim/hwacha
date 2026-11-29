"""Steady state on the 500-species bench model through the server's loader. Run: python3 tests/test_steady_large.py"""
import math, pathlib, sys
ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "server"))
import nitro_server

s = nitro_server.Session()
s.model((ROOT / "tests/bench_models/net_500_1.ant").read_text())
out = s.steady_state(s.rr, {})
vals = [c["value"] for c in out["concentrations"]]
assert len(vals) == 501 and all(v is not None and math.isfinite(v) for v in vals), vals[:5]
assert out["value"] is not None and out["value"] < 1e-6, out["value"]
assert dict((c["name"], c["value"]) for c in out["concentrations"])["X0"] == 10  # const species stays constant
print("ok: 500-species steady state, residual", out["value"])
