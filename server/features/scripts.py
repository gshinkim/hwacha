"""script.run: run user Python in a separate `python3 -I` process with te, rr, publish() and apply_model() preloaded.

The script runs with the user's own privileges (no sandbox); the UI says so. Results come back through files in the
job's temp dir (not stdout markers), so print() output can never be mistaken for a result.
Design borrowed from Nitro Workbench src/python_runner.py.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time

PYTHON = "/opt/homebrew/bin/python3" if os.path.exists("/opt/homebrew/bin/python3") else sys.executable

RUNNER = r'''
import json, sys
from pathlib import Path
import numpy as np
import tellurium_nitro as te

job = Path(sys.argv[1])
rr = te.loada((job / "model.ant").read_text(encoding="utf-8"))


def publish(result, columns=None):
    """Send a numeric table to the Results panel. First column is the x axis (time if present)."""
    if columns is None:
        columns = getattr(result, "colnames", None) or None
    values = np.asarray(result, dtype=float)
    if values.ndim == 1:
        values = values.reshape(-1, 1)
    if values.ndim != 2 or not all(values.shape):
        raise ValueError("publish() expects a nonempty 2-D numeric table.")
    if values.shape[0] * values.shape[1] > 2_000_000:
        raise ValueError("publish() is limited to 2 million cells.")
    columns = [str(c).strip("[]") for c in (columns or [f"col{i}" for i in range(values.shape[1])])]
    if len(columns) != values.shape[1]:
        raise ValueError(f"{len(columns)} column names for {values.shape[1]} columns.")
    rows = [[float(v) if np.isfinite(v) else None for v in r] for r in values]
    tmp = job / "publish.tmp"
    tmp.write_text(json.dumps({"columns": columns, "rows": rows}), encoding="utf-8")
    tmp.replace(job / "publish.json")


def apply_model(antimony=None):
    """Propose Antimony (default: rr's current state) to the editor. The user must press Apply."""
    text = rr.getCurrentAntimony() if antimony is None else str(antimony)
    tmp = job / "model.tmp"
    tmp.write_text(text, encoding="utf-8")
    tmp.replace(job / "model.out")


ns = {"__name__": "__main__", "np": np, "te": te, "rr": rr, "publish": publish, "apply_model": apply_model}
exec(compile((job / "script.py").read_text(encoding="utf-8"), "script.py", "exec"), ns, ns)
'''


def run(ctx, payload):
    code = payload.get("code") or ""
    timeout = float(payload.get("timeout") or 600)
    job = tempfile.mkdtemp(prefix="nitro_script_")
    try:
        for name, text in (("runner.py", RUNNER), ("script.py", code), ("model.ant", ctx.source or "")):
            with open(os.path.join(job, name), "w", encoding="utf-8") as f:
                f.write(text)
        proc = subprocess.Popen([PYTHON, "-I", "-u", os.path.join(job, "runner.py"), job], cwd=job,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)

        def pump(stream, kind):
            for line in stream:
                ctx.progress({"stream": kind, "text": line})

        pumps = [threading.Thread(target=pump, args=(s, k), daemon=True)
                 for s, k in ((proc.stdout, "stdout"), (proc.stderr, "stderr"))]
        for t in pumps:
            t.start()
        deadline, timed_out = time.monotonic() + timeout, False
        while proc.poll() is None:
            if ctx.cancelled or time.monotonic() > deadline:
                timed_out = not ctx.cancelled
                proc.kill()
                break
            time.sleep(0.05)
        proc.wait()
        for t in pumps:
            t.join(2)
        if timed_out:
            ctx.progress({"stream": "stderr", "text": f"Killed after the {timeout:g} s timeout.\n"})
        out = {"exitCode": proc.returncode, "cancelled": bool(ctx.cancelled)}
        pub, model = os.path.join(job, "publish.json"), os.path.join(job, "model.out")
        if os.path.exists(pub):
            with open(pub, encoding="utf-8") as f:
                out["publish"] = json.load(f)
        if os.path.exists(model):
            with open(model, encoding="utf-8") as f:
                out["model"] = f.read()
        return out
    finally:
        shutil.rmtree(job, ignore_errors=True)


HANDLERS = {"script.run": run}
