"""script.run check. Run: python3 tests/test_scripts.py"""
import pathlib, sys, threading, time
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
from features import HANDLERS

ANT = "J1: S1 -> S2; k*S1\nS1 = 10; S2 = 0; k = 0.1"


class Ctx:
    cancelled = False
    source = ANT
    def __init__(self): self.lines = []
    def progress(self, d): self.lines.append(d)


run = HANDLERS["script.run"]

c = Ctx()
r = run(c, {"code": "import sys\nprint('hi')\nprint('oops', file=sys.stderr)\n"
                    "publish(rr.simulate(0, 10, 11))\napply_model()\n"})
assert r["exitCode"] == 0 and not r["cancelled"], r
assert {"stream": "stdout", "text": "hi\n"} in c.lines and {"stream": "stderr", "text": "oops\n"} in c.lines, c.lines
p = r["publish"]
assert p["columns"][0] == "time" and "S1" in p["columns"] and len(p["rows"]) == 11, p["columns"]
assert abs(p["rows"][0][p["columns"].index("S1")] - 10) < 1e-9
assert "J1" in r["model"], r["model"]

# Errors are reported, not hidden.
c = Ctx()
r = run(c, {"code": "1/0"})
assert r["exitCode"] != 0 and "publish" not in r
assert any("ZeroDivisionError" in d["text"] for d in c.lines)

# Cancel kills the process.
c = Ctx()
threading.Timer(0.5, lambda: setattr(c, "cancelled", True)).start()
t0 = time.time()
r = run(c, {"code": "import time\ntime.sleep(30)"})
assert r["cancelled"] and time.time() - t0 < 10, r

# Timeout kills the process.
c = Ctx()
r = run(c, {"code": "import time\ntime.sleep(30)", "timeout": 0.5})
assert r["exitCode"] != 0 and any("timeout" in d["text"] for d in c.lines), r
print("test_scripts OK")
