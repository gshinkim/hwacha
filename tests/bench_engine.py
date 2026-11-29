"""Benchmark RoadRunner Nitro vs original libroadrunner, honestly.
Usage (from SB_Workspace): /opt/homebrew/bin/python3 -I tests/bench_engine.py [--n 7] [--jobs 6] [--json out.json] [--only name]
C API: both dylibs in build/IridiumNitro.app/Contents/MacOS through ctypes (loader pattern from tests/ab_engine.py).
Python: tellurium_nitro with turbo (Rust) vs TELLURIUM_ENGINE=roadrunner (libroadrunner 2.x), same calls.
Every (engine, model) runs in its own subprocess, so two engines never share a process.
Timings are medians of N runs (perf_counter). Results are compared for numerical agreement against libroadrunner."""
import ctypes as C, json, math, os, statistics as st, subprocess, sys, pathlib, time, platform
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from ab_engine import ROOT, M, LIBS, close  # noqa: E402  (reuse paths + tolerance rule)

T0, T1, PTS, REPS = 0.0, 100.0, 1000, 100
TIMEOUT = 600  # s per (engine, model) subprocess
EX = ROOT / "hwacha/src/assets/examples"
BENCH = ROOT / "hwacha/src/features/__benches__"
MODELS = (sorted((ROOT / "reference/src/IridiumSimulator").glob("*.ant")) + [ROOT / "hwacha/src/assets/default.ant"]
          + sorted(EX.glob("*.ant")) + sorted(EX.glob("*.txt")) + sorted(BENCH.glob("*.ant")))
ENGINES = ["c:libroadrunner", "c:nitro", "py:roadrunner", "py:nitro", "py:strict"]


FIRST = {}  # cold (first-call) timings, keyed by quantity


def emit(out):  # one JSON line per finished phase, so a hang or timeout still leaves the partial result
    print(json.dumps(out), flush=True)


def med(f, n, key=None):
    ts = []
    for i in range(n):
        t = time.perf_counter(); r = f(i); ts.append(time.perf_counter() - t)
    if key: FIRST[key] = ts[0]
    return st.median(ts), r


def reps_for(tc):  # median of 3 batches of 100, or 1 batch if one batch would take >20 s
    return 1 if tc * REPS > 20 else 3


