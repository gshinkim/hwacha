"""python3 tests/test_val_bioproof.py  (from server/). Calls val.bioproof.run with a fake ctx."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import tellurium_nitro as te
from features import val_bioproof as vb


class Ctx:
    def __init__(self, ant):
        self.rr, self.source, self.cancelled = te.loada(ant), ant, False

    def model(self):
        return self.rr


CHAIN = "J1: A -> B; k1*A; J2: B -> C; k2*B; k1=1; k2=0.5; A=10; B=0; C=0"
LEAK = CHAIN + "; J3: C -> ; k3*C; k3=0.1"
ABC = [{"kind": "conserved", "species": ["A", "B", "C"]}]

r = vb.run(Ctx(CHAIN), {"claims": ABC})
f = r["findings"][0]
assert r["verdict"] == "pass", r
assert f["evidence"]["certificate"]["cTN"] == ["0", "0"] and f["evidence"]["totalAmount"] == "10", f
if os.path.isfile(vb.BIOPROOF_BIN):
    assert f["evidence"]["bioproof"]["status"] == "verified", f

r = vb.run(Ctx(LEAK), {"claims": ABC})
f = r["findings"][0]
assert r["verdict"] == "fail" and f["where"] == "reaction J3" and f["evidence"]["residuals"]["J3"] == "-1", r
if os.path.isfile(vb.BIOPROOF_BIN):
    assert f["evidence"]["bioproof"]["status"] == "disproven", f

# discovery: chain has exactly one law A+B+C; leak has none
r = vb.run(Ctx(CHAIN), {})
laws = [f["evidence"]["coefficients"] for f in r["findings"] if "coefficients" in f["evidence"]]
assert r["verdict"] == "pass" and laws == [{"A": "1", "B": "1", "C": "1"}], r
r = vb.run(Ctx(LEAK), {})
assert r["verdict"] == "pass" and "No conservation laws" in r["summary"], r

# rational coefficients and a 2:1 dimerisation: 2*M + D... law is M + 2*D
r = vb.run(Ctx("J1: 2 M -> D; k*M^2; J2: D -> 2 M; q*D; k=1; q=1; M=4; D=1"),
           {"claims": [{"kind": "conserved", "coefficients": {"M": "1/2", "D": 1}}]})
assert r["verdict"] == "pass" and r["findings"][0]["evidence"]["totalAmount"] == "3", r

# events make the claim unknown, not verified
r = vb.run(Ctx(CHAIN + "; at time > 1: A = 5"), {"claims": ABC})
assert r["verdict"] == "inconclusive", r

# unknown species -> unknown
r = vb.run(Ctx(CHAIN), {"claims": [{"kind": "conserved", "species": ["A", "Z"]}]})
assert r["verdict"] == "inconclusive", r
print("ok", r["runtimeSec"])
