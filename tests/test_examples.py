"""Every built-in example compiles and simulates 0..20 on Nitro. Run: python3 tests/test_examples.py"""
import pathlib, sys
import numpy as np
import tellurium_nitro as te

DIR = pathlib.Path(__file__).resolve().parent.parent / "hwacha/src/assets/examples"
# Upstream WebIridium example, not extracted here: rate-rule params h1/h2 have no initial value.
KNOWN_FAIL = {"Two-Tank-Model.ant"}
failed = {}
files = sorted(p for p in DIR.iterdir() if p.suffix in (".ant", ".txt"))
for p in files:
    try:
        r = te.loada(p.read_text())
        res = np.asarray(r.simulate(0, 20, 101))
        assert res.shape[0] == 101 and np.isfinite(res).all(), "non-finite or short result"
        print(f"ok   {p.name}")
    except Exception as e:
        failed[p.name] = f"{type(e).__name__}: {str(e).splitlines()[0] if str(e) else ''}"
        print(f"FAIL {p.name}: {failed[p.name]}")
print(f"{len(files) - len(failed)}/{len(files)} examples simulate")
new = set(failed) - KNOWN_FAIL
if new: print("unexpected failures:", sorted(new))
sys.exit(1 if new else 0)
