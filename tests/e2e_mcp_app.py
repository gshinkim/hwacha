"""End to end against the OPEN Hwacha app: MCP server over stdio -> engine (47137) -> app window.
Needs Hwacha.app running. Run: python3 tests/e2e_mcp_app.py   (exit 1 if any step fails)"""
import json, pathlib, queue, subprocess, sys, tempfile, threading
import numpy as np

ROOT = pathlib.Path(__file__).resolve().parent.parent
MODEL = """model e2e_pathway
  J1: A -> B; k1*A
  J2: B -> C; k2*B
  A = 10; B = 0; C = 0
  k1 = 0.5; k2 = 0.15
end"""
TRUTH = {"k1": 0.5, "k2": 0.15}

mcp = subprocess.Popen([sys.executable, str(ROOT / "server/mcp_server.py"), "--root", tempfile.mkdtemp()],
                       stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1)
lines = queue.Queue()
threading.Thread(target=lambda: [lines.put(l) for l in mcp.stdout], daemon=True).start()
n, results = 0, []


def rpc(method, params=None):
    global n
    n += 1
    mcp.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n, "method": method, "params": params or {}}) + "\n")
    mcp.stdin.flush()
    while True:
        m = json.loads(lines.get(timeout=900))
        if m.get("id") == n:
            return m["result"]


def call(name, args=None):
    """-> (isError, structured result or text)."""
    r = rpc("tools/call", {"name": name, "arguments": args or {}})
    out = r.get("structuredContent")
    if out is None:
        t = r["content"][0]["text"]
        try:
            out = json.loads(t)
        except ValueError:
            out = t
    return r.get("isError", False), out


def step(label, name, args=None, check=lambda r: True, expect_error=False):
    err, r = call(name, args)
    try:
        ok = err == expect_error and bool(check(r))
        why = "" if ok else f"isError={err} -> {str(r)[:300]}"
    except Exception as e:  # a check that cannot even read the result is a fail, with the reason
        ok, why = False, f"{type(e).__name__}: {e} -> {str(r)[:300]}"
    results.append(ok)
    print(f"{'PASS' if ok else 'FAIL'}  {label}{'  ' + why if why else ''}", flush=True)
    return r


def noisy_csv():
    """A->B->C analytic solution at TRUTH, 5% multiplicative noise, sd column = 5% of the true value."""
    rng = np.random.default_rng(7)
    t = np.linspace(0.5, 20, 25)
    k1, k2 = TRUTH["k1"], TRUTH["k2"]
    a = 10 * np.exp(-k1 * t)
    b = 10 * k1 / (k2 - k1) * (np.exp(-k1 * t) - np.exp(-k2 * t))
    rows = ["time,A,A_sd,B,B_sd"]
    for ti, ai, bi in zip(t, a, b):
        rows.append(f"{ti:.4g},{ai * (1 + 0.05 * rng.standard_normal()):.6g},{0.05 * ai:.6g},"
                    f"{bi * (1 + 0.05 * rng.standard_normal()):.6g},{0.05 * bi:.6g}")
    return "\n".join(rows) + "\n"


def screenshot():
    pid = subprocess.run("pgrep -f 'Hwacha.app/Contents/MacOS' | head -1", shell=True, capture_output=True, text=True).stdout.strip()
    wid = subprocess.run(["swift", str(ROOT / "scripts/winshot.swift"), pid, "x"], capture_output=True, text=True).stdout.strip().splitlines()
    png = ROOT / "build/e2e.png"
    if pid and wid:  # app window only (-l <window id>), never the full screen
        subprocess.run(["screencapture", "-x", "-o", "-l", wid[-1], str(png)])
        subprocess.run(["sips", "-Z", "1600", str(png)], capture_output=True)
        print(f"      screenshot {png}", flush=True)
    else:
        print("      screenshot skipped: app window not found", flush=True)


def fit_ok(r):
    est = {p["id"]: p for p in r["parameters"]}
    print("      " + ", ".join(f"{k}={est[k]['estimate']:.4g} ci95={est[k]['ci95']} (truth {v})" for k, v in TRUTH.items()), flush=True)
    return r["status"] in ("converged", "maxiter") and all(
        abs(est[k]["estimate"] - v) / v < 0.15 and est[k]["ci95"] and est[k]["ci95"][0] <= est[k]["estimate"] <= est[k]["ci95"][1]
        for k, v in TRUTH.items())


