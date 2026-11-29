"""ChronoCell adapter: is a composite of staggered measurements a state the model can occupy?

Reuses the ChronoCell package unchanged from $HWACHA_DAVIDSON/chronocell/packages
(chronocell_core + chronocell_optimization, numpy/scipy only). The editor's model is exported
to SBML by the Nitro RoadRunner and read by ChronoCell's own SBML reader; ChronoCell then
solves with its native SciPy backend (its documented, tested path).
"""
import contextlib
import json
import math
import os
import queue
import subprocess
import sys
import threading
import time

IMPORT_TIMEOUT = 10.0

TOOL = {
    "id": "chronocell",
    "name": "ChronoCell",
    "question": "Could these staggered, timestamped measurements describe one state the model can actually reach?",
    "inputs": ["model", "data"],
    "status": "prototype",
}

OUTCOME = {"consistent": "pass", "inconsistent": "fail", "inconclusive": "inconclusive"}

# From chronocell/LIMITATIONS.md (numbers refer to that file).
DOC_LIMITATIONS = [
    "First-order timing propagation u^2 = sigma^2 + (rate*delta)^2: with large timing uncertainty relative to the fastest timescale, a 'consistent' verdict is over-confident (LIMITATIONS 5).",
    "No posterior over parameters; the verdict is conditional on the model's current parameter values (LIMITATIONS 6).",
    "The significance gate is an approximate bootstrap, not a calibrated error rate (LIMITATIONS 7).",
    "Feasibility box is kappa = 1 sigma; data consistent at 2 sigma but not 1 sigma is called inconsistent (LIMITATIONS 8).",
    "Only linear conservation laws give exact certificates; nonlinear first integrals are not tested (LIMITATIONS 9).",
    "Thresholds are pre-registered, not calibrated (LIMITATIONS 10).",
    "All validation is on synthetic ground truth (6 models, 48 cases); never shown on experimental data (LIMITATIONS 11-13).",
    "SBML subset, deterministic ODEs, one well-mixed compartment: events, delays, algebraic rules and stochastic models are rejected at ingest (LIMITATIONS 1-4).",
    "Solves use ChronoCell's native SciPy integrator on code generated from the model's SBML, not the Nitro engine; Nitro only exports the SBML.",
    "Analysis is not interruptible once started; Cancel takes effect only before it begins.",
]


def _clean(o):
    """NaN/inf are not valid JSON for the browser."""
    if isinstance(o, float):
        return o if math.isfinite(o) else None
    if isinstance(o, dict):
        return {str(k): _clean(v) for k, v in o.items()}
    if isinstance(o, (list, tuple)):
        return [_clean(v) for v in o]
    if hasattr(o, "item"):  # numpy scalar
        return _clean(o.item())
    return o


def _report(verdict, summary, findings, t0, limitations=DOC_LIMITATIONS, **extra):
    return {"tool": "chronocell", "verdict": verdict, "summary": summary, "findings": findings,
            "limitations": list(limitations), "runtimeSec": round(time.perf_counter() - t0, 4), **extra}


def _error(msg, t0):
    return _report("error", msg, [{"severity": "error", "message": msg, "where": None, "evidence": {}}], t0)


def _cancelled(t0):
    return {**_report("inconclusive", "Cancelled before analysis started.", [], t0), "cancelled": True}


def _import_reply(stdout, ctx, deadline):
    reply = queue.Queue(maxsize=1)
    # Windows select() only accepts sockets, not a subprocess pipe.
    threading.Thread(target=lambda: reply.put(stdout.readline()), daemon=True).start()
    while not ctx.cancelled:
        remaining = deadline - time.perf_counter()
        if remaining <= 0:
            break
        try:
            return reply.get(timeout=min(remaining, 0.1))
        except queue.Empty:
            pass
    return None


