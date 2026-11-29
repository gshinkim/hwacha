"""Calibration wall-time benchmark: run_fit on a 2-species model and the 250 / 500-species bench models.
Usage (from SB_Workspace): "$HOME/Library/Application Support/Hwacha/python/bin/python3" tests/bench_calibration.py
    [--models 2,250,500] [--methods trf,de,multistart,ultra] [--reps 1] [--json out.json]
Synthetic data: the model simulated with perturbed parameters (noise-free); fits start from the model's values.
One JSON line per run, then a table (median wall time of --reps runs, nEvals, cost, status)."""
import argparse, json, pathlib, sys, time
ROOT = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent / "server"))
import numpy as np
import tellurium_nitro as te
from features import calibration as C

SMALL = "model m()\n  J1: S1 -> S2; k1*S1;\n  J2: S2 -> ; k2*S2;\n  S1 = 10; S2 = 0;\n  k1 = 0.3; k2 = 0.1;\nend"


def case(n):
    """(antimony, problem without method) for the 2-species model or net_<n>_1."""
    if n == 2:
        src, truth, obs, t = SMALL, {"k1": 0.5, "k2": 0.2}, ["S1", "S2"], np.linspace(0, 20, 21)
    else:
        src = (ROOT / "bench_models" / f"net_{n}_1.ant").read_text()
        rr = te.loada(src)
        truth = {k: rr.getValue(k) * f for k, f in {"v0": 1.5, "Ki": 0.7, "Vm1": 1.3, "kd1": 0.8}.items()}
        obs, t = ["S1", f"S{n // 2}", f"S{n}"], np.linspace(0, 50, 26)
    rr = te.loada(src)
    start = {k: rr.getValue(k) for k in truth}
    for k, v in truth.items():
        rr.setValue(k, v)
    rr.timeCourseSelections = ["time"] + [f"[{s}]" for s in obs]
    y = np.asarray(rr.simulate(times=list(t)))
    exp = {"id": "e", "conditions": {}, "time": t.tolist(),
           "observables": {s: {"expr": s, "values": y[:, i + 1].tolist(), "sd": None} for i, s in enumerate(obs)}}
    params = [{"id": k, "value": v, "lower": v / 10, "upper": v * 10, "scale": "log10", "fit": True} for k, v in start.items()]
    return src, {"experiments": [exp], "parameters": params, "objective": "sse",
                 "options": {"seed": 0, "starts": 20}}, truth


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--models", default="2,250,500")
    ap.add_argument("--methods", default="trf,de,multistart,ultra")
    ap.add_argument("--reps", type=int, default=1)
    ap.add_argument("--json")
    a = ap.parse_args()
    rows = []
    for n in map(int, a.models.split(",")):
        src, prob, truth = case(n)
        for m in a.methods.split(","):
            p = {**prob, "method": m}
            if m == "ultra":
                p["options"] = {**prob["options"], "starts": 32}
            walls = []
            for _ in range(a.reps):
                rr = te.loada(src)
                t0 = time.perf_counter()
                r = C.run_fit(p, rr)
                walls.append(time.perf_counter() - t0)
            wall = float(np.median(walls))
            est = {q["id"]: q["estimate"] for q in r["parameters"]}
            err = max(abs(est[k] - v) / v for k, v in truth.items())
            row = {"model": n, "method": m, "wall": round(wall, 3), "nEvals": r["nEvals"], "cost": r["cost"],
                   "maxRelErr": err, "status": r["status"], "batch": "per-call" not in r["message"]}
            rows.append(row)
            print(json.dumps(row), flush=True)
    print(f"\n{'model':>6} {'method':>11} {'wall s':>8} {'nEvals':>7} {'cost':>10} {'maxRelErr':>9} status")
    for r in rows:
        print(f"{r['model']:>6} {r['method']:>11} {r['wall']:>8.3f} {r['nEvals']:>7} {r['cost']:>10.3g} {r['maxRelErr']:>9.2g} {r['status']}")
    if a.json:
        pathlib.Path(a.json).write_text(json.dumps(rows, indent=1))


if __name__ == "__main__":
    main()
