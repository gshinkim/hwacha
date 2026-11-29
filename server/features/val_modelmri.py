"""ModelMRI adapter: diagnose why a model and a measured time series disagree.

Port of the *conventional* diagnostics from davidson/modelmri (timeseries/residual.py,
autocorr.py, spectral.py). Its headline method, persistent-homology features of delay
embeddings, did NOT beat these conventional diagnostics in its own held-out benchmark
(calibrated topology AUROC 0.704 vs conventional composite 0.827; paired difference
-0.001, p = 0.99), and it needs ripser/persim/sklearn which are not installed here. So
only the conventional block is ported; the topology block is deliberately left out.

Handler val.modelmri.run {data: {time: [...], series: {id: [...]}, sd?: {id: [...]|number}}, alpha?: 0.05}
simulates ctx.fresh_model() from its initial state at the data times and tests whether
data - model looks like white noise, per observable.
"""
import math
import time as _time

import numpy as np
from scipy.stats import chi2, norm

TOOL = {"id": "modelmri", "name": "ModelMRI residual diagnostics",
        "question": "Do the residuals between model and data look like noise, and if not, what pattern do they show?",
        "inputs": ["model", "data"], "status": "port"}

MIN_POINTS = 12  # below this the whiteness tests have almost no power

LIMITATIONS = [
    "The model is simulated as written (no re-fitting); a fail means 'this parameterisation does not explain the data', not that the structure is wrong.",
    "Whiteness tests assume independent measurement noise; densely sampled data with correlated instrument noise or drift will fail even for a correct model.",
    "Structural vs parameter error cannot be told apart from residuals alone: in ModelMRI's own benchmark every method, topology included, was at chance on that question.",
    "ModelMRI's topological (persistent homology) diagnostics are not included: they did not beat these conventional diagnostics in its held-out benchmark.",
    "Period, amplitude and phase comparisons are heuristics (FFT peak, 5-95% range, cross-correlation lag) and are reported as evidence, not tests.",
    "Data times are taken on the model's own clock starting at its initial state (t = 0).",
]


def _f(x):
    x = float(x)
    return x if math.isfinite(x) else None


def acf(x, max_lag):
    """Biased normalised autocorrelation via FFT, lags 0..max_lag (from modelmri.timeseries.autocorr)."""
    x = np.asarray(x, float) - np.mean(x)
    n = x.size
    if n == 0 or not np.any(x):
        return np.zeros(max_lag + 1)
    size = 1 << int(np.ceil(np.log2(2 * n)))
    f = np.fft.rfft(x, size)
    acov = np.fft.irfft(f * np.conj(f), size)[: max_lag + 1]
    return acov / acov[0] if acov[0] > 0 else np.zeros(max_lag + 1)


def runs_test(r):
    """Wald-Wolfowitz runs test on residual signs. Too few runs = systematic structure."""
    s = r[r != 0] > 0
    n1, n2 = int(s.sum()), int((~s).sum())
    n = n1 + n2
    if n1 == 0 or n2 == 0:
        return {"runs": 1, "expected": None, "z": None, "p": 0.0 if n >= MIN_POINTS else 1.0}
    runs = 1 + int(np.sum(s[1:] != s[:-1]))
    mu = 2 * n1 * n2 / n + 1
    var = (mu - 1) * (mu - 2) / (n - 1)
    z = (runs - mu) / math.sqrt(var) if var > 0 else 0.0
    return {"runs": runs, "expected": mu, "z": z, "p": float(2 * norm.sf(abs(z)))}


def ljung_box(r, h):
    n = r.size
    rho = acf(r, h)
    q = n * (n + 2) * float(np.sum(rho[1:] ** 2 / (n - np.arange(1, h + 1))))
    return {"Q": q, "lags": h, "p": float(chi2.sf(q, h)), "acf1": float(rho[1])}


def _uniform(t, *ys):
    """FFT and cross-correlation need a uniform grid; resample by linear interpolation if needed."""
    dt = np.diff(t)
    if np.all(dt > 0) and np.std(dt) <= 0.01 * np.mean(dt):
        return t, ys
    g = np.linspace(t[0], t[-1], t.size)
    return g, tuple(np.interp(g, t, y) for y in ys)


def _peak(y, dt):
    """Dominant period and its share of non-DC power (rfft of the linearly detrended series)."""
    x = y - np.polyval(np.polyfit(np.arange(y.size), y, 1), np.arange(y.size))
    nfft = 8 * y.size  # zero-padding interpolates the peak location between natural bins
    p = np.abs(np.fft.rfft(x, nfft)) ** 2
    f = np.fft.rfftfreq(nfft, dt)
    if p.size < 3 or p[1:].sum() <= 0:
        return None, 0.0
    k = 1 + int(np.argmax(p[1:]))
    near = np.abs(f - f[k]) <= 1.0 / (y.size * dt)  # power within one natural bin of the peak
    return 1.0 / f[k], float(p[near].sum() / p[1:].sum())


