"""Hwacha engine server.

Speaks WebIridium's RoadRunner-server protocol (src/features/simulation/RoadrunnerServerSimulator.ts)
over WebSocket on 127.0.0.1:47137, with Tellurium Nitro as the engine.

  request : {"type": "loadModel"|"timeCourse"|"steadyState", "id": n, "internalState": <antimony>|absent, "payload": {...}}
  response: {"id": n, "data": {...}}  or  {"id": n, "errorMessage": "..."}
  progress: {"id": n, "progress": {...}}   (zero or more, before the response; ignored by WebIridium's pool)
  cancel  : {"type": "cancel", "id": n}     sets ctx.cancelled for task n (or forwards to the app for bridge.call n)

Feature modules in server/features/*.py each export HANDLERS = {"<area>.<verb>": fn(ctx, payload)}.
fn runs in a worker thread; ctx.model() is this socket's model, ctx.fresh_model() a private copy for long jobs.

`internalState` is only sent when it changed for this socket, so the last model is kept per connection.
Run: python3 server/nitro_server.py
"""
import asyncio
import os
import json
import math
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import numpy as np
import tellurium_nitro as te
import websockets

import features

HOST, PORT = "127.0.0.1", int(os.environ.get("HWACHA_PORT", 47137))  # env override for tests
# Browsers always send Origin on a WebSocket handshake; any web page could otherwise reach script.run / ai.chat.
# Allow loopback UI origins (launcher :47138, the app's WKWebView, vite dev on any port) and non-browser
# clients (no Origin: tests, scripts). ponytail: any loopback port is trusted; add a per-launch token if that matters.
ALLOWED_ORIGIN = re.compile(r"https?://(127\.0\.0\.1|localhost|\[::1\])(:\d+)?")


def _num(x):
    x = float(x)
    return x if math.isfinite(x) else None  # JSON has no NaN/Inf; the UI shows a gap


def _rows(a):
    """Array -> nested lists of floats, non-finite as None: _num per element, vectorized (500-species MCA: 2.6M)."""
    a = np.asarray(a, dtype=float)
    ok = np.isfinite(a)
    if ok.all():
        return a.tolist()
    out = a.astype(object)
    out[~ok] = None
    return out.tolist()


def _matrix(m):
    """NamedArray / ndarray -> {rows, columns, values} as WebIridium's SteadyStateResponseItem."""
    rows = list(getattr(m, "rownames", []) or [])
    cols = list(getattr(m, "colnames", []) or [])
    a = np.atleast_2d(np.asarray(m, dtype=float)) if np.size(m) else np.zeros((len(rows), len(cols)))
    return {"rows": rows, "columns": cols, "values": _rows(a)}


def _loada(source):
    """te.loada on RoadRunner Nitro. Hwacha's Python has no libroadrunner (scripts/setup-engine.sh)."""
    return te.loada(source)