try:
    rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "e2e", "version": "0"}})
    step("app_status", "app_status", check=lambda r: r["engine"] == "connected")
    p1 = step("app_projects_create 'E2E pathway'", "app_projects_create", {"name": "E2E pathway", "antimony": MODEL},
              check=lambda r: r["name"] == "E2E pathway" and r["id"])
    step("app_sim_time_course", "app_sim_time_course", {"start": 0, "end": 20, "points": 101},
         check=lambda r: r["plotted"] and len(r["rows"]) == 101)
    step("app_sliders_set k1=0.8", "app_sliders_set", {"values": {"k1": 0.8}},
         check=lambda r: abs(r["values"]["k1"] - 0.8) < 1e-9 and r["plotted"])
    step("app_sim_steady_state", "app_sim_steady_state", check=lambda r: "concentrations" in r)
    ex = step("app_examples_list", "app_examples_list", check=lambda r: len(r["examples"]) > 0)
    step("app_examples_load", "app_examples_load", {"name": ex["examples"][0]}, check=lambda r: r["name"] == ex["examples"][0])
    p2 = step("app_projects_create 'E2E pathway 2' from model", "app_projects_create",
              {"name": "E2E pathway 2", "antimony": MODEL}, check=lambda r: r["name"] == "E2E pathway 2")
    step("app_calibrate_import (5% noise, sd columns)", "app_calibrate_import", {"csv": noisy_csv(), "name": "e2e_data.csv"},
         check=lambda r: r["experiment"]["timePoints"] == 25 and {"A", "B"} <= set(r["experiment"]["observables"]))
    step("app_calibrate_parameters k1,k2", "app_calibrate_parameters",
         {"parameters": [{"id": "k1", "fit": True, "lower": 0.01, "upper": 5}, {"id": "k2", "fit": True, "lower": 0.01, "upper": 5}]},
         check=lambda r: {p["id"] for p in r["parameters"] if p["fit"]} >= {"k1", "k2"})
    step("app_calibrate_run Balanced (estimates near truth, CIs)", "app_calibrate_run", {"preset": "Balanced", "timeoutSec": 900}, check=fit_ok)
    screenshot()
    step("app_validate_run", "app_validate_run", {"timeoutSec": 600}, check=lambda r: len(r["reports"]) > 0)
    step("app_pathway_edit addSpecies D", "app_pathway_edit", {"ops": [{"op": "addSpecies", "id": "D", "initial": 1}]},
         check=lambda r: r["diff"])
    step("app_pathway_apply", "app_pathway_apply", check=lambda r: "D" in r["antimony"])
    code = "import csv\nwith open('e2e_out.csv','w',newline='') as f:\n    w=csv.writer(f); w.writerow(['x','y']); [w.writerow([i,i*i]) for i in range(5)]\nprint('wrote e2e_out.csv')\n"
    step("app_scripts_save", "app_scripts_save", {"name": "e2e.py", "code": code})
    step("app_scripts_run (writes CSV)", "app_scripts_run", {"name": "e2e.py"},
         check=lambda r: r["exitCode"] == 0 and "wrote e2e_out.csv" in r["output"])
    step("app_scripts_list shows e2e_out.csv", "app_scripts_list", check=lambda r: "e2e_out.csv" in json.dumps(r))
    step("app_export sbml", "app_export", {"kind": "sbml"}, check=lambda r: "<sbml" in r["text"])
    for tab in ["Model", "Pathway", "Calibrate", "Validate", "Scripts"]:
        step(f"app_ui_show projectTab={tab}", "app_ui_show", {"projectTab": tab}, check=lambda r, t=tab: r["projectTab"] == t)
    for tab in ["Plotting", "Text View", "3D", "Steady State"]:
        step(f"app_ui_show resultsTab={tab}", "app_ui_show", {"resultsTab": tab}, check=lambda r, t=tab: r["resultsTab"] == t)
    names = lambda r: {p["name"] for p in r["projects"]}
    step("app_projects_list shows both", "app_projects_list", check=lambda r: {"E2E pathway", "E2E pathway 2"} <= names(r))
    p1, p2 = [p if isinstance(p, dict) else {"id": "missing", "name": "(create failed)"} for p in (p1, p2)]
    step("app_projects_delete without confirm refuses", "app_projects_delete", {"id": p1["id"]}, expect_error=True)
    step("app_projects_list: still there", "app_projects_list", check=lambda r: "E2E pathway" in names(r))
    for p in (p1, p2):
        step(f"app_projects_delete confirm {p['name']}", "app_projects_delete", {"id": p["id"], "confirm": True},
             check=lambda r, i=p["id"]: r["deleted"] == i)
    step("app_projects_list: both gone", "app_projects_list", check=lambda r: not {p1["id"], p2["id"]} & {p["id"] for p in r["projects"]})
finally:
    mcp.terminate()

print(f"{sum(results)}/{len(results)} steps passed")
sys.exit(0 if all(results) else 1)
