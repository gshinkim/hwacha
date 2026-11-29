"""A/B: run the libRoadRunner C API calls Iridium makes, on the original engine and on Nitro, and compare.
Usage: python3 -I tests/ab_engine.py   (from SB_Workspace, after scripts/swap-engine.sh)
Each engine runs in its own subprocess so the two dylibs never share a process."""
import ctypes as C, json, math, subprocess, sys, pathlib
ROOT = pathlib.Path(__file__).resolve().parent.parent
M = ROOT / "build/IridiumNitro.app/Contents/MacOS"
LIBS = {"libroadrunner": M / "libroadrunner_c_api.libroadrunner.dylib", "nitro": M / "libroadrunner_c_api.dylib"}
CHAOTIC = {"Lorenz.ant"}  # trajectories diverge by design; compare up to t=10 only
MODELS = sorted((ROOT / "reference/src/IridiumSimulator").glob("*.ant"))

def run(lib, ant_path):
    ant = C.CDLL(str(M / "libantimony.dylib")); rr = C.CDLL(str(lib))
    ant.loadAntimonyString.restype = C.c_long; ant.getMainModuleName.restype = C.c_char_p
    ant.getSBMLString.restype = C.c_char_p; ant.getSBMLString.argtypes = [C.c_char_p]
    if ant.loadAntimonyString(ant_path.read_text().encode()) < 0: return {"error": "antimony"}
    sbml = ant.getSBMLString(ant.getMainModuleName())
    rr.createRRInstance.restype = C.c_void_p; h = C.c_void_p(rr.createRRInstance())
    rr.getLastError.restype = C.c_char_p
    for f in ["loadSBML", "steadyState", "getCC", "getValue"]: getattr(rr, f).restype = C.c_bool
    if not rr.loadSBML(h, sbml): return {"error": "load: " + rr.getLastError().decode()}
    out = {}
    rr.simulateEx.restype = C.c_void_p; rr.simulateEx.argtypes = [C.c_void_p, C.c_double, C.c_double, C.c_int]
    d = rr.simulateEx(h, 0.0, 20.0, 201)
    if d:
        nr, nc = rr.getRRDataNumRows(C.c_void_p(d)), rr.getRRDataNumCols(C.c_void_p(d)); v = C.c_double()
        rr.getRRDataColumnLabel.restype = C.c_char_p
        out["cols"] = [rr.getRRDataColumnLabel(C.c_void_p(d), c).decode() for c in range(nc)]
        rows = []
        for r in range(nr):
            row = []
            for c in range(nc): rr.getRRCDataElement(C.c_void_p(d), r, c, C.byref(v)); row.append(v.value)
            rows.append(row)
        out["last"] = rows[-1]; out["mid"] = rows[nr // 2]
    else: out["sim_error"] = rr.getLastError().decode()
    rr.reset(h); cl = C.c_double()
    out["ss"] = bool(rr.steadyState(h, C.byref(cl)))
    return out

def close(a, b, rtol=1e-3, atol=1e-6):
    if isinstance(a, list): return len(a) == len(b) and all(close(x, y, rtol, atol) for x, y in zip(a, b))
    if isinstance(a, float): return (math.isnan(a) and math.isnan(b)) or abs(a - b) <= atol + rtol * abs(b)
    return a == b

if __name__ == "__main__" and len(sys.argv) == 3:
    print(json.dumps(run(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])))); sys.exit()
if __name__ == "__main__":
    fails = 0
    for m in MODELS:
        res = {}
        for k, lib in LIBS.items():
            p = subprocess.run([sys.executable, "-I", __file__, str(lib), str(m)], capture_output=True, text=True, timeout=120)
            res[k] = json.loads(p.stdout) if p.returncode == 0 and p.stdout else {"crash": p.stderr[-300:]}
        a, b = res["libroadrunner"], res["nitro"]
        same = all(close(a.get(k), b.get(k)) for k in (("cols", "mid", "ss") if m.name in CHAOTIC else ("cols", "last", "mid", "ss")))
        fails += not same
        print(f"{'OK  ' if same else 'DIFF'} {m.name:28s}", "" if same else json.dumps({"rr": a, "nitro": b})[:600])
    print(f"{len(MODELS) - fails}/{len(MODELS)} models agree")
