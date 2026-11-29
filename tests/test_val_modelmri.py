"""Check val.modelmri.run on synthetic data. Run: python3 tests/test_val_modelmri.py"""
import pathlib, sys
import numpy as np
import tellurium_nitro as te

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
from features.val_modelmri import HANDLERS, TOOL

run = HANDLERS["val.modelmri.run"]
DECAY = "J1: X0 -> S1; k1*X0; J2: S1 -> ; k2*S1; k1 = 0.5; k2 = 0.2; X0 = 10; S1 = 0; const X0"
OSC = "J1: -> A; w*B; J2: -> B; -w*A; w = 1; A = 1; B = 0"


class Ctx:
    def __init__(self, ant): self.ant, self.cancelled = ant, False
    def fresh_model(self): return te.loada(self.ant)
    def progress(self, d): pass


def truth(ant, t, sel, **vals):
    rr = te.loada(ant)
    for k, v in vals.items(): rr.setValue(k, v)
    rr.timeCourseSelections = ["time", sel]
    return np.asarray(rr.simulate(times=list(t)))[:, 1]


rng = np.random.default_rng(1)
t = np.linspace(0, 30, 61)
s1 = truth(DECAY, t, "[S1]")

ok = run(Ctx(DECAY), {"data": {"time": t.tolist(), "series": {"S1": (s1 + rng.normal(0, 0.3, t.size)).tolist()}}})
assert ok["verdict"] == "pass", ok["summary"]
assert ok["tool"] == TOOL["id"] and ok["limitations"] and ok["scores"]["S1"] > 0

wrong = truth(DECAY, t, "[S1]", k2=0.3)  # data from k2 = 0.3, model says 0.2
bad = run(Ctx(DECAY), {"data": {"time": t.tolist(), "series": {"S1": (wrong + rng.normal(0, 0.3, t.size)).tolist()}}})
assert bad["verdict"] == "fail", bad["summary"]
msg = bad["findings"][-1]["message"]
assert "systematic residual structure" in msg or "autocorrelated" in msg, msg

short = run(Ctx(DECAY), {"data": {"time": t[:6].tolist(), "series": {"S1": s1[:6].tolist()}}})
assert short["verdict"] == "inconclusive", short

# Oscillator with wrong frequency: should fail and name the period mismatch.
to = np.linspace(0, 60, 301)
a = truth(OSC, to, "[A]", w=1.15) + rng.normal(0, 0.05, to.size)
osc = run(Ctx(OSC), {"data": {"time": to.tolist(), "series": {"A": a.tolist(), "nope": a.tolist()}}})
assert osc["verdict"] == "fail", osc["summary"]
assert any("period mismatch" in f["message"] for f in osc["findings"]), [f["message"] for f in osc["findings"]]
assert any(f["where"] == "nope" and f["severity"] == "warning" for f in osc["findings"])
a_ok = truth(OSC, to, "[A]") + rng.normal(0, 0.05, to.size)
assert run(Ctx(OSC), {"data": {"time": to.tolist(), "series": {"A": a_ok.tolist()}}})["verdict"] == "pass"

# Non-uniform times not starting at 0, with stated SD.
tn = np.sort(rng.uniform(1, 30, 40))
yn = truth(DECAY, np.concatenate([[0], tn]), "[S1]")[1:] + rng.normal(0, 0.3, tn.size)
r = run(Ctx(DECAY), {"data": {"time": tn.tolist(), "series": {"S1": yn.tolist()}, "sd": {"S1": 0.3}}})
assert r["verdict"] == "pass", r["summary"]
assert run(Ctx(DECAY), {"data": {"time": [], "series": {}}})["verdict"] == "error"

# False-fail rate on pure noise stays near alpha (Bonferroni, so at or below 0.05).
fails = sum(run(Ctx(DECAY), {"data": {"time": t.tolist(), "series": {"S1": (s1 + np.random.default_rng(s).normal(0, 0.3, t.size)).tolist()}}})["verdict"] == "fail" for s in range(40))
assert fails <= 5, fails
print(f"val_modelmri OK (noise false-fail {fails}/40)")
