"""Calibration engine checks with a fake ctx. Run: python3 tests/test_calibration.py"""
import pathlib, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
import numpy as np
import tellurium_nitro as te
from features import calibration as C

ANT = """model m()
  J1: S1 -> S2; k1*S1;
  J2: S2 -> ; k2*S2;
  S1 = 10; S2 = 0;
  k1 = 0.3; // rate constant
  k2 = 0.1;
end"""


class Ctx:
    def __init__(self, src=ANT, cancel_after=None):
        self.source, self.cancelled, self.events, self.cancel_after = src, False, [], cancel_after

    def fresh_model(self):
        return te.loada(self.source)

    model = fresh_model

    def progress(self, d):
        self.events.append(d)


def synth(src, params, cond, t, sel):
    rr = te.loada(src)
    rr.resetAll()
    for k, v in {**cond, **params}.items():
        rr.setValue(k, v)
    rr.timeCourseSelections = ["time"] + [f"[{s}]" for s in sel]
    r = np.asarray(rr.simulate(times=list(t)))
    return {s: r[:, i + 1].tolist() for i, s in enumerate(sel)}


T = np.linspace(0, 20, 21)
TRUE = {"k1": 0.5, "k2": 0.2}


def exp(eid, cond=None, sel=("S1", "S2"), src=ANT, true=TRUE):
    y = synth(src, true, cond or {}, T, sel)
    return {"id": eid, "conditions": cond or {}, "time": T.tolist(),
            "observables": {s: {"expr": s, "values": y[s], "sd": None} for s in sel}}


def params(start, lo=1e-3, hi=10):
    return [{"id": k, "value": v, "lower": lo, "upper": hi, "scale": "log10", "fit": True, "boundSource": "user"}
            for k, v in start.items()]


def fit(problem, ctx=None):
    return C.h_fit(ctx or Ctx(), {"problem": problem})


def close(res, truth, tol=1e-3):
    est = {p["id"]: p["estimate"] for p in res["parameters"]}
    return all(abs(est[k] - v) / v < tol for k, v in truth.items()), est


# 1. local trf from a perturbed start recovers noise-free params, with CIs and substituted antimony
prob = {"experiments": [exp("e1")], "parameters": params({"k1": 0.35, "k2": 0.3}), "objective": "sse", "method": "trf"}
assert C.h_validate(Ctx(), {"problem": prob})["ok"]
r = fit(prob)
ok, est = close(r, TRUE)
assert ok and r["status"] == "converged" and r["nFailures"] == 0, (est, r["status"], r["message"])
assert all(p["ci95"] and p["ci95"][0] < p["estimate"] < p["ci95"][1] for p in r["parameters"]), r["parameters"]
assert r["conditionNumber"] < C.COND_MAX and r["rmse"] < 1e-5 and len(r["trajectories"]["e1"]["time"]) >= C.FINE_POINTS
assert "k1 = 0.5" in r["antimony"] and "// rate constant" in r["antimony"], r["antimony"]
assert abs(te.loada(r["antimony"]).getValue("k2") - 0.2) < 1e-4
print("local trf:", est)

# 2. lbfgsb / nelder / lm on the same problem
for m in ("lbfgsb", "nelder", "lm"):
    ok, est = close(fit({**prob, "method": m}), TRUE, 1e-2)
    assert ok, (m, est)
print("lbfgsb/nelder/lm OK")

# 3. multistart from far starts (seeded LHS), all start results kept
far = {**prob, "parameters": params({"k1": 8.0, "k2": 0.002}), "method": "multistart",
       "options": {"starts": 8, "sampler": "sobol", "seed": 1}}
r = fit(far)
ok, est = close(r, TRUE)
assert ok and len(r["starts"]) == 8 and "not guaranteed" in r["message"], (est, r["message"])
print("multistart:", est, r["message"])

# 4. multi-experiment shared params; S1 only observed in exp1, S2 only in exp2 with a different init
mp = {"experiments": [exp("e1", sel=("S1",)), exp("e2", {"init([S1])": 4.0}, sel=("S2",))],
      "parameters": params({"k1": 1.0, "k2": 1.0}), "objective": "gauss_nll", "method": "hybrid",
      "options": {"seed": 0, "maxiter": 60}}
r = fit(mp)
ok, est = close(r, TRUE, 1e-2)
assert ok and r["aic"] is not None and set(r["residuals"]) == {"e1", "e2"}, (est, r["message"])
print("multi-experiment hybrid:", est)

# 5. non-identifiable: k1 and k2 only appear as their product -> CI must be null
NI = "J1: S1 -> ; k1*k2*S1; S1 = 10; k1 = 1; k2 = 1;"
ni = {"experiments": [exp("e1", sel=("S1",), src=NI, true={"k1": 0.5, "k2": 0.4})],
      "parameters": params({"k1": 1.0, "k2": 1.0}), "objective": "sse", "method": "trf"}
