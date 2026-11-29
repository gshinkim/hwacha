"""python3 server/tests/test_validation.py — structural checks and the val.* collector with a fake ctx."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import tellurium_nitro as te

import features

MODEL = """
J1: S1 -> S2; k1*S1
J2: S2 -> ; k2*S2
J3: X -> S3; k3*S4
J4: Z -> W; kz*Z
J5: A -> B; -kn
S1=10; S2=0; S3=0; S4=0; X=1; Z=0; W=0; A=1; B=0
k1=0.1; k2=0.2; k3=1; kz=1; kn=1; kunused=5
"""


class Ctx:
    def __init__(self, src):
        self.source, self.cancelled, self.events = src, False, []

    def model(self):
        return te.loada(self.source)

    fresh_model = model

    def progress(self, d):
        self.events.append(d)


ctx = Ctx(MODEL)
r = features.HANDLERS["val.structure.run"](ctx, {"timeEnd": 10})
print(r["verdict"], r["summary"], f"{r['runtimeSec']:.3f}s")
for f in r["findings"]:
    print(" ", f["severity"], f["where"], "-", f["message"])
where = {(f["severity"], f["where"]) for f in r["findings"]}
assert ("info", "species S1") in where     # only consumed
assert ("warning", "species S3") in where  # only produced
assert ("warning", "species W") in where   # unreachable (Z starts at 0)
assert ("warning", "reaction J4") in where
assert ("info", "parameter kunused") in where
assert ("info", "parameter k1") not in where
assert ("error", "species B") in where     # negative rate drives B below 0
assert r["verdict"] == "fail" and r["limitations"]

clean = features.HANDLERS["val.structure.run"](Ctx("J1: S1 -> S2; k*S1\nJ2: S2 -> S1; k*S2\nS1=1; k=1"), {})
assert clean["verdict"] == "pass", clean
assert not [f for f in clean["findings"] if f["severity"] != "info"], clean["findings"]

tools = features.HANDLERS["val.tools"](ctx, {})["tools"]
assert "structure" in {t["id"] for t in tools}, tools
out = features.HANDLERS["val.runAll"](ctx, {"tools": ["structure", "nope"]})
assert [x["verdict"] for x in out["reports"]] == ["fail", "error"], out
assert ctx.events[-1] == {"done": 2, "total": 2}
every = features.HANDLERS["val.runAll"](ctx, {})["reports"]
assert len(every) == len(tools)
print("ok:", len(tools), "tools:", [(x["tool"], x["verdict"]) for x in every])

data = {"time": [0, 1, 2, 3, 4, 5, 6, 7], "series": {"S1": [10, 9, 8.2, 7.4, 6.7, 6.1, 5.5, None]},
        "sd": {"S1": [0.1] * 8}}
withdata = features.HANDLERS["val.runAll"](ctx, {"data": data})["reports"]
assert all(x["verdict"] in ("pass", "fail", "inconclusive", "error") for x in withdata)
print("with data:", [(x["tool"], x["verdict"], x["summary"][:60]) for x in withdata])