def waveform(t, y, m):
    """Heuristic period / amplitude / phase comparison. Only meaningful when the model oscillates."""
    g, (y, m) = _uniform(t, y, m)
    dt = g[1] - g[0]
    span = g[-1] - g[0]
    out = {}
    amp = lambda v: float(np.percentile(v, 95) - np.percentile(v, 5))
    am, ay = amp(m), amp(y)
    out["amplitudeModel"], out["amplitudeData"] = am, ay
    out["amplitudeRatio"] = ay / am if am > 0 else None
    pm, sm = _peak(m, dt)
    py, sy = _peak(y, dt)
    # Oscillatory: a clear spectral peak with at least 2 full cycles inside the window.
    if pm is None or sm < 0.3 or span / pm < 2:
        out["oscillatory"] = False
        return out
    out.update(oscillatory=True, periodModel=pm, periodData=py, peakShareData=sy,
               periodRatio=(py / pm) if py else None)
    out["periodResolution"] = 0.5 * pm * pm / span  # half a natural FFT bin, in period units
    lag_max = max(1, int(round(pm / 2 / dt)))
    a, b = y - y.mean(), m - m.mean()
    lags = np.arange(-lag_max, lag_max + 1)
    cc = [np.dot(a[max(0, k):a.size + min(0, k)], b[max(0, -k):b.size - max(0, k)]) for k in lags]
    lag = int(lags[int(np.argmax(cc))])
    out["phaseLagTime"] = lag * dt  # >0: data lags the model
    out["phaseLagFraction"] = lag * dt / pm
    return out