r = fit(ni, Ctx(NI))
pr = np.prod([p["estimate"] for p in r["parameters"]])
assert abs(pr - 0.2) < 1e-3 and all(p["ci95"] is None for p in r["parameters"]), r["parameters"]
assert r["conditionNumber"] is None or r["conditionNumber"] > C.COND_MAX and "ill-conditioned" in r["message"]
print("non-identifiable CI null; cond =", r["conditionNumber"])

# 6. simulation failures are counted and penalized: observable 1/(S1 - 10) is infinite at t = 0
bad = {**prob, "experiments": [{**exp("e1", sel=("S1",)), "observables": {"x": {"expr": "1/(S1-10)", "values": [1.0] * 21, "sd": None}}}]}
r = fit(bad)
assert r["nFailures"] > 0 and "failed and were penalized" in r["message"], r["message"]
print("failures counted:", r["nFailures"])

# 7. cancel returns partial best with cancelled flag
class Cancel(Ctx):
    def progress(self, d):
        self.events.append(d)
        self.cancelled = True
c = Cancel()
c._n = 0
orig = C.Problem.raw_residuals
def slow(self, theta, _o=orig):  # force a progress event on every evaluation so cancel triggers quickly
    self._last_progress = 0
    return _o(self, theta)
C.Problem.raw_residuals = slow
r = fit({**far, "options": {"starts": 50, "seed": 0}}, c)
C.Problem.raw_residuals = orig
assert r["status"] == "cancelled" and r["cancelled"] and len(r["starts"]) < 50 and c.events and r["parameters"], r["status"]
print("cancel OK after", r["nEvals"], "evals")

# 8. validate catches errors; observable whitelist rejects code
v = C.h_validate(Ctx(), {"problem": {**prob, "experiments": [{**exp("e1"), "observables": {"x": {"expr": "__import__('os')", "values": [0] * 21, "sd": None}}}],
                                     "objective": "wlsq"}})
assert not v["ok"] and any("bad expression" in e for e in v["errors"]) and any("wlsq" in e for e in v["errors"]), v
assert len(C.h_suggest(Ctx(), {})["parameters"]) == 2

# 9. antimony substitution: append when absent, ignore comments and := rules
s = C.substitute_antimony("model m()\n  x := k3*2; // k3 = 9\n  k3 = 1;\nend", {"k3": 2.5, "k9": 1.0})
assert "k3 = 2.5;" in s and "// k3 = 9" in s and "x := k3*2" in s and "k9 = 1;" in s and s.rstrip().endswith("end"), s

# 10. calib.script runs standalone and reproduces the estimate
py = C.h_script(Ctx(), {"problem": prob})["python"]
with tempfile.NamedTemporaryFile("w", suffix=".py", delete=False) as f:
    f.write(py)
out = subprocess.run([sys.executable, f.name], capture_output=True, text=True, timeout=120)
assert out.returncode == 0 and "k1 = 0.5" in out.stdout, out.stderr[-2000:] + out.stdout[-2000:]
print("script OK")
# review fixes: condition leak, failed-as-converged, dual_annealing maxiter, sse+sd CI, gauss_nll local, cond overlap
pk = params({"k1": 0.3}); pk2 = [dict(pk[0])] + [{"id": "k2", "value": 0.2, "fit": False}]
ea, eb = exp("a", {"init([S1])": 3.0}, sel=("S1",)), exp("b", sel=("S1",))
r = fit({"experiments": [ea, eb], "parameters": pk2, "objective": "sse", "method": "trf"})
assert r["trajectories"]["b"]["S1"][0] == 10.0 and r["cost"] < 1e-12, (r["trajectories"]["b"]["S1"][0], r["cost"])
bad = exp("a", sel=("S1",)); bad["observables"]["S1"]["expr"] = "log(S1-100)"
r = fit({"experiments": [bad], "parameters": pk2, "objective": "sse", "method": "trf"})
assert r["status"] == "failed" and "identifiable" not in r["message"], r["message"]
r = fit({"experiments": [eb], "parameters": pk2, "objective": "sse", "method": "dual_annealing", "options": {"maxiter": 20}})
assert r["status"] == "maxiter", r["status"]
esd = exp("a", sel=("S1",)); esd["observables"]["S1"]["values"] = (np.array(esd["observables"]["S1"]["values"]) +
                                                                    np.random.default_rng(1).normal(0, 0.05, T.size)).tolist()
esd["observables"]["S1"]["sd"] = [0.05] * T.size
r = fit({"experiments": [esd], "parameters": pk2, "objective": "sse", "method": "trf"})
assert r["parameters"][0]["ci95"] is not None and r["conditionNumber"] is not None, r["message"]
r = fit({"experiments": [eb], "parameters": pk2, "objective": "gauss_nll", "method": "multistart",
         "options": {"starts": 2, "local": "trf"}})
assert "replaced by lbfgsb" in r["message"], r["message"]
errs, _ = C.validate_problem({"experiments": [exp("a", {"k1": 0.0}, sel=("S1",))], "parameters": pk2,
                              "objective": "sse", "method": "trf"}, te.loada(ANT))
