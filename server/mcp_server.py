"""Hwacha MCP server: MCP over stdio (JSON-RPC 2.0, newline-delimited JSON), no `mcp` package needed.

Exposes simulation (load_model, get_model, simulate, steady_state, mca, parameter_scan), the calibration tools of the
Calibration Studio spec section 19 (where a backing handler exists), and every handler in features.HANDLERS as
<area>_<verb> (calib.parseData -> calib_parse_data). It reuses Session/Ctx from nitro_server.py, so the GUI, MCP and
scripts run the same services.

Safety: no shell tool (script.* and ai.* are not exposed); files are read and written only under --root; model edits
come back as proposals and are written only when the call says write:true.

Run: python3 server/mcp_server.py --root <project dir>      (logs go to stderr; stdout carries only protocol)
"""
import argparse
import base64
import difflib
import json
import os
import pathlib
import re
import sys
import threading
import time
import traceback

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
PROTOCOL_OUT, sys.stdout = sys.stdout, sys.stderr  # stray print() from engine/handlers must not corrupt the protocol

from nitro_server import Ctx, Session, _json_default  # noqa: E402
import features  # noqa: E402

PROTOCOL = "2025-06-18"
SUPPORTED = {"2025-06-18", "2025-03-26", "2024-11-05"}
EXCLUDED_PREFIXES = ("script.", "ai.")  # arbitrary code / agent spawning: no shell through MCP
MAX_RESULT = 4_000_000  # chars of tool-result JSON; Claude Code disconnects a server on a stdout line over 16 MB


def log(*a):
    print("[hwacha mcp]", *a, file=sys.stderr, flush=True)


def tool_name(handler):
    """'calib.parseData' -> 'calib_parse_data'."""
    return re.sub(r"(?<=[a-z0-9])([A-Z])", r"_\1", handler).replace(".", "_").lower()


OBJ = {"type": "object", "additionalProperties": True}
NUMS = {"type": "array", "items": {"type": "number"}}
VALUES = {"type": "object", "additionalProperties": {"type": "number"},
          "description": "Values to set before running, keyed by id: parameter 'k1', initial value 'init([S1])'."}
PROBLEM = {"type": "object", "description": "Calibration problem as in docs/CONTRACTS.md: experiments, parameters, "
           "objective, method, options.", "properties": {
               "experiments": {"type": "array", "items": OBJ}, "parameters": {"type": "array", "items": OBJ},
               "objective": {"enum": ["sse", "wlsq", "gauss_nll"]}, "method": {"type": "string"}, "options": OBJ},
           "required": ["experiments", "parameters"]}
PATH = {"type": "string", "description": "Path relative to --root (absolute paths must also lie under --root)."}
WRITE = {"type": "boolean", "default": False, "description": "Write the file under --root. Default: return a proposal only."}


def obj(props, required=()):
    return {"type": "object", "properties": props, "required": list(required), "additionalProperties": False}


# Schemas for important feature handlers; others get a permissive object schema.
SCHEMAS = {
    "calib.parseData": obj({"text": {"type": "string"}, "base64": {"type": "string"}, "filename": {"type": "string"},
                            "format": {"enum": ["csv", "tsv", "json", "xlsx"]}, "sheet": {"type": "string"}}),
    "calib.suggestMapping": obj({"columns": {"type": "array", "items": {"type": "string"}}}, ["columns"]),
    "calib.suggestParameters": obj({}),
    "calib.validate": obj({"problem": PROBLEM}, ["problem"]),
    "calib.fit": obj({"problem": PROBLEM}, ["problem"]),
    "calib.script": obj({"problem": PROBLEM}, ["problem"]),
    "val.tools": obj({}),
    "val.runAll": {"type": "object", "properties": {"tools": {"type": "array", "items": {"type": "string"}}, "data": OBJ,
                                                    "options": OBJ}, "additionalProperties": True},
    "pathway.graph": obj({}),
    "pathway.edit": {"type": "object", "properties": {"ops": {"type": "array", "items": OBJ}}, "required": ["ops"],
                     "additionalProperties": True},
    "pathway.validateEdit": obj({"antimony": {"type": "string"}}, ["antimony"]),
    "pathway.searchAnnotation": obj({"query": {"type": "string"}, "db": {"enum": ["chebi", "uniprot", "go"]}}, ["query"]),
    "core.ping": OBJ,
    "model.info": obj({}),
}