def diagnose(t, y, m, alpha, sd=None):
    """All residual diagnostics for one observable. Returns (evidence, failed_tests, pattern_messages)."""
    r = y - m
    n = r.size
    scale = float(np.std(y)) or 1.0
    ev = {"n": n, "nrmse": float(np.sqrt(np.mean(r ** 2)) / scale), "bias": float(np.mean(r)),
          "residualSd": float(np.std(r, ddof=1)),
          "durbinWatson": float(np.sum(np.diff(r) ** 2) / np.sum(r ** 2)) if np.any(r) else 2.0}
    tests = {}
    se = ev["residualSd"] / math.sqrt(n)
    tests["bias"] = float(2 * norm.sf(abs(ev["bias"] / se))) if se > 0 else (1.0 if ev["bias"] == 0 else 0.0)
    ev["runs"] = runs_test(r)
    tests["runs"] = ev["runs"]["p"]
    ev["ljungBox"] = ljung_box(r, max(1, min(10, n // 5)))
    tests["autocorrelation"] = ev["ljungBox"]["p"]
    if sd is not None:
        z = r / sd
        ev["chi2"] = {"value": float(np.sum(z ** 2)), "dof": n}
        tests["noiseLevel"] = float(chi2.sf(ev["chi2"]["value"], n))
    ev["tests"] = tests
    ev["waveform"] = waveform(t, y, m)
    failed = [k for k, p in tests.items() if p < alpha]
    msgs = []
    if "bias" in failed:
        msgs.append(f"constant offset: mean residual {ev['bias']:.3g} ({'data above' if ev['bias'] > 0 else 'data below'} model)")
    if "runs" in failed and ev["runs"]["expected"] is not None:
        msgs.append(f"systematic residual structure: {ev['runs']['runs']} sign runs vs {ev['runs']['expected']:.1f} expected for noise")
    elif "runs" in failed:
        msgs.append("residuals all on one side of the model")
    if "autocorrelation" in failed:
        msgs.append(f"autocorrelated residuals: lag-1 ACF {ev['ljungBox']['acf1']:.2f}, Ljung-Box p = {tests['autocorrelation']:.2g}")
    if "noiseLevel" in failed:
        msgs.append(f"residuals larger than the stated SD (chi2 {ev['chi2']['value']:.3g} on {n} dof)")
    return ev, failed, msgs


def _waveform_hints(w):
    hints = []
    if w.get("oscillatory"):
        pr = w.get("periodRatio")
        if pr and abs(w["periodData"] - w["periodModel"]) > max(0.05 * w["periodModel"], w["periodResolution"]):
            hints.append(f"period mismatch: data {w['periodData']:.3g} vs model {w['periodModel']:.3g}")
        if abs(w.get("phaseLagFraction", 0)) > 0.1:
            hints.append(f"phase shift: data {'lags' if w['phaseLagTime'] > 0 else 'leads'} model by {abs(w['phaseLagTime']):.3g} time units")
    ar = w.get("amplitudeRatio")
    if ar and abs(math.log(ar)) > math.log(1.25):
        hints.append(f"amplitude mismatch: data/model 5-95% range ratio {ar:.2f}")
    return hints


def _selector(rr, sid):
    return f"[{sid}]" if sid in rr.getFloatingSpeciesIds() or sid in rr.getBoundarySpeciesIds() else sid


def run(ctx, payload):
    t0 = _time.time()
    rep = lambda verdict, summary, findings, **kw: {
        "tool": "modelmri", "verdict": verdict, "summary": summary, "findings": findings,
        "limitations": LIMITATIONS, "runtimeSec": _time.time() - t0, **kw}
    data = (payload or {}).get("data") or {}
    alpha_total = float((payload or {}).get("alpha", 0.05))
    try:
        t = np.asarray(data.get("time") or [], float)
        series = {k: np.asarray(v, float) for k, v in (data.get("series") or {}).items()}
    except (TypeError, ValueError) as e:
        return rep("error", f"Data could not be read as numbers: {e}", [])
    if t.size == 0 or not series:
        return rep("error", "No data: expected {data: {time: [...], series: {id: [...]}}}.", [])
    bad = [k for k, v in series.items() if v.size != t.size]
    if bad:
        return rep("error", f"Series length differs from time length for: {', '.join(bad)}.", [])
    if np.any(np.diff(t) <= 0) or t[0] < 0:
        return rep("error", "Time must be non-negative and strictly increasing.", [])

    rr = ctx.fresh_model()
    known = set(rr.getFloatingSpeciesIds()) | set(rr.getBoundarySpeciesIds()) | set(rr.getGlobalParameterIds()) \
        | set(rr.getReactionIds())
    findings = [{"severity": "warning", "message": f"'{k}' is not a species, parameter or reaction of the model; skipped.",
                 "where": k, "evidence": {}} for k in series if k not in known]
    ids = [k for k in series if k in known]
    if not ids:
        return rep("error", "None of the data series match a model variable.", findings)
    times = t if t[0] == 0 else np.concatenate([[0.0], t])
    rr.resetAll()
    rr.timeCourseSelections = ["time"] + [_selector(rr, k) for k in ids]
    try:
        sim = np.asarray(rr.simulate(times=list(times)), float)[-t.size:, 1:]
    except Exception as e:
        return rep("error", f"Simulation failed: {e}", findings)
    if not np.all(np.isfinite(sim)):
        return rep("error", "Simulation produced non-finite values at the data times.", findings)

    sds = data.get("sd") or {}
    alpha = alpha_total / (4 * len(ids))  # Bonferroni over up to 4 tests x observables
    scores, failed_obs, short = {}, [], []
    for j, k in enumerate(ids):
        y, m = series[k], sim[:, j]
        ok = np.isfinite(y)
        tk, yk, mk = t[ok], y[ok], m[ok]
        if yk.size < MIN_POINTS:
            short.append(k)
            findings.append({"severity": "info", "message": f"{k}: only {yk.size} finite points (< {MIN_POINTS}); residual tests skipped.",
                             "where": k, "evidence": {"n": int(yk.size)}})
            continue
        sd = sds.get(k)
        sd = None if sd is None else np.broadcast_to(np.asarray(sd, float), y.shape)[ok]
        if sd is not None and not np.all(sd > 0):
            sd = None
        ev, failed, msgs = diagnose(tk, yk, mk, alpha, sd)
        hints = _waveform_hints(ev["waveform"])
        # Score: smallest test p-value after Bonferroni (1 = indistinguishable from noise, 0 = clearly not).
        scores[k] = min(1.0, min(ev["tests"].values()) * 4 * len(ids))
        ev["score"] = scores[k]
        ev["model"] = [_f(v) for v in mk]
        ev["residual"] = [_f(v) for v in yk - mk]
        if failed:
            failed_obs.append(k)
            findings.append({"severity": "error", "message": f"{k}: " + "; ".join(msgs + hints), "where": k, "evidence": _clean(ev)})
        else:
            findings.append({"severity": "info", "message": f"{k}: residuals consistent with noise (NRMSE {ev['nrmse']:.3g})"
                             + ("; heuristic: " + "; ".join(hints) if hints else ""), "where": k, "evidence": _clean(ev)})
            if hints:
                findings[-1]["severity"] = "warning"

    tested = [k for k in ids if k not in short]
    if failed_obs:
        verdict, summary = "fail", f"Residuals are not noise-like for {', '.join(failed_obs)}."
    elif not tested:
        verdict, summary = "inconclusive", f"Too few data points (need >= {MIN_POINTS} per series) to test residuals."
    else:
        verdict = "pass"
        summary = f"Residuals look like noise for {', '.join(tested)}" + (f"; {', '.join(short)} too short to test." if short else ".")
    return rep(verdict, summary, findings, scores=scores, alpha=alpha_total, time=[_f(v) for v in t])


def _clean(o):
    if isinstance(o, dict):
        return {k: _clean(v) for k, v in o.items()}
    if isinstance(o, (list, tuple)):
        return [_clean(v) for v in o]
    if isinstance(o, (bool, np.bool_)):
        return bool(o)
    if isinstance(o, (int, np.integer)):
        return int(o)
    if isinstance(o, (float, np.floating)):
        return _f(o)
    return o


HANDLERS = {"val.modelmri.run": run}
