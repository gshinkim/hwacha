"""BioReceipt adapter check. Run: python3 tests/test_val_bioreceipt.py"""
import pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
import tellurium_nitro as te
from features.val_bioreceipt import run, HANDLERS, TOOL


class Ctx:
    cancelled = False

    def __init__(self, ant):
        self.source = ant

    def model(self):
        return te.loada(self.source)

    def progress(self, d):
        pass


ANT = "A = 20; B = 30; k = 0.3; compartment c = 2; S in c; S = 4; J: S -> ; k*S; T := A + B"
assert "val.bioreceipt.run" in HANDLERS and TOOL["id"] == "bioreceipt"

# Planted contradiction: A=20, B=30 from the model, user claims A + B == 70.
r = run(Ctx(ANT), {"assertions": [{"id": "sum", "expr": "A + B == 70", "source": "notebook p.3"},
                                  {"id": "kpos", "expr": "k > 0"}]})
assert r["verdict"] == "fail", r
core = {a["id"] for a in r["findings"][0]["evidence"]["core"]}
assert core == {"value:A", "value:B", "claim:sum"}, core
assert any(a["source"] == "notebook p.3" for a in r["findings"][0]["evidence"]["core"])

# Consistent claims pass; the linear assignment rule T := A + B is used (T == 50 holds, T > 60 fails).
assert run(Ctx(ANT), {"assertions": [{"id": "t", "expr": "T = 50"}, {"id": "s", "expr": "0 <= S <= 5"}]})["verdict"] == "pass"
r2 = run(Ctx(ANT), {"assertions": [{"id": "t", "expr": "T > 60"}]})
assert r2["verdict"] == "fail" and {a["id"] for a in r2["findings"][0]["evidence"]["core"]} == {"value:A", "value:B", "rule:T", "claim:t"}, r2

# Strict inequality edge: k < 0.3 contradicts k = 0.3; k <= 0.3 does not.
assert run(Ctx(ANT), {"assertions": [{"id": "x", "expr": "k < 0.3"}]})["verdict"] == "fail"
assert run(Ctx(ANT), {"assertions": [{"id": "x", "expr": "k <= 0.3"}]})["verdict"] == "pass"

# Nonlinear and unknown-symbol claims are rejected, not approximated; nonlinear rules are listed as not analysed.
r3 = run(Ctx(ANT + "; P := A*k"), {"assertions": [{"id": "n", "expr": "A*k == 6"}, {"id": "u", "expr": "Z == 1"}]})
assert r3["verdict"] == "pass" and sum(f["severity"] == "warning" for f in r3["findings"]) == 2, r3
assert any("rule:P" in f["message"] for f in r3["findings"] if f["severity"] == "info"), r3
print("val_bioreceipt OK")
