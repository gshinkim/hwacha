"""ChronoCell adapter: is a composite of staggered measurements a state the model can occupy?

Reuses the ChronoCell package unchanged from $HWACHA_DAVIDSON/chronocell/packages (default ~/Desktop/davidson)
(chronocell_core + chronocell_optimization, numpy/scipy only). The editor's model is exported
to SBML by the Nitro RoadRunner and read by ChronoCell's own SBML reader; ChronoCell then
solves with its native SciPy backend (its documented, tested path).
"""
import os

import math
import sys
import time

_CC = os.path.join(os.path.expanduser(os.environ.get("HWACHA_DAVIDSON", "~/Desktop/davidson")), "chronocell", "packages")
for _p in ("core", "optimization", "simulation"):
    if f"{_CC}/{_p}/src" not in sys.path:
        sys.path.insert(0, f"{_CC}/{_p}/src")

try:
    from chronocell_core import Measurement, MeasurementSet
    from chronocell_core.sbml import read_sbml_text
    from chronocell_optimization.analysis import AnalysisConfig, analyze
    _IMPORT_ERROR = None
except Exception as e:  # report, never fake a verdict
    _IMPORT_ERROR = f"{type(e).__name__}: {e}"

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


def run(ctx, payload):
    t0 = time.perf_counter()
    if _IMPORT_ERROR:
        return _error(f"ChronoCell package could not be imported from {_CC}: {_IMPORT_ERROR}", t0)
    rows = payload.get("data") or []
    if not rows:
        return _error("No measurements given: data must be [{species, time, value, sd}].", t0)
    opts = payload.get("options") or {}

    try:
        sbml = ctx.model().getSBML()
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

    if ctx.cancelled:
        return {**_report("inconclusive", "Cancelled before analysis started.", [], t0), "cancelled": True}

    cfg = AnalysisConfig(reference_time=opts.get("referenceTime"), starts=int(opts.get("starts", 4)),
                         seed=int(opts.get("seed", 0)))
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
