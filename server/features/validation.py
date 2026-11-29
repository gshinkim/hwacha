"""Validation collector: lists every val_* tool and runs a chosen set. Tool modules are imported lazily
inside handlers because this module is itself loaded while the features registry is being built."""
import importlib
import pkgutil
import time


def _tools():
    pkg = importlib.import_module(__package__)
    mods = [importlib.import_module(f"{__package__}.{m.name}") for m in pkgutil.iter_modules(pkg.__path__)
            if m.name.startswith("val_")]
    return [m.TOOL for m in mods if hasattr(m, "TOOL")]


def tools(ctx, payload):
    return {"tools": _tools()}


def _report(tid, verdict, summary, t0, limitations=()):
    return {"tool": tid, "verdict": verdict, "summary": summary, "findings": [], "limitations": list(limitations),
            "runtimeSec": time.perf_counter() - t0}


def _rows(d):
    return [{"species": k, "time": t, "value": v, "sd": (d.get("sd") or {}).get(k, [None] * len(d["time"]))[i]}
            for k, ys in d["series"].items() for i, (t, v) in enumerate(zip(d["time"], ys)) if v is not None]


def _experiments(d):
    sd = d.get("sd") or {}
    return {"experiments": [{"id": "exp1", "conditions": {}, "time": d["time"],
                             "observables": {k: {"expr": k, "values": v, "sd": sd.get(k)} for k, v in d["series"].items()}}]}


# The UI sends one data shape, {time:[...], series:{id:[...]}, sd?:{id:[...]}} (nulls = missing);
# tools that were written against another shape get it converted here.
ADAPT = {"chronocell": _rows, "biobit": _experiments}


def _missing_input(tid, data, opts):
    """Inputs a tool requires that the runAll caller did not give: reported as inconclusive, not as a tool error."""
    if tid == "biobit" and not opts.get("target"):
        return "Needs a target species to forecast (options.biobit.target); none was given."
    if tid == "chronocell" and data and not any(v is not None for col in (data.get("sd") or {}).values() for v in col):
        return "Needs a measurement sd for every value (e.g. an S1_sd column); none was given."
    return None


def run_all(ctx, payload):
    handlers = importlib.import_module(__package__).HANDLERS
    known = {t["id"]: t for t in _tools()}
    ids = payload.get("tools") or list(known)
    data, reports = payload.get("data"), []
    # ponytail: sequential; tools share ctx and some use the shared model. Thread pool if runAll gets slow.
    for i, tid in enumerate(ids):
        t0 = time.perf_counter()
        if ctx.cancelled:
            return {"reports": reports, "cancelled": True}
        ctx.progress({"tool": tid, "done": i, "total": len(ids)})
        tool, fn = known.get(tid), handlers.get(f"val.{tid}.run")
        if tool is None or fn is None:
            reports.append(_report(tid, "error", f"No validation tool {tid!r} is installed.", t0))
        elif "data" in tool.get("inputs", []) and not data:
            reports.append(_report(tid, "inconclusive", "Needs experimental data; none was given.", t0,
                                   ["Paste data in the Data box to run this tool."]))
        elif (why := _missing_input(tid, data, (payload.get("options") or {}).get(tid, {}))):
            reports.append(_report(tid, "inconclusive", why, t0, ["Not run: a required input was not supplied."]))
        else:
            try:
                d = ADAPT[tid](data) if data and tid in ADAPT else data
                reports.append(fn(ctx, {**(payload.get("options") or {}).get(tid, {}), "data": d}))
            except Exception as e:  # one broken tool must not hide the others' results
                reports.append(_report(tid, "error", f"{type(e).__name__}: {e}", t0))
    ctx.progress({"done": len(ids), "total": len(ids)})
    return {"reports": reports}


HANDLERS = {"val.tools": tools, "val.runAll": run_all}
