"""Iridium Nitro engine server.

Speaks WebIridium's RoadRunner-server protocol (src/features/simulation/RoadrunnerServerSimulator.ts)
over WebSocket on 127.0.0.1:47137, with Tellurium Nitro as the engine.

  request : {"type": "loadModel"|"timeCourse"|"steadyState", "id": n, "internalState": <antimony>|absent, "payload": {...}}
  response: {"id": n, "data": {...}}  or  {"id": n, "errorMessage": "..."}
  progress: {"id": n, "progress": {...}}   (zero or more, before the response; ignored by WebIridium's pool)
  cancel  : {"type": "cancel", "id": n}     sets ctx.cancelled for task n

Feature modules in server/features/*.py each export HANDLERS = {"<area>.<verb>": fn(ctx, payload)}.
fn runs in a worker thread; ctx.model() is this socket's model, ctx.fresh_model() a private copy for long jobs.

`internalState` is only sent when it changed for this socket, so the last model is kept per connection.
Run: python3 server/nitro_server.py
"""
import asyncio
import os
import json
import math
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import numpy as np
import tellurium_nitro as te
import websockets

import features

HOST, PORT = "127.0.0.1", 47137


def _num(x):
    x = float(x)
    return x if math.isfinite(x) else None  # JSON has no NaN/Inf; the UI shows a gap


def _matrix(m):
    """NamedArray / ndarray -> {rows, columns, values} as WebIridium's SteadyStateResponseItem."""
    rows = list(getattr(m, "rownames", []) or [])
    cols = list(getattr(m, "colnames", []) or [])
    a = np.atleast_2d(np.asarray(m, dtype=float)) if np.size(m) else np.zeros((len(rows), len(cols)))
    return {"rows": rows, "columns": cols, "values": [[_num(v) for v in r] for r in a]}


class Session:
    """One model per socket; rebuilt only when the Antimony text changes."""

    def __init__(self):
        self.source = None
        self.rr = None

    def model(self, source):
        if source is not None and source != self.source:
            self.rr = te.loada(source)
            self.source = source
        if self.rr is None:
            raise RuntimeError("No model loaded.")
        return self.rr

    @staticmethod
    def _apply(rr, values, scan):
        """variableValues keys are setNames: 'init([S1])' or a parameter id (see loadModel)."""
        items = dict(values or {})
        if scan:
            items[scan["varyingParameter"]] = scan["varyingParameterValue"]
        for name, v in items.items():
            rr.setValue(name, float(v))

    def load_model(self, rr, _payload):
        return {
            "floatingSpecies": {s: float(rr.getValue(f"[{s}]")) for s in rr.getFloatingSpeciesIds()},
            "boundarySpecies": {s: float(rr.getValue(f"[{s}]")) for s in rr.getBoundarySpeciesIds()},
            "reactions": list(rr.getReactionIds()),
            "parameters": {p: float(rr.getValue(p)) for p in rr.getGlobalParameterIds()},
        }

    def time_course(self, rr, p):
        if p.get("resetInitialConditions", True):
            rr.resetAll()
        self._apply(rr, p.get("variableValues"), p.get("parameterScanOptions"))
        sel = ["time"] + [s for s in p["selectionList"] if s != "time"]
        # Bare species ids mean concentrations in Iridium; "S1'" is a rate of change, both valid selectors.
        rr.timeCourseSelections = [f"[{s}]" if s in rr.getFloatingSpeciesIds() or s in rr.getBoundarySpeciesIds() else s for s in sel]
        res = rr.simulate(float(p["startTime"]), float(p["endTime"]), int(p["numberOfPoints"]))
        return {"type": "timeCourse", "columnNames": sel, "rows": [[_num(v) for v in r] for r in np.asarray(res)]}

    def steady_state(self, rr, p):
        rr.resetAll()
        self._apply(rr, p.get("variableValues"), p.get("parameterScanOptions"))
        value = rr.steadyState()
        ev = np.asarray(rr.getFullEigenValues()) if rr.getNumFloatingSpecies() else np.array([])
        ev = [[_num(z.real), _num(z.imag)] for z in np.atleast_1d(ev).astype(complex)]
        mca = lambda f: _matrix(f()) if rr.getNumReactions() else {"rows": [], "columns": [], "values": []}
        return {
            "value": _num(value),
            "concentrations": [{"name": s, "value": _num(rr.getValue(f"[{s}]"))} for s in rr.getFloatingSpeciesIds()],
            "eigenValues": ev,
            "jacobian": _matrix(rr.getFullJacobian()),
            "concentrationControl": mca(rr.getScaledConcentrationControlCoefficientMatrix),
            "fluxControl": mca(rr.getScaledFluxControlCoefficientMatrix),
            "elasticities": mca(rr.getScaledElasticityMatrix),
        }

    HANDLERS = {"loadModel": load_model, "timeCourse": time_course, "steadyState": steady_state}

    def handle(self, msg, ctx):
        if msg["type"] in self.HANDLERS:
            with ctx.lock:  # the shared model is not thread-safe
                rr = self.model(msg.get("internalState"))
                return self.HANDLERS[msg["type"]](self, rr, msg.get("payload") or {})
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
        return te.loada(self.session.source)

    def progress(self, data):
        self._send({"id": self.id, "progress": data})


async def serve_socket(ws):
    session, lock, tasks = Session(), __import__("threading").Lock(), {}
    loop = asyncio.get_running_loop()
    send = lambda obj: asyncio.run_coroutine_threadsafe(ws.send(json.dumps(obj, default=_json_default)), loop)

    async def run(msg):
        ctx = tasks[msg["id"]] = Ctx(session, lock, send, msg["id"])
        try:
            out = {"id": msg["id"], "data": await asyncio.to_thread(session.handle, msg, ctx)}
        except Exception as e:  # report every engine failure to the UI; never fabricate a result
            out = {"id": msg.get("id", -1), "errorMessage": f"{type(e).__name__}: {e}"}
        finally:
            tasks.pop(msg["id"], None)
        await ws.send(json.dumps(out, default=_json_default))

    async for raw in ws:
        msg = json.loads(raw)
        if msg.get("type") == "cancel":
            if msg.get("id") in tasks:
                tasks[msg["id"]].cancelled = True
            continue
        asyncio.create_task(run(msg))


def _json_default(o):
    if isinstance(o, np.ndarray):
        return o.tolist()
    if isinstance(o, np.generic):
        return o.item()
    raise TypeError(f"not JSON serializable: {type(o).__name__}")


async def main():
    async with websockets.serve(serve_socket, HOST, PORT, max_size=2**26):
        print(f"Iridium Nitro engine on ws://{HOST}:{PORT}", flush=True)
        await asyncio.Future()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        sys.exit(0)
