"""script.run: run user Python in a separate `python3 -I` process with te, rr, publish() and apply_model() preloaded.

The script runs with the user's own privileges (no sandbox); the UI says so. Results come back through files in the
job's temp dir (not stdout markers), so print() output can never be mistaken for a result.
Design borrowed from Nitro Workbench src/python_runner.py.
"""
import base64
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import PureWindowsPath

from user_paths import data_dir

# Each project keeps its scripts and whatever they write (CSV, PNG, ...) in one real folder, so old runs can be reopened.
PROJECTS = os.path.expanduser(os.environ.get("HWACHA_PROJECTS", str(data_dir() / "projects")))
TEXT = {".py", ".txt", ".csv", ".tsv", ".json", ".ant", ".xml", ".sbml", ".md", ".log"}
IMAGE = {".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".svg": "image/svg+xml", ".gif": "image/gif"}
MAX_READ = 4 * 1024 * 1024


def _pid(payload):
    """payload["project"] as a folder name; ids are app-generated, but sanitise anyway (trust boundary)."""
    return re.sub(r"[^A-Za-z0-9_.-]", "_", str(payload.get("project") or "default"))[:80].strip(".") or "default"


def project_dir(payload):
    """The folder for payload["project"], created if missing."""
    d = os.path.join(PROJECTS, _pid(payload))
    os.makedirs(d, exist_ok=True)
    return d


def file_path(payload):
    """A plain file name inside the project folder; no paths, no hidden files."""
    name = str(payload.get("name") or "")
    if not name or name != os.path.basename(name) or name.startswith(".") or "\\" in name:
        raise ValueError(f"Invalid file name {name!r}")
    if os.name == "nt" and (PureWindowsPath(name).is_reserved() or name.endswith((".", " "))
                            or any(c in '<>:"|?*' or ord(c) < 32 for c in name)):
        raise ValueError(f"Invalid file name {name!r}")
    return os.path.join(project_dir(payload), name)


def files(ctx, payload):
    d = project_dir(payload)
    out = []
    for e in os.scandir(d):
        if e.is_file() and not e.name.startswith("."):
            st = e.stat()
            ext = os.path.splitext(e.name)[1].lower()
            out.append({"name": e.name, "size": st.st_size, "modified": st.st_mtime,
                        "kind": "script" if ext == ".py" else "output"})
    out.sort(key=lambda f: (f["kind"] != "script", -f["modified"]))
    return {"dir": d, "files": out}


def read(ctx, payload):
    p = file_path(payload)
    ext = os.path.splitext(p)[1].lower()
    size = os.path.getsize(p)
    if size > MAX_READ:
        return {"name": os.path.basename(p), "tooLarge": True, "size": size}
    if ext in IMAGE:
        with open(p, "rb") as f:
            return {"name": os.path.basename(p), "image": f"data:{IMAGE[ext]};base64,{base64.b64encode(f.read()).decode()}"}
    with open(p, "rb") as f:
        raw = f.read()
    if ext not in TEXT and b"\0" in raw[:4096]:
        return {"name": os.path.basename(p), "binary": True, "size": size}
    return {"name": os.path.basename(p), "text": raw.decode("utf-8", errors="replace")}


def save(ctx, payload):
    p = file_path(payload)
    if not p.endswith(".py"):
        raise ValueError("Scripts are saved as .py files.")
    with open(p, "w", encoding="utf-8") as f:
        f.write(payload.get("code") or "")
    return {"name": os.path.basename(p), "dir": os.path.dirname(p)}


def delete(ctx, payload):
    os.remove(file_path(payload))
    return {"deleted": payload["name"]}


def delete_project(ctx, payload):
    """Remove a deleted project's whole script folder. Only ever a direct child of PROJECTS."""
    if not payload.get("project"):
        raise ValueError("Give the project id whose folder to delete.")
    root = os.path.realpath(PROJECTS)
    d = os.path.realpath(os.path.join(root, _pid(payload)))
    if os.path.dirname(d) != root:
        raise ValueError(f"Refusing to delete {d}: not a project folder inside {root}")
    existed = os.path.isdir(d)
    if existed:
        shutil.rmtree(d)
    return {"deleted": os.path.basename(d), "existed": existed}


PYTHON = sys.executable  # the server's own Nitro-only Python, so scripts use the same engine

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
        if payload.get("name"):  # run = save, so the script list matches what ran
            save(ctx, payload)
        # cwd is the project folder: files the script writes stay there and show up in the file list
        cwd = project_dir(payload) if payload.get("project") else job
        proc = subprocess.Popen([PYTHON, "-Iu", "-X", "utf8", os.path.join(job, "runner.py"), job], cwd=cwd,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8",
                                errors="replace", bufsize=1,
                                creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)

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


HANDLERS = {"script.run": run, "script.files": files, "script.read": read, "script.save": save, "script.delete": delete,
            "script.deleteProject": delete_project}