class Session:
    """One model per socket; rebuilt only when the Antimony text changes."""

    def __init__(self):
        self.source = None
        self.rr = None
        self.dirty_init = False

    def model(self, source):
        if source is not None and source != self.source:
            self.rr = _loada(source)
            self.source = source
            self.dirty_init = False
        if self.rr is None:
            raise RuntimeError("No model loaded.")
        return self.rr

    def _reset(self):
        """resetAll keeps init(...) values set earlier, so a slider moved back to its default would stay applied.
        Reload the model instead (te.loada of an unchanged text is cached and sub-millisecond)."""
        if self.dirty_init:
            self.rr, self.dirty_init = _loada(self.source), False
        else:
            self.rr.resetAll()
        return self.rr

    def _apply(self, rr, values, scan):
        """variableValues keys are setNames: 'init([S1])' or a parameter id (see loadModel)."""
        items = dict(values or {})
        if scan:
            items[scan["varyingParameter"]] = scan["varyingParameterValue"]
        rules = set(rr.getAssignmentRuleIds()) if items else ()
        for name, v in items.items():
            if name in rules:
                raise ValueError(f"'{name}' is set by an assignment rule; change the rule or its inputs instead.")
            if rr is self.rr and name.startswith("init("):
                self.dirty_init = True
            rr.setValue(name, float(v))

    @staticmethod
    def _rule_species(rr):
        """Species set by assignment rules: roadrunner lists them neither as floating nor boundary."""
        params = set(rr.getGlobalParameterIds())
        return [s for s in rr.getAssignmentRuleIds() if s not in params and s not in rr.getCompartmentIds()]

    def load_model(self, rr, _payload):
        rules = set(rr.getAssignmentRuleIds())
        return {
            "floatingSpecies": {s: float(rr.getValue(f"[{s}]")) for s in rr.getFloatingSpeciesIds() if s not in rules},
            "boundarySpecies": {s: float(rr.getValue(f"[{s}]")) for s in rr.getBoundarySpeciesIds()},
            "reactions": list(rr.getReactionIds()),
            "parameters": {p: float(rr.getValue(p)) for p in rr.getGlobalParameterIds() if p not in rules},
            # additive fields: COPASI shows rate-rule parameters as "ODEs"; rule-defined values are read-only
            "rateRules": list(rr.getRateRuleIds()),
            "assignmentRules": [p for p in rr.getGlobalParameterIds() if p in rules],
            "ruleSpecies": self._rule_species(rr),
        }

    @staticmethod
    def _selectors(rr, names):
        """UI names -> roadrunner selectors. Bare species = concentration; "S1'" = d[S1]/dt like COPASI's S1.Rate."""
        species = set(rr.getFloatingSpeciesIds()) | set(rr.getBoundarySpeciesIds())
        out = []
        for s in names:
            if s in species:
                out.append(f"[{s}]")
            elif s.endswith("'") and s[:-1] in species:
                out.append(f"[{s[:-1]}]'")
            else:
                out.append(s)
        return out

    def time_course(self, rr, p, ctx=None, source=None):
        sel = ["time"] + [s for s in p["selectionList"] if s != "time"]
        if p.get("stochastic"):
            return self._gillespie(p, sel, source or self.source, ctx)
        if p.get("resetInitialConditions", True):
            rr = self._reset()
        self._apply(rr, p.get("variableValues"), p.get("parameterScanOptions"))
        rr.timeCourseSelections = self._selectors(rr, sel)
        res = rr.simulate(float(p["startTime"]), float(p["endTime"]), int(p["numberOfPoints"]))
        return {"type": "timeCourse", "columnNames": sel, "rows": _rows(res)}

    def _gillespie(self, p, sel, source, ctx=None):
        """Gillespie SSA on a fixed grid. Replicate i uses seed + i on a fresh model (this engine only honours
        the seed on an integrator's first run). n > 1 returns the mean plus "X + sd" / "X - sd" species columns.
        On ctx.cancelled it stops and returns the replicates done so far (replicates = that count)."""
        st = p["stochastic"]
        n, seed = int(st.get("replicates", 1)), int(st.get("seed", 0))
        if not 1 <= n <= 1000:
            raise ValueError("Replicates must be between 1 and 1000.")
        if not p.get("resetInitialConditions", True):
            raise ValueError("Stochastic runs start from the initial conditions; turn on 'Reset initial conditions'.")
        runs = []
        for i in range(n):
            if ctx is not None and ctx.cancelled:
                break
            g = _loada(source)
            self._apply(g, p.get("variableValues"), p.get("parameterScanOptions"))
            g.setIntegrator("gillespie")
            g.integrator.variable_step_size = False
            g.setSeed(seed + i)
            g.timeCourseSelections = self._selectors(g, sel)
            runs.append(np.asarray(g.simulate(float(p["startTime"]), float(p["endTime"]), int(p["numberOfPoints"])), dtype=float))
        cancelled = len(runs) < n
        if not runs:
            raise RuntimeError("Cancelled before the first replicate finished.")
        runs, n = np.stack(runs), len(runs)
        cols, data = list(sel), [runs.mean(axis=0)]
        if n > 1:
            sd = runs.std(axis=0, ddof=1)
            species = set(g.getFloatingSpeciesIds()) | set(g.getBoundarySpeciesIds())
            idx = [k for k, s in enumerate(sel) if s in species]
            cols += [f"{sel[k]} + sd" for k in idx] + [f"{sel[k]} - sd" for k in idx]
            data += [data[0][:, idx] + sd[:, idx], data[0][:, idx] - sd[:, idx]]
        rows = np.hstack(data)
        return {"type": "timeCourse", "columnNames": cols, "rows": _rows(rows),
                "replicates": n, "seed": seed, "cancelled": cancelled}

    def steady_state(self, rr, p):
        rr = self._reset()
        self._apply(rr, p.get("variableValues"), p.get("parameterScanOptions"))
        value = rr.steadyState()
        ev = np.asarray(rr.getFullEigenValues()) if rr.getNumFloatingSpecies() else np.array([])
        ev = [[_num(z.real), _num(z.imag)] for z in np.atleast_1d(ev).astype(complex)]
        empty = {"rows": [], "columns": [], "values": []}
        mca = lambda f: _matrix(f()) if rr.getNumReactions() and rr.getNumFloatingSpecies() else empty
        # COPASI lists every species (floating, boundary, rule-defined) in its steady-state table
        species = list(rr.getFloatingSpeciesIds()) + list(rr.getBoundarySpeciesIds())
        conc = [(s, f"[{s}]") for s in species] + [(s, s) for s in self._rule_species(rr) if s not in species]
        return {
            "value": _num(value),
            "concentrations": [{"name": s, "value": _num(rr.getValue(k))} for s, k in conc],
            "eigenValues": ev,
            "jacobian": _matrix(rr.getFullJacobian()) if rr.getNumFloatingSpecies() else empty,
            "concentrationControl": mca(rr.getScaledConcentrationControlCoefficientMatrix),
            "fluxControl": mca(rr.getScaledFluxControlCoefficientMatrix),
            "elasticities": mca(rr.getScaledElasticityMatrix),
        }

    HANDLERS = {"loadModel": load_model, "timeCourse": time_course, "steadyState": steady_state}

    def handle(self, msg, ctx):
        if msg["type"] in self.HANDLERS:
            p = msg.get("payload") or {}
            with ctx.lock:  # the shared model is not thread-safe
                rr = self.model(msg.get("internalState"))
                if not (msg["type"] == "timeCourse" and p.get("stochastic")):
                    return self.HANDLERS[msg["type"]](self, rr, p)
                source = self.source
            # Gillespie replicates are private models: run them outside the shared lock so other requests proceed
            return self.time_course(None, p, ctx, source)
        if msg.get("internalState") is not None:
            with ctx.lock:
                self.model(msg["internalState"])
        fn = features.HANDLERS.get(msg["type"])
        if fn is None:
            raise KeyError(f"Unknown request type {msg['type']!r}")
        return fn(ctx, msg.get("payload") or {})