DESCRIPTIONS = {
    "calib.fit": "Fit model parameters to data (any method in the calibration contract). Long; reports progress.",
    "calib.validate": "Check a calibration problem for errors and warnings before fitting.",
    "calib.parseData": "Parse CSV/TSV/JSON/XLSX experimental data text into columns and rows.",
    "calib.suggestMapping": "Suggest which model observable each data column maps to, with confidence.",
    "calib.suggestParameters": "Suggest fit parameters and heuristic bounds for the loaded model.",
    "calib.script": "Generate a standalone Python script reproducing a calibration.",
    "val.runAll": "Run model validation tools; returns one report per tool.",
    "val.tools": "List available model validation tools.",
    "pathway.edit": "Propose a model edit (returns new Antimony and a diff; never applies it).",
    "model.info": "Ids of species, parameters and reactions in the loaded model.",
}


# ---------- app bridge: drive the open Hwacha window (docs/CONTRACTS.md "App bridge") ----------
ENGINE_URL = f"ws://127.0.0.1:{int(os.environ.get('HWACHA_PORT', 47137))}"
SHOWN = " Runs in the open Hwacha window; the user sees it happen."
# One catalogue for the app actions (name, arguments, description, shared enums); AppBridge.tsx reads the same file.
CATALOGUE = json.loads(pathlib.Path(__file__).with_name("app_actions.json").read_text())


def resolve(x):
    """Inline {"$ref": "#/defs/name"} from the catalogue, so clients get plain schemas."""
    if isinstance(x, dict):
        if "$ref" in x:
            return resolve(CATALOGUE["defs"][x["$ref"].removeprefix("#/defs/")])
        return {k: resolve(v) for k, v in x.items()}
    return [resolve(v) for v in x] if isinstance(x, list) else x


# action -> (input properties, required, description). Tool name: app_<action>, '.' -> '_', camelCase -> snake_case.
APP_ACTIONS = {a: (resolve(e["properties"]), e["required"], e["description"]) for a, e in CATALOGUE["actions"].items()}
TIMEOUT = CATALOGUE["defs"]["timeoutSec"]
NO_ENGINE = (f"Cannot reach the Hwacha engine at {ENGINE_URL}. Ask the user to open Hwacha.app (or run scripts/dev.sh "
             "and open the page), then try again. The headless tools (simulate, load_model, ...) work without the app "
             "but do not show in its window.")


def app_tool_name(action):
    return "app_status" if action == "app.status" else "app_" + tool_name(action)


def bridge_call(action, args, ctx):
    """One bridge.call over a fresh socket to the engine; progress frames go to ctx.progress."""
    from websockets.sync.client import connect
    args = dict(args)
    timeout = args.pop("timeoutSec", 120)
    if (action in ("projects.delete", "scripts.delete") or action == "calibrate.data" and args.get("remove")) \
            and args.get("confirm") is not True:
        raise PermissionError(f"{action} deletes for good, so it needs confirm:true. Ask the user first.")
    try:
        with connect(ENGINE_URL, open_timeout=3, max_size=2**26) as ws:
            ws.send(json.dumps({"type": "bridge.call", "id": 1,
                                "payload": {"action": action, "args": args, "timeoutSec": timeout}}))
            while True:
                if ctx.cancelled:  # the engine forwards this to the app, which aborts the action
                    ws.send(json.dumps({"type": "cancel", "id": 1}))
                    raise RuntimeError(f"Cancelled {action}.")
                try:
                    m = json.loads(ws.recv(timeout=1))
                except TimeoutError:
                    continue
                if "progress" in m:
                    ctx.progress(m)
                elif "errorMessage" in m:
                    raise RuntimeError(m["errorMessage"])
                else:
                    return m.get("data")
    except (OSError, TimeoutError) as e:  # refused / no engine listening (open_timeout)
        raise ConnectionError(NO_ENGINE) from e