assert any("overwrite the condition" in e for e in errs), errs
print("calibration OK")


# ultra: global search always (DE + dual annealing + Sobol multistart + refinement), still honest about optimality
_src = "A -> B; k1*A; B -> C; k2*B; k1 = 0.2; k2 = 0.6; A = 10; B = 0; C = 0"
_t = [0, 1, 2, 4, 6, 10, 15]
_truth = te.loada(_src.replace("k1 = 0.2", "k1 = 0.5").replace("k2 = 0.6", "k2 = 0.15")).simulate(times=_t)
_prob = {"experiments": [{"id": "e", "conditions": {}, "time": _t,
          "observables": {"B": {"expr": "B", "values": list(_truth["[B]"]), "sd": None}}}],
         "parameters": [{"id": "k1", "value": 0.2, "lower": 1e-3, "upper": 10, "scale": "log10", "fit": True, "boundSource": "user"},
                        {"id": "k2", "value": 0.6, "lower": 1e-3, "upper": 10, "scale": "log10", "fit": True, "boundSource": "user"}],
         "objective": "sse", "method": "ultra", "options": {"starts": 8, "sampler": "sobol", "seed": 0, "maxiter": 300, "local": "trf"}}
_r = C.run_fit(_prob, te.loada(_src))
_est = {p["id"]: p["estimate"] for p in _r["parameters"]}
# B alone cannot tell k1 from k2 (the curve is symmetric in them), so either ordering is a correct recovery
assert sorted(round(v, 3) for v in _est.values()) == [0.15, 0.5], _est
assert "ultra:" in _r["message"] and "global optimality not guaranteed" in _r["message"], _r["message"]
print("ultra OK", _est)


# batch path parity: the Rust batch evaluator gives the per-call RoadRunner observables (conditions, expression
# observables, an event, an assignment rule, log10 + linear + fixed parameters, a fixed parameter in an initial
# assignment, data not starting at t = 0, volume 2)
_par = """model m()
  compartment c = 2; species S1 in c, S2 in c;
  J1: S1 -> S2; k1*S1; J2: S2 -> ; k2*S2;
  x := 2*S2 + k1;
  S1 = k0; S2 = 0; k0 = 10; k1 = 0.3; k2 = 0.1; k3 = 1;
  at time > 5: k2 = k2*k3;
end"""
_t = [0.5, 1, 2, 4, 5, 6, 8, 12]
_obs = {o: {"expr": o, "values": [1.0] * len(_t), "sd": None} for o in ("S1", "x", "S1 + 2*S2", "log(S2 + 1)", "J1")}
_pp = {"experiments": [{"id": "a", "conditions": {}, "time": _t, "observables": _obs},
                       {"id": "b", "conditions": {"init([S2])": 1.5}, "time": _t, "observables": _obs},
                       {"id": "c", "conditions": {"[S2]": 0.5}, "time": [0] + _t, "observables":
                        {o: {**v, "values": [1.0] * (len(_t) + 1)} for o, v in _obs.items()}}],
       "parameters": [{"id": "k1", "value": 0.3, "lower": 0.01, "upper": 3, "scale": "log10"},
                      {"id": "k2", "value": 0.1, "lower": 0.0, "upper": 1, "scale": "lin"},
                      {"id": "k3", "value": 2.0, "fit": False}, {"id": "k0", "value": 8.0, "fit": False}],
       "objective": "sse", "method": "trf"}
_rr = te.loada(_par)
assert not C.validate_problem(_pp, _rr)[0]
_p = C.Problem(_pp, _rr)
assert _p.model is not None, _p.batch_note
_th = [_p.lo + u * (_p.hi - _p.lo) for u in np.random.default_rng(3).random((6, 2))]
for _e in _p.exps:
    for _x, _b in zip(_th, _p.simulate_many(_th, _e)):
        _a = _p.simulate(_x, _e)
        assert all(np.allclose(_b[k], _a[k], rtol=1e-8, atol=1e-10) for k in _a), (_e["id"], _x, _a, _b)
_q = C.Problem(_pp, _rr)
_q.model = None  # the per-call path, end to end: residuals and failure count match
for _x, _r in zip(_th, _p.raw_residuals_many(_th)):
    assert all(np.allclose(r1, r2, rtol=1e-8, atol=1e-10) for (_, _, r1), (_, _, r2) in zip(_r, _q.raw_residuals(_x)))
assert _p.n_failures == _q.n_failures == 0 and _p.n_evals == _q.n_evals == len(_th)
# a condition the batch model reads differently (S1 = amount, volume 2) falls back to the per-call path and says so
_fb = {**_pp, "experiments": [{**_pp["experiments"][0], "conditions": {"S2": 4.0}}]}
_p = C.Problem(_fb, _rr)
assert _p.model is None and "differs" in _p.batch_note, _p.batch_note
assert "per-call simulation" in C.run_fit({**_fb, "options": {"maxiter": 3}}, _rr)["message"]
print("batch parity OK")