class Ctx:
    """What a feature handler gets: the socket's model, progress reporting, and cancellation."""

    def __init__(self, session, lock, send, task_id):
        self.session, self.lock, self._send, self.id = session, lock, send, task_id
        self.cancelled = False

    @property
    def source(self):
        return self.session.source

    def model(self):
        with self.lock:
            return self.session.model(None)

    def fresh_model(self):
        """A private RoadRunner for long jobs, so sliders and plots keep working meanwhile."""
        if self.session.source is None:
            raise RuntimeError("No model loaded.")
        return _loada(self.session.source)

    def progress(self, data):
        self._send({"id": self.id, "progress": data})


APP_CLOSED = ("The Hwacha app is not open. Open Hwacha.app (or run scripts/dev.sh and open the page) and try again.")


class Bridge:
    """App bridge (docs/CONTRACTS.md): callers send bridge.call, the server pushes it to the app socket that last sent
    bridge.hello, and resolves the call with the app's bridge.reply. All state lives on the event loop thread."""

    def __init__(self):
        self.apps, self.pending, self.next = [], {}, 0  # pending: callId -> (future, caller progress fn, app ws, key)

    @property
    def app(self):
        """The window that said hello last and is still open: closing a dev tab hands the AI back to the app window."""
        return self.apps[-1] if self.apps else None

    def hello(self, ws):
        if ws in self.apps:
            self.apps.remove(ws)
        self.apps.append(ws)

    async def call(self, msg, progress, key=None):
        p = msg.get("payload") or {}
        action = p.get("action")
        if not isinstance(action, str) or not action:
            raise ValueError("bridge.call needs payload.action")
        if self.app is None:
            raise RuntimeError(APP_CLOSED)
        timeout = min(max(float(p.get("timeoutSec") or 120), 0.1), 3600)
        self.next += 1
        cid, app, fut = self.next, self.app, asyncio.get_running_loop().create_future()
        self.pending[cid] = (fut, progress, app, key)
        try:
            await app.send(_dumps({"bridge": cid, "action": action, "args": p.get("args") or {}}))
            return await asyncio.wait_for(fut, timeout)
        except websockets.ConnectionClosed:
            raise RuntimeError(f"The Hwacha app closed while running {action}. {APP_CLOSED}")
        except TimeoutError:
            raise TimeoutError(
                f"The Hwacha app did not finish {action} within {timeout:g} s. "
                "The window may be hidden, minimized, or covered, or the screen may be locked. "
                "Unlock the screen if needed and bring Hwacha to the front."
            )
        finally:
            self.pending.pop(cid, None)

    def reply(self, p):
        fut = self.pending.get(p.get("call"), (None,))[0]
        if fut is None or fut.done():
            raise KeyError(f"No pending bridge call {p.get('call')!r} (it timed out or was already answered).")
        if p.get("ok"):
            fut.set_result(p.get("result"))
        else:
            fut.set_exception(RuntimeError(str(p.get("error") or "The app reported a failure without a message.")))
        return {"ok": True}

    async def progress(self, p):
        entry = self.pending.get(p.get("call"))
        if entry:  # awaited, not queued, so it reaches the caller before the reply that follows it
            await entry[1](p.get("progress"))
        return {"ok": True}

    async def cancel(self, key):
        """Caller cancelled its request `key` = (caller ws, request id): tell the app to abort that call."""
        for cid, (fut, _, app, k) in list(self.pending.items()):
            if k == key and not fut.done():
                try:
                    await app.send(_dumps({"bridge": cid, "cancel": True}))
                except websockets.ConnectionClosed:
                    pass  # closed() fails the call

    def closed(self, ws):
        if ws in self.apps:
            self.apps.remove(ws)
        for cid, (fut, _, app, _k) in list(self.pending.items()):
            if app is ws and not fut.done():
                fut.set_exception(RuntimeError(f"The Hwacha app closed (or reloaded) during call {cid}. {APP_CLOSED}"))