class Server:
    def __init__(self, root, out=PROTOCOL_OUT):
        self.root = pathlib.Path(root).resolve()
        self.out, self.out_lock = out, threading.Lock()
        self.session, self.lock = Session(), threading.Lock()
        self.running = {}  # request id -> Ctx (for notifications/cancelled)
        self.fits, self.fit_lock = [], threading.Lock()
        self.protocol = PROTOCOL
        self.tools = {}  # name -> (schema, description, fn(args, ctx))
        self._register()

    # ---------- transport ----------
    def send(self, obj):
        line = json.dumps(obj, default=_json_default, allow_nan=False)
        with self.out_lock:
            self.out.write(line + "\n")
            self.out.flush()

    def serve(self, inp=sys.stdin):
        log(f"root={self.root} tools={len(self.tools)}")
        threads = []
        for raw in inp:
            raw = raw.strip()
            if not raw:
                continue
            try:
                msg = json.loads(raw)
            except json.JSONDecodeError as e:
                self.send({"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": f"Parse error: {e}"}})
                continue
            for m in msg if isinstance(msg, list) else [msg]:
                if m.get("method") == "tools/call" and "id" in m:  # long jobs: keep reading so ping/cancel still work
                    t = threading.Thread(target=self.dispatch, args=(m,), daemon=True)
                    t.start()
                    threads.append(t)
                else:
                    self.dispatch(m)
        for t in threads:  # stdin closed: finish in-flight calls before exiting
            t.join()

    def dispatch(self, m):
        mid, method = m.get("id"), m.get("method")
        if method is None:
            return  # a response to something we never send
        try:
            result = self.handle(method, m.get("params") or {}, mid)
        except RpcError as e:
            if mid is not None:
                self.send({"jsonrpc": "2.0", "id": mid, "error": {"code": e.code, "message": str(e)}})
            return
        except Exception as e:  # protocol-level failure
            log(traceback.format_exc())
            if mid is not None:
                self.send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32603, "message": f"{type(e).__name__}: {e}"}})
            return
        if mid is not None:
            self.send({"jsonrpc": "2.0", "id": mid, "result": result})

    def handle(self, method, params, mid):
        if method == "initialize":
            asked = params.get("protocolVersion")
            self.protocol = asked if asked in SUPPORTED else PROTOCOL
            return {"protocolVersion": self.protocol, "capabilities": {"tools": {"listChanged": False}},
                    "serverInfo": {"name": "hwacha", "title": "Hwacha", "version": "0.1.0"},
                    "instructions": "If the Hwacha app is open, prefer the app_* tools: they work in the user's window "
                                    "like a person would (create projects, edit the model, simulate, calibrate, "
                                    "validate). Start with app_status. Otherwise load a model with load_model (Antimony text or a file under the root), then "
                                    "simulate, analyse or calibrate. Model edits come back as proposals."}
        if method == "ping":
            return {}
        if method.startswith("notifications/"):
            if method == "notifications/cancelled":
                ctx = self.running.get(params.get("requestId"))
                if ctx:
                    ctx.cancelled = True
            return None
        if method == "tools/list":
            return {"tools": [{"name": n, "description": d, "inputSchema": s} for n, (s, d, _) in self.tools.items()]}
        if method == "tools/call":
            return self.call(params, mid)
        raise RpcError(-32601, f"Method not found: {method}")

    def call(self, params, mid):
        name, args = params.get("name"), params.get("arguments") or {}
        if name not in self.tools:
            raise RpcError(-32602, f"Unknown tool: {name}")
        token = (params.get("_meta") or {}).get("progressToken")
        count = [0]

        def progress(obj):  # Ctx calls send({"id":..., "progress": data})
            if token is None:
                return
            count[0] += 1
            data = obj.get("progress")
            self.send({"jsonrpc": "2.0", "method": "notifications/progress", "params": {
                "progressToken": token, "progress": count[0],
                "message": json.dumps(data, default=_json_default)[:2000]}})

        ctx = Ctx(self.session, self.lock, progress, mid)
        self.running[mid] = ctx
        try:
            out = self.tools[name][2](args, ctx)
            text = json.dumps(out, default=_json_default, allow_nan=False)
            if len(text) > MAX_RESULT:  # the reply carries it twice (text + structuredContent) on one stdout line
                raise ValueError(f"The result is {len(text) / 1e6:.1f} MB, over the {MAX_RESULT / 1e6:g} MB one reply "
                                 "can carry (MCP clients drop the connection on larger messages). Ask for less: "
                                 "fewer selections, points or replicates.")
            res = {"content": [{"type": "text", "text": text}], "isError": False}
            if isinstance(out, dict) and self.protocol >= "2025-06-18":
                res["structuredContent"] = json.loads(text)
            return res
        except Exception as e:  # tool failures are results the model can read, not protocol errors
            log(traceback.format_exc())
            return {"content": [{"type": "text", "text": f"{type(e).__name__}: {e}"}], "isError": True}
        finally:
            self.running.pop(mid, None)

    # ---------- helpers ----------
    def path(self, p):
        q = (self.root / p).resolve()
        if q != self.root and not q.is_relative_to(self.root):
            raise PermissionError(f"{p!r} is outside the allowed root {self.root}")
        return q

    def write(self, p, text):
        q = self.path(p)
        q.parent.mkdir(parents=True, exist_ok=True)
        q.write_text(text)
        return str(q)

    def rr(self):
        with self.lock:
            return self.session.model(None)

    def run_session(self, fn, payload):
        with self.lock:
            return fn(self.session, self.session.model(None), payload)

    def add(self, name, schema, desc, fn):
        assert name not in self.tools, name
        self.tools[name] = (schema, desc, fn)

    # ---------- tools ----------
    def _register(self):
        H = features.HANDLERS
        self.add("load_model", obj({"antimony": {"type": "string"}, "path": PATH}),
                 "Load a model from Antimony text or an Antimony/SBML file under the root. Returns species, "
                 "reactions and parameter values.", self.t_load)
        self.add("get_model", obj({}), "Current model Antimony source and its ids/values.", self.t_get)
        self.add("simulate", obj({
            "start": {"type": "number", "default": 0}, "end": {"type": "number", "default": 10},
            "points": {"type": "integer", "default": 101, "minimum": 2, "maximum": 100000},
            "selections": {"type": "array", "items": {"type": "string"},
                           "description": "Ids to record: species (concentration), reaction (flux), parameter, \"S1'\" rate. Default: all floating species."},
            "values": VALUES, "reset": {"type": "boolean", "default": True}}),
            "Time-course simulation of the loaded model. Returns columnNames and rows.", self.t_simulate)
        self.add("steady_state", obj({"values": VALUES}),
                 "Steady state: concentrations, eigenvalues, Jacobian and scaled MCA matrices.", self.t_steady)
        self.add("mca", obj({"values": VALUES}),
                 "Metabolic control analysis at steady state: scaled flux and concentration control coefficients and "
                 "elasticities.", self.t_mca)
        self.add("parameter_scan", obj({
            "parameter": {"type": "string", "description": "Id to vary, e.g. 'k1' or 'init([S1])'."},
            "values": NUMS, "start": {"type": "number"}, "stop": {"type": "number"},
            "steps": {"type": "integer", "minimum": 2, "maximum": 1000}, "log": {"type": "boolean", "default": False},
            "mode": {"enum": ["steady_state", "time_course"], "default": "steady_state"},
            "selections": {"type": "array", "items": {"type": "string"}},
            "end": {"type": "number", "default": 10}, "points": {"type": "integer", "default": 101}}, ["parameter"]),
            "Vary one parameter over values (or start/stop/steps); steady_state mode returns concentrations per value, "
            "time_course mode one trajectory per value.", self.t_scan)
        self.add("inspect_model", obj({}), "Structure of the loaded model: species, reactions, parameters with values, "
                 "stoichiometry.", self.t_inspect)

        if "calib.parseData" in H:
            self.add("import_dataset", obj({"path": PATH, "text": {"type": "string"}, "format": {"enum": ["csv", "tsv", "json", "xlsx"]},
                                            "sheet": {"type": "string"}}),
                     "Read an experimental dataset (file under root, or text) and parse it into columns and rows; "
                     "includes suggested column-to-model mappings when a model is loaded.", self.t_import)
        if "calib.validate" in H:
            self.add("validate_calibration_problem", obj({"problem": PROBLEM}, ["problem"]),
                     "Check a calibration problem for errors and warnings.", lambda a, c: H["calib.validate"](c, a))
        if "calib.fit" in H:
            for tname, method, desc in [
                    ("run_local_fit", "trf", "Local fit (default trf; method may be trf, lm, lbfgsb, nelder)."),
                    ("run_multistart_fit", "multistart", "Multistart local fits from sampled starts (options.starts, sampler, seed)."),
                    ("run_global_fit", "de", "Global fit (default differential evolution; or dual_annealing)."),
                    ("run_hybrid_fit", "hybrid", "Global search followed by local refinement.")]:
                self.add(tname, obj({"problem": PROBLEM, "method": {"type": "string", "default": method}}, ["problem"]),
                         desc + " Long; reports progress; result is stored for get_fit_results.",
                         lambda a, c, m=method: self.t_fit(a, c, m))
            self.add("get_fit_results", obj({"fit_id": {"type": "integer", "description": "Default: latest."}}),
                     "Results of a fit run in this MCP session.", self.t_results)
        self.add("export_calibration_problem", obj({"problem": PROBLEM, "path": PATH, "write": WRITE}, ["problem"]),
                 "Export a calibration problem as JSON (plus a reproduction script when available); writes under root "
                 "only with write:true.", self.t_export)
        self.add("propose_parameter_update", obj({
            "parameters": {"type": "object", "additionalProperties": {"type": "number"}},
            "fit_id": {"type": "integer", "description": "Use estimates from this fit (default latest) if parameters is absent."},
            "path": PATH, "write": WRITE}),
            "Propose new Antimony with updated parameter values; returns the text and a diff. Never changes the "
            "loaded model; writes a file under root only with write:true.", self.t_propose)

        for h, fn in sorted(H.items()):
            if h.startswith(EXCLUDED_PREFIXES):
                continue
            self.add(tool_name(h), SCHEMAS.get(h, OBJ), DESCRIPTIONS.get(h, f"Hwacha handler {h}."),
                     lambda a, c, fn=fn: fn(c, a))
        for n, (schema, desc, fn) in self.tools.items():
            self.tools[n] = (schema, desc + " Headless: does not show in the Hwacha app window (app_* tools do); "
                             "use it when the app is closed.", fn)

        for action, (props, req, desc) in APP_ACTIONS.items():
            self.add(app_tool_name(action), obj({**props, "timeoutSec": TIMEOUT}, req), desc + SHOWN,
                     lambda a, c, action=action: bridge_call(action, a, c))

    def t_load(self, a, ctx):
        if a.get("path"):
            q = self.path(a["path"])
            text = q.read_text()
            if q.suffix.lower() in (".xml", ".sbml") or text.lstrip().startswith("<"):
                import tellurium_nitro as te
                from features.pathway_layout import preserve
                text = preserve(te.sbmlToAntimony(text), text)
        elif a.get("antimony"):
            text = a["antimony"]
        else:
            raise ValueError("Give antimony or path.")
        with self.lock:
            self.session.model(text)
        return self.run_session(Session.load_model, {})

    def t_get(self, a, ctx):
        return {"antimony": self.session.source, **self.run_session(Session.load_model, {})}

    def t_inspect(self, a, ctx):
        with self.lock:
            rr = self.session.model(None)
            info = Session.load_model(self.session, rr, {})
            n = rr.getFullStoichiometryMatrix() if rr.getNumReactions() else None
            from nitro_server import _matrix
            return {**info, "compartments": list(rr.getCompartmentIds()),
                    "stoichiometry": _matrix(n) if n is not None else None}

    def t_simulate(self, a, ctx):
        rr = self.rr()
        sel = a.get("selections") or list(rr.getFloatingSpeciesIds())
        return self.run_session(Session.time_course, {
            "startTime": a.get("start", 0), "endTime": a.get("end", 10), "numberOfPoints": a.get("points", 101),
            "selectionList": sel, "variableValues": a.get("values") or {}, "resetInitialConditions": a.get("reset", True)})

    def t_steady(self, a, ctx):
        return self.run_session(Session.steady_state, {"variableValues": a.get("values") or {}})

    def t_mca(self, a, ctx):
        ss = self.t_steady(a, ctx)
        return {k: ss[k] for k in ("value", "concentrations", "fluxControl", "concentrationControl", "elasticities")}

    def t_scan(self, a, ctx):
        import numpy as np
        vals = a.get("values")
        if not vals:
            if a.get("start") is None or a.get("stop") is None:
                raise ValueError("Give values or start/stop.")
            n = int(a.get("steps", 11))
            vals = (np.geomspace if a.get("log") else np.linspace)(a["start"], a["stop"], n).tolist()
        p, out = a["parameter"], []
        for i, v in enumerate(vals):
            if ctx.cancelled:
                return {"parameter": p, "results": out, "cancelled": True}
            try:
                if a.get("mode") == "time_course":
                    r = self.t_simulate({"end": a.get("end", 10), "points": a.get("points", 101),
                                        "selections": a.get("selections"), "values": {p: v}}, ctx)
                else:
                    ss = self.t_steady({"values": {p: v}}, ctx)
                    r = {"value": ss["value"], "concentrations": {c["name"]: c["value"] for c in ss["concentrations"]}}
                out.append({"x": v, **r})
            except Exception as e:  # one failing point is reported, not hidden
                out.append({"x": v, "error": f"{type(e).__name__}: {e}"})
            ctx.progress({"done": i + 1, "total": len(vals)})
        return {"parameter": p, "results": out, "cancelled": False}

    def t_import(self, a, ctx):
        payload = {k: a[k] for k in ("text", "format", "sheet") if a.get(k)}
        if a.get("path"):
            q = self.path(a["path"])
            raw = q.read_bytes()
            payload["filename"] = q.name
            if raw[:2] == b"PK":
                payload["base64"] = base64.b64encode(raw).decode()
            else:
                payload["text"] = raw.decode("utf-8-sig")
        if "text" not in payload and "base64" not in payload:
            raise ValueError("Give path or text.")
        res = features.HANDLERS["calib.parseData"](ctx, payload)
        if self.session.source and "calib.suggestMapping" in features.HANDLERS and isinstance(res, dict) and res.get("columns"):
            try:
                res["mapping"] = features.HANDLERS["calib.suggestMapping"](ctx, {"columns": res["columns"]})
            except Exception as e:
                res["mapping"] = {"error": f"{type(e).__name__}: {e}"}
        return res

    def t_fit(self, a, ctx, method):
        problem = dict(a["problem"])
        problem["method"] = a.get("method") or problem.get("method") or method
        t0 = time.time()
        res = features.HANDLERS["calib.fit"](ctx, {"problem": problem})
        with self.fit_lock:
            self.fits.append({"problem": problem, "result": res, "finishedAt": time.time(), "wallSec": time.time() - t0})
            fid = len(self.fits) - 1
        return {"fit_id": fid, **res} if isinstance(res, dict) else {"fit_id": fid, "result": res}

    def _fit(self, fid):
        with self.fit_lock:
            if not self.fits:
                raise LookupError("No fit has run in this session.")
            return fid if fid is not None else len(self.fits) - 1, self.fits[fid if fid is not None else -1]

    def t_results(self, a, ctx):
        fid, f = self._fit(a.get("fit_id"))
        return {"fit_id": fid, **f}

    def t_export(self, a, ctx):
        out = {"problem": a["problem"]}
        if "calib.script" in features.HANDLERS:
            try:
                out["python"] = features.HANDLERS["calib.script"](ctx, {"problem": a["problem"]}).get("python")
            except Exception as e:
                out["scriptError"] = f"{type(e).__name__}: {e}"
        if a.get("write"):
            p = a.get("path") or "calibration_problem.json"
            out["written"] = [self.write(p, json.dumps(a["problem"], indent=2))]
            if out.get("python"):
                out["written"].append(self.write(str(pathlib.Path(p).with_suffix(".py")), out["python"]))
        return out

    def t_propose(self, a, ctx):
        src = self.session.source
        if src is None:
            raise RuntimeError("No model loaded.")
        params = a.get("parameters")
        if not params:
            _, f = self._fit(a.get("fit_id"))
            params = {p["id"]: p["estimate"] for p in (f["result"].get("parameters") or []) if p.get("estimate") is not None}
        new, missing = update_parameters(src, params)
        out = {"antimony": new, "parameters": params, "notFound": missing,
               "diff": "".join(difflib.unified_diff(src.splitlines(True), new.splitlines(True), "model.ant", "proposed.ant"))}
        if a.get("write"):
            out["written"] = self.write(a.get("path") or "model_proposed.ant", new)
        return out


def update_parameters(src, params):
    """Replace `id = value` assignments in Antimony; ids with no assignment are appended. -> (text, appended ids)."""
    text, appended = src, []
    for pid, v in params.items():
        pat = re.compile(rf"(^|[;\n]\s*)({re.escape(pid)}\s*=\s*)([^;\n]+)", re.M)
        text, n = pat.subn(lambda m: f"{m.group(1)}{m.group(2)}{v:.6g}", text)
        if n == 0:
            appended.append(pid)
            text = text.rstrip("\n") + f"\n{pid} = {v:.6g}\n"
    return text, appended


class RpcError(Exception):
    def __init__(self, code, msg):
        super().__init__(msg)
        self.code = code


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--root", default=os.getcwd(), help="Directory the server may read and write (default: cwd).")
    a = ap.parse_args()
    Server(a.root).serve()


if __name__ == "__main__":
    main()