def run(ctx, payload):
    from user_paths import davidson_dir

    t0 = time.perf_counter()
    if ctx.cancelled:
        return _cancelled(t0)
    cc = davidson_dir() / "chronocell" / "packages"
    # Capture the model before waiting on the worker. Other requests can change the session model.
    data = payload.get("data")
    model_error = None
    if data:
        try:
            sbml = ctx.model().getSBML()
        except Exception as e:
            model_error = f"ChronoCell could not read the model: {type(e).__name__}: {e}"

    # Import in a child: a permission prompt can block inside the OS, where thread cancellation can't reach it.
    deadline = time.perf_counter() + IMPORT_TIMEOUT
    try:
        proc = subprocess.Popen([sys.executable, "-IB", "-X", "utf8", __file__, cc], stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE,
                                creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    except OSError as e:
        return _error(f"Could not start ChronoCell for {cc}: {e}", t0)
    with proc.stdin, proc.stdout:
        try:
            reply = _import_reply(proc.stdout, ctx, deadline)
            if ctx.cancelled:
                return _cancelled(t0)
            if reply is None:
                hint = " macOS may be asking for permission to read it." if sys.platform == "darwin" else ""
                return _error(f"ChronoCell timed out reading {cc}.{hint}", t0)
            if reply.rstrip(b"\r\n") != b"+":
                why = reply.decode("utf-8", errors="replace").strip() or "worker closed its output during import"
                return _error(f"ChronoCell package could not be imported from {cc}: {why}", t0)
            if not data:
                return _error("No measurements given: data must be [{species, time, value, sd}].", t0)
            if model_error is not None:
                return _error(model_error, t0)
            proc.stdin.write((json.dumps([sbml, payload, t0]) + "\n").encode("utf-8"))
            proc.stdin.flush()
            # The second marker comes after input validation, immediately before analysis.
            first = proc.stdout.read(1)
            if first == b"+":
                if ctx.cancelled:
                    return _cancelled(t0)
                proc.stdin.write(b"+")
                proc.stdin.flush()
                first = b""
            result = first + proc.stdout.read()
            proc.wait()
            if proc.returncode:
                return _error(f"ChronoCell worker exited with code {proc.returncode}.", t0)
            return json.loads(result)
        finally:
            if proc.poll() is None:
                proc.kill()
                try:
                    proc.wait(timeout=0.5)
                except subprocess.TimeoutExpired:
                    # Even an OS-stalled process must not delay returning the error.
                    pass


def _worker(cc):
    output = sys.stdout
    with contextlib.redirect_stdout(sys.stderr):
        original_path = sys.path
        sys.path = original_path + [os.path.join(cc, pkg, "src") for pkg in ("core", "optimization", "simulation")]
        try:
            from chronocell_core import Measurement, MeasurementSet
            from chronocell_core.sbml import read_sbml_text
            from chronocell_optimization.analysis import AnalysisConfig, analyze
        except Exception as e:
            print(f"{type(e).__name__}: {e}", file=output, flush=True)
            return
        finally:
            sys.path = original_path
        print("+", file=output, flush=True)
        sbml, payload, t0 = json.loads(sys.stdin.readline())

        def analyze_if_ready(spec, measurements, cfg):
            print("+", end="", file=output, flush=True)
            if sys.stdin.read(1) == "+":
                return analyze(spec, measurements, cfg)
            raise EOFError("ChronoCell worker lost its request")

        report = _analyze(sbml, payload, t0, Measurement, MeasurementSet, read_sbml_text, AnalysisConfig, analyze_if_ready)
    json.dump(report, output, allow_nan=False)


def _analyze(sbml, payload, t0, Measurement, MeasurementSet, read_sbml_text, AnalysisConfig, analyze):
    rows = payload.get("data") or []
    opts = payload.get("options") or {}

    try:
        spec = read_sbml_text(sbml)
    except Exception as e:
        return _error(f"ChronoCell could not read the model: {type(e).__name__}: {e}", t0)

    known = set(spec.species_ids())
    try:
        ms = []
        for r in rows:
            sp = str(r["species"])
            if sp not in known:
                raise ValueError(f"species {sp!r} is not a species of the model")
            if r.get("sd") is None:
                raise ValueError(f"{sp} at t={r['time']}: sd is required (ChronoCell separates value and timing uncertainty)")
            ms.append(Measurement(sp, float(r["time"]), float(r["value"]), float(r["sd"]),
                                  float(r.get("timeSd") or r.get("time_sd") or 0.0)))
        mset = MeasurementSet(ms)
    except Exception as e:
        return _error(f"Bad measurement: {e}", t0)

    try:
        cfg = AnalysisConfig(reference_time=opts.get("referenceTime"), starts=int(opts.get("starts", 4)),
                             seed=int(opts.get("seed", 0)))
    except (AttributeError, TypeError, ValueError, OverflowError) as e:
        return _error(f"Bad ChronoCell options: {e}", t0)
    try:
        rep = _clean(analyze(spec, mset, cfg).as_dict())
    except Exception as e:
        return _error(f"ChronoCell analysis failed: {type(e).__name__}: {e}", t0)

    v = rep["verdict"]
    verdict = OUTCOME.get(v["outcome"], "inconclusive")
    snap = rep["snapshot"]
    findings = [{"severity": {"pass": "info", "fail": "error"}.get(verdict, "warning"), "message": reason,
                 "where": None, "evidence": {"decidedBy": v.get("decided_by"), "confidence": v.get("confidence")}}
                for reason in v.get("reasons", [])]

    for law in rep["conservation"].get("laws", []):
        if law.get("feasible") is False:
            sp = law["law"]["species"]
            findings.append({"severity": "error", "where": "conservation " + " + ".join(sp),
                             "message": f"Conserved total of {', '.join(sp)} differs between the earliest and the composite snapshot: {law['explanation']}.",
                             "evidence": law})

    # contributing measurements: localisation ranks observables by share of the misfit
    for e in rep["localization"]["ranking"]:
        if verdict == "fail" and (e.get("share") or 0) >= 0.2:
            obs = e["observable"]
            pts = [m for m in rows if str(m["species"]) == obs]
            shift = e.get("required_time_shift")
            findings.append({"severity": "warning", "where": f"species {obs}",
                             "message": f"{obs} carries {e['share']:.0%} of the misfit"
                                        + (f"; its worst point would fit if its timestamp moved by {shift:.3g}" if shift is not None else ""),
                             "evidence": {**e, "measurements": pts}})

    findings.append({"severity": "info", "where": None,
                     "message": f"Composite snapshot at t*={snap['reference_time']:g} (rule '{snap['rule']}'); TRI {rep['tri']['value'] if rep['tri']['value'] is not None else 'n/a'} vs threshold {rep['tri']['threshold']}.",
                     "evidence": {"snapshot": snap, "assumptions": rep.get("assumptions", [])}})

    summary = {"pass": "Consistent: the composite is reachable by the model under the stated assumptions (not refuted, not proven).",
               "fail": f"Inconsistent under the stated assumptions ({v.get('confidence')}, decided by {v.get('decided_by')}).",
               "inconclusive": f"Inconclusive: {v.get('reasons', ['no decision'])[0]}"}[verdict]
    lims = rep.get("limitations", []) + rep["conservation"].get("limitations", []) + DOC_LIMITATIONS
    return _report(verdict, summary, findings, t0, limitations=list(dict.fromkeys(lims)), chronocell=rep)


HANDLERS = {"val.chronocell.run": run}


if __name__ == "__main__":
    _worker(sys.argv[1])