BRIDGE = Bridge()


async def serve_socket(ws):
    origin = ws.request.headers.get("Origin")
    if origin is not None and not ALLOWED_ORIGIN.fullmatch(origin):
        await ws.close(1008, "origin not allowed")
        return
    session, lock, tasks = Session(), __import__("threading").Lock(), {}
    loop = asyncio.get_running_loop()

    def send(obj):  # progress frames: drop one that cannot be encoded rather than kill the job
        try:
            frame = _dumps(obj)
        except (TypeError, ValueError) as e:
            print(f"nitro: dropped progress frame: {e}", file=sys.stderr)
            return
        asyncio.run_coroutine_threadsafe(ws.send(frame), loop)

    async def run(msg):
        ctx = tasks[msg["id"]] = Ctx(session, lock, send, msg["id"])
        try:
            # encode here so an unencodable result (unknown type, NaN) becomes an error, not a silent hang
            frame = _dumps({"id": msg["id"], "data": await asyncio.to_thread(session.handle, msg, ctx)})
        except Exception as e:  # report every engine failure to the UI; never fabricate a result
            frame = _dumps({"id": msg.get("id", -1), "errorMessage": f"{type(e).__name__}: {e}"})
        finally:
            tasks.pop(msg["id"], None)
        try:
            await ws.send(frame)
        except websockets.ConnectionClosed:
            pass  # the UI went away; nothing to report to

    async def bridge(msg):
        t, p = msg["type"], msg.get("payload") or {}
        try:
            if t == "bridge.hello":
                BRIDGE.hello(ws)
                data = {"ok": True}
            elif t == "bridge.call":
                data = await BRIDGE.call(msg, lambda prog: ws.send(_dumps({"id": msg.get("id"), "progress": prog})),
                                         (ws, msg.get("id")))
            elif t == "bridge.progress":
                data = await BRIDGE.progress(p)
            else:
                data = BRIDGE.reply(p)
            frame = _dumps({"id": msg.get("id"), "data": data})
        except Exception as e:  # bridge failures are messages, never a hang
            frame = _dumps({"id": msg.get("id"), "errorMessage": str(e) or type(e).__name__})
        try:
            await ws.send(frame)
        except websockets.ConnectionClosed:
            pass

    try:
        async for raw in ws:
            msg = json.loads(raw)
            if msg.get("type") in ("bridge.hello", "bridge.call", "bridge.reply", "bridge.progress"):
                asyncio.create_task(bridge(msg))
                continue
            if msg.get("type") == "cancel":
                if msg.get("id") in tasks:
                    tasks[msg["id"]].cancelled = True
                else:
                    asyncio.create_task(BRIDGE.cancel((ws, msg.get("id"))))
                continue
            asyncio.create_task(run(msg))
    finally:  # reload, tab close or crash: stop every job still running for this socket
        BRIDGE.closed(ws)
        for ctx in list(tasks.values()):
            ctx.cancelled = True


def _dumps(obj):
    """Strict JSON: NaN/Infinity raise instead of producing frames the browser's JSON.parse rejects."""
    return json.dumps(obj, default=_json_default, allow_nan=False)


def _json_default(o):
    if isinstance(o, np.ndarray):
        return o.tolist()
    if isinstance(o, np.generic):
        return o.item()
    raise TypeError(f"not JSON serializable: {type(o).__name__}")


async def main():
    async with websockets.serve(serve_socket, HOST, PORT, max_size=2**26):
        print(f"Hwacha engine on ws://{HOST}:{PORT}", flush=True)
        await asyncio.Future()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        sys.exit(0)