def c_child(lib, ant_path, n):
    ant = C.CDLL(str(M / "libantimony.dylib")); rr = C.CDLL(str(lib))
    ant.loadAntimonyString.restype = C.c_long; ant.getMainModuleName.restype = C.c_char_p
    ant.getSBMLString.restype = C.c_char_p; ant.getSBMLString.argtypes = [C.c_char_p]
    if ant.loadAntimonyString(ant_path.read_text().encode()) < 0: return {"error": "antimony failed"}
    sbml = ant.getSBMLString(ant.getMainModuleName())
    vp = C.c_void_p
    rr.createRRInstance.restype = vp; rr.getLastError.restype = C.c_char_p; rr.getVersionStr.restype = C.c_char_p
    for f in ["loadSBML", "steadyState", "reset", "getValue", "getMatrixElement", "freeRRInstance", "freeMatrix", "freeRRCData"]:
        getattr(rr, f).restype = C.c_bool
    rr.loadSBML.argtypes = [vp, C.c_char_p]; rr.reset.argtypes = [vp]; rr.steadyState.argtypes = [vp, C.POINTER(C.c_double)]
    rr.freeRRInstance.argtypes = [vp]; rr.freeMatrix.argtypes = [vp]; rr.freeRRCData.argtypes = [vp]
    rr.simulateEx.restype = vp; rr.simulateEx.argtypes = [vp, C.c_double, C.c_double, C.c_int]
    rr.getRRDataNumRows.argtypes = rr.getRRDataNumCols.argtypes = [vp]
    rr.getRRCDataElement.argtypes = [vp, C.c_int, C.c_int, C.POINTER(C.c_double)]
    rr.getMatrixElement.argtypes = [vp, C.c_int, C.c_int, C.POINTER(C.c_double)]
    rr.getMatrixNumRows.argtypes = rr.getMatrixNumCols.argtypes = [vp]
    rr.getFloatingSpeciesIds.restype = vp; rr.getFloatingSpeciesIds.argtypes = [vp]
    rr.getNumberOfStringElements.argtypes = [vp]; rr.getStringElement.restype = C.c_char_p
    rr.getStringElement.argtypes = [vp, C.c_int]; rr.getValue.argtypes = [vp, C.c_char_p, C.POINTER(C.c_double)]
    err = lambda: (rr.getLastError() or b"").decode()[:200]
    out = {"version": rr.getVersionStr().decode()}

    def load():
        h = vp(rr.createRRInstance()); ok = rr.loadSBML(h, sbml)
        return h, ok
    hs = []
    def load1(i):
        h, ok = load(); hs.append(h); return ok
    out["load"], ok = med(load1, n, "load"); emit(out)
    for h in hs[:-1]: rr.freeRRInstance(h)
    if not ok: return {**out, "error": "load: " + err()}
    h = hs[-1]
    rr.getGlobalParameterIds.restype = vp; rr.getGlobalParameterIds.argtypes = [vp]
    rr.setValue.restype = C.c_bool; rr.setValue.argtypes = [vp, C.c_char_p, C.c_double]
    g = vp(rr.getGlobalParameterIds(h)); pid = rr.getStringElement(g, 0) if g and rr.getNumberOfStringElements(g) else None
    p0 = C.c_double()
    if pid: rr.getValue(h, pid, C.byref(p0))
    out["bump"] = pid.decode() if pid else None
    def bump(i):  # slider/fitting pattern: a parameter changes between runs, so nothing can be served from a cache
        if pid: rr.setValue(h, pid, p0.value * (1 + 1e-3 * (i % 7)))

    def sim(i=0):
        rr.reset(h); bump(i); return rr.simulateEx(h, T0, T1, PTS)
    def rows_of(d):
        d = vp(d); nr, nc = rr.getRRDataNumRows(d), rr.getRRDataNumCols(d); v = C.c_double()
        def row(r):
            o = []
            for c in range(nc): rr.getRRCDataElement(d, r, c, C.byref(v)); o.append(v.value)
            return o
        res = {"shape": [nr, nc], "last": row(nr - 1), "t10": row(min(nr - 1, PTS // 10))}
        rr.freeRRCData(d); return res
    d = sim()
    if not d: out["tc_error"] = err()
    else:
        out["traj"] = rows_of(d)
        def sim_free(i):
            x = sim(i); rr.freeRRCData(vp(x)); return x
        out["tc"], _ = med(sim_free, n, "tc")
        def batch(_):
            for i in range(REPS): sim_free(i)
        emit(out); out["rep100"], _ = med(batch, reps_for(out["tc"])); emit(out)
        bump(0)

    cl = C.c_double()
    def ss(i=0):
        rr.reset(h); bump(i); return rr.steadyState(h, C.byref(cl))
    if not ss(): out["ss_error"] = err(); return out
    a = vp(rr.getFloatingSpeciesIds(h)); ids = [rr.getStringElement(a, i) for i in range(rr.getNumberOfStringElements(a))]
    v = C.c_double(); vals = []
    for i in ids: rr.getValue(h, i, C.byref(v)); vals.append(v.value)
    out["ss_vals"] = dict(zip([i.decode() for i in ids], vals))
    out["ss"], _ = med(ss, n, "ss"); emit(out)
    ss(0)

    def mat(fname):
        f = getattr(rr, fname); f.restype = vp; f.argtypes = [vp]
        def call(i):
            m = f(h)
            if m: rr.freeMatrix(vp(m))
            return bool(m)
        m = f(h)
        if not m: return None, err()
        m = vp(m); nr, nc = rr.getMatrixNumRows(m), rr.getMatrixNumCols(m); x = C.c_double(); data = []
        for r in range(nr):
            for c in range(nc): rr.getMatrixElement(m, r, c, C.byref(x)); data.append(x.value)
        rr.freeMatrix(m)
        t, _ = med(call, n)
        return t, {"shape": [nr, nc], "data": data}
    for k, fname in [("jac", "getFullJacobian"), ("ee", "getScaledElasticityMatrix"),
                     ("fcc", "getScaledFluxControlCoefficientMatrix"), ("ccc", "getScaledConcentrationControlCoefficientMatrix")]:
        t, r = mat(fname)
        if t is None: out[k + "_error"] = r
        else: out[k], out[k + "_m"] = t, r
        emit(out)
    if "fcc" in out and "ccc" in out:
        def mca(i):  # MCA from scratch after a parameter change: reset, bump, steadyState, FCC, CCC
            ss(i)
            for fn in ("getScaledFluxControlCoefficientMatrix", "getScaledConcentrationControlCoefficientMatrix"):
                m = getattr(rr, fn)(h)
                if m: rr.freeMatrix(vp(m))
        out["mca"], _ = med(mca, n, "mca")
    out["first"] = FIRST
    return out


def py_child(ant_path, n):
    import tellurium_nitro as te, roadrunner
    out = {"version": f"tellurium_nitro {te.__version__} / libroadrunner {roadrunner.__version__} / turbo={te.turbo()}"}
    sbml = te.antimonyToSBML(ant_path.read_text())
    out["load"], r = med(lambda i: te.loadSBMLModel(sbml), n, "load"); emit(out)
    ps = r.getGlobalParameterIds(); pid = ps[0] if ps else None; p0 = r[pid] if pid else None
    out["bump"] = pid
    def bump(i):
        if pid: r[pid] = p0 * (1 + 1e-3 * (i % 7))
    def sim(i=0):
        r.reset(); bump(i); return r.simulate(T0, T1, PTS)
    try:
        res = sim(); out["traj"] = {"shape": list(res.shape), "last": list(map(float, res[-1])), "t10": list(map(float, res[min(len(res) - 1, PTS // 10)]))}
        out["tc"], _ = med(sim, n, "tc")
        def batch(_):
            for i in range(REPS): sim(i)
        emit(out); out["rep100"], _ = med(batch, reps_for(out["tc"])); emit(out)
        bump(0)
    except Exception as e: out["tc_error"] = str(e)[:200]
    def ss(i=0):
        r.reset(); bump(i); return r.steadyState()
    try: ss()
    except Exception as e: out["ss_error"] = str(e)[:200]; return out
    out["ss_vals"] = dict(zip(r.getFloatingSpeciesIds(), map(float, r.getFloatingSpeciesConcentrations())))
    try: out["ss"], _ = med(ss, n, "ss"); emit(out); ss(0)
    except Exception as e: out["ss_error"] = "after a 0.1-0.6% parameter bump: " + str(e)[:200]; return out
    for k, fname in [("jac", "getFullJacobian"), ("ee", "getScaledElasticityMatrix"),
                     ("fcc", "getScaledFluxControlCoefficientMatrix"), ("ccc", "getScaledConcentrationControlCoefficientMatrix")]:
        f = getattr(r, fname)
        try:
            m = f(); out[k + "_m"] = {"shape": list(m.shape), "data": [float(x) for x in m.ravel()]}
            out[k], _ = med(lambda i: f(), n); emit(out)
        except Exception as e: out[k + "_error"] = str(e)[:200]
    if "fcc" in out and "ccc" in out:
        def mca(i):
            ss(i); r.getScaledFluxControlCoefficientMatrix(); r.getScaledConcentrationControlCoefficientMatrix()
        try: out["mca"], _ = med(mca, n, "mca")
        except Exception as e: out["mca_error"] = str(e)[:200]
    out["first"] = FIRST
    return out


def spawn(engine, model, n):
    env = dict(os.environ)
    kind, name = engine.split(":")
    if kind == "c": args = ["c", str(LIBS[name])]
    else: args = ["py"]; env["TELLURIUM_ENGINE"] = {"roadrunner": "roadrunner", "strict": "strict"}.get(name, "")
    t = time.perf_counter()
    def last(so):  # newest complete JSON line (a killed child can leave a torn one)
        for line in reversed((so or "").strip().splitlines()):
            try: return json.loads(line)
            except ValueError: pass
        return {}
    try:
        p = subprocess.run([sys.executable, "-I", __file__, "--child", *args, str(model), str(n)],
                           capture_output=True, text=True, timeout=TIMEOUT, env=env)
        res = last(p.stdout)
        if p.returncode: res["error"] = f"crash rc={p.returncode}: " + p.stderr.strip()[-300:]
    except subprocess.TimeoutExpired as e:  # partial phases survive; the hang is reported as an error
        so = e.stdout.decode() if isinstance(e.stdout, bytes) else e.stdout
        res = last(so); res["error"] = f"timeout: killed after {TIMEOUT} s (phases after the last listed one did not finish)"
    res["wall"] = time.perf_counter() - t
    return res


def maxrel(a, b):  # max |a-b| / (|b| + 1e-6) over paired numbers
    xs = [math.inf if math.isnan(x) != math.isnan(y) else abs(x - y) / (abs(y) + 1e-6)
          for x, y in zip(a, b) if not (math.isnan(x) and math.isnan(y))]
    return max(xs, default=0.0)


def agree(ref, other, model):
    """Per-quantity agreement of other vs ref (libroadrunner): None if either side lacks it."""
    out = {}
    if "traj" in ref and "traj" in other:
        key = "t10" if "lorenz" in model.name.lower() else "last"  # chaotic: compare at t~10 only
        a, b = other["traj"], ref["traj"]
        out["tc"] = None if a["shape"] != b["shape"] else (close(a[key], b[key]), maxrel(a[key], b[key]))
    if "ss_vals" in ref and "ss_vals" in other:
        ks = [k for k in ref["ss_vals"] if k in other["ss_vals"]]
        a, b = [other["ss_vals"][k] for k in ks], [ref["ss_vals"][k] for k in ks]
        out["ss"] = (close(a, b, 1e-3, 1e-6), maxrel(a, b))
    for k in ("jac", "fcc", "ccc"):
        if k + "_m" in ref and k + "_m" in other:
            a, b = other[k + "_m"], ref[k + "_m"]
            out[k] = None if a["shape"] != b["shape"] else (close(a["data"], b["data"], 1e-3, 1e-6), maxrel(a["data"], b["data"]))
    return out


def hardware():
    q = lambda *a: subprocess.run(["sysctl", "-n", *a], capture_output=True, text=True).stdout.split("\n")
    brand, mem, ncpu, p0, p1 = q("machdep.cpu.brand_string", "hw.memsize", "hw.ncpu", "hw.perflevel0.physicalcpu", "hw.perflevel1.physicalcpu")[:5]
    osv = subprocess.run(["sw_vers", "-productVersion"], capture_output=True, text=True).stdout.strip()
    return f"{brand}, {ncpu} cores ({p0} super + {p1} performance), {int(mem) / 2**30:.0f} GB RAM, macOS {osv}, Python {platform.python_version()}"


def fmt(t): return "-" if t is None else (f"{t * 1e6:.1f} µs" if t < 1e-3 else f"{t * 1e3:.2f} ms" if t < 1 else f"{t:.2f} s")


def self_check():
    assert maxrel([1.0, 2.0], [1.0, 2.0]) == 0.0 and maxrel([1.1], [1.0]) > 0.09 and maxrel([math.nan], [1.0]) == math.inf
    assert reps_for(0.001) == 3 and reps_for(1.0) == 1
    m = pathlib.Path("x.ant")
    r = {"traj": {"shape": [2, 2], "last": [1.0, 2.0], "t10": [0, 0]}, "ss_vals": {"S": 1.0}}
    assert agree(r, r, m)["tc"][0] and agree(r, r, m)["ss"][0]
    assert not agree(r, {**r, "ss_vals": {"S": 2.0}}, m)["ss"][0]


def markdown(d):
    """Tables for docs/BENCHMARKS.md, straight from a --json result."""
    sp = lambda a, b: f"{a / b:.1f}x" if a and b else "-"
    cell = lambda r, q: f"{fmt(r['rr'].get(q))} / {fmt(r['nitro'].get(q))} ({sp(r['rr'].get(q), r['nitro'].get(q))})"
    ag = lambda x: "-" if x is None else ("ok" if x[0] else f"DIFF {x[1]:.1e}")
    out = []
    title = {"C": "C API (ctypes): libroadrunner 2.9.2 vs Nitro", "Py": "Python: tellurium_nitro turbo (default) vs TELLURIUM_ENGINE=roadrunner",
             "Strict": "Python: TELLURIUM_ENGINE=strict (Rust only, no libroadrunner fallback) vs TELLURIUM_ENGINE=roadrunner"}
    for side in ("C", "Py", "Strict"):
        out += [f"\n### {title[side]}\n", "Cells: libroadrunner / Nitro (speedup = libroadrunner time / Nitro time).\n",
                "| model | load | simulate 0-100, 1000 pts | 100x reset+simulate | steadyState | MCA from scratch | agree tc / ss / FCC / CCC |"
                + (" vs rr 2.11 tc / ss / FCC / CCC |" if side == "C" else ""),
                "|---|---|---|---|---|---|---|" + ("---|" if side == "C" else "")]
        for r in d["rows"]:
            if r["api"] != side: continue
            g, g2 = r["agree"], r["agree_rr211"]
            out.append(f"| {r['model'][:40]} | " + " | ".join(cell(r, q) for q in ("load", "tc", "rep100", "ss", "mca"))
                       + " | " + " / ".join(ag(g.get(q)) for q in ("tc", "ss", "fcc", "ccc"))
                       + (" | " + " / ".join(ag(g2.get(q)) for q in ("tc", "ss", "fcc", "ccc")) if side == "C" else "") + " |")
        errs = [(r["model"], who, k, v) for r in d["rows"] if r["api"] == side for who in ("rr", "nitro")
                for k, v in r[who].items() if k.endswith("error")]
        if errs:
            out += ["", "Errors:", ""] + [f"- {m} / {'libroadrunner' if w == 'rr' else 'nitro'} / {k}: `{str(v)[:160].replace(chr(10), ' ')}`" for m, w, k, v in errs]
    return "\n".join(out)


if __name__ == "__main__" and "--md" in sys.argv:
    print(markdown(json.loads(pathlib.Path(sys.argv[sys.argv.index("--md") + 1]).read_text()))); sys.exit()

if __name__ == "__main__" and "--child" in sys.argv:
    a = sys.argv[sys.argv.index("--child") + 1:]
    try: res = c_child(pathlib.Path(a[1]), pathlib.Path(a[2]), int(a[3])) if a[0] == "c" else py_child(pathlib.Path(a[1]), int(a[2]))
    except Exception as e: res = {"error": f"{type(e).__name__}: {str(e)[:200]}"}
    print(json.dumps(res)); sys.exit()

if __name__ == "__main__":
    self_check()
    arg = lambda k, d: sys.argv[sys.argv.index(k) + 1] if k in sys.argv else d
    n, jobs, only = int(arg("--n", 7)), int(arg("--jobs", 6)), arg("--only", None)
    if "--models" in sys.argv:  # benchmark only the .ant files in this folder
        MODELS[:] = sorted(pathlib.Path(sys.argv[sys.argv.index("--models") + 1]).glob("*.ant"))
    models = [m for m in MODELS if only is None or only in m.name]
    jobs_list = [(e, m) for m in models for e in ENGINES]
    with ThreadPoolExecutor(jobs) as ex:
        results = dict(zip(jobs_list, ex.map(lambda em: spawn(em[0], em[1], n), jobs_list)))
    print(f"# hardware: {hardware()}\n# N={n} (median), jobs={jobs} concurrent subprocesses, tc = simulate({T0:g},{T1:g},{PTS}), rep100 = {REPS}x(reset+simulate)")
    for e in ENGINES:
        v = next((results[(e, m)].get("version") for m in models if results[(e, m)].get("version")), "?")
        print(f"# {e}: {v}")
    rows = []
    for m in models:
        for side, ref, oth in (("C", "c:libroadrunner", "c:nitro"), ("Py", "py:roadrunner", "py:nitro"), ("Strict", "py:roadrunner", "py:strict")):
            a, b = results[(ref, m)], results[(oth, m)]
            ag = agree(a, b, m)
            ag2 = agree(results[("py:roadrunner", m)], b, m)  # second reference: libroadrunner 2.11 (Python wheel)
            row = {"model": m.name, "api": side, "rr": a, "nitro": b, "agree": ag, "agree_rr211": ag2}
            rows.append(row)
            errs = {k: v for e in (a, b) for k, v in e.items() if k.endswith("error")}
            print(f"\n{m.name} [{side}]" + (f"  ERRORS {json.dumps({ref: {k: v for k, v in a.items() if k.endswith('error')}, oth: {k: v for k, v in b.items() if k.endswith('error')}})}" if errs else ""))
            for q in ("load", "tc", "rep100", "ss", "jac", "ee", "fcc", "ccc", "mca"):
                ta, tb = a.get(q), b.get(q)
                sp = f"{ta / tb:7.1f}x" if ta and tb else "      -"
                agq, agq2 = ag.get(q), ag2.get(q)
                print(f"  {q:7s} rr {fmt(ta):>11s}  nitro {fmt(tb):>11s}  speedup {sp}  " +
                      ("" if agq is None else f"agree={'yes' if agq[0] else 'NO '} maxrel={agq[1]:.1e}") +
                      ("" if side != "C" or agq2 is None else f"  vs rr2.11: {'yes' if agq2[0] else 'NO '} {agq2[1]:.1e}"))
    out = arg("--json", None)
    if out: pathlib.Path(out).write_text(json.dumps({"hardware": hardware(), "n": n, "jobs": jobs, "rows": rows}))
