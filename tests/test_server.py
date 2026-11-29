"""End-to-end check of server/nitro_server.py over its WebSocket protocol. Run: python3 tests/test_server.py"""
import asyncio, json, subprocess, sys, time, pathlib
import websockets
ROOT = pathlib.Path(__file__).resolve().parent.parent
ANT = "J1: X0 -> S1; k1*X0; J2: S1 -> ; k2*S1; k1 = 0.5; k2 = 0.2; X0 = 10; S1 = 0; const X0"

async def main():
    async with websockets.connect("ws://127.0.0.1:47137") as ws:
        async def call(i, t, payload, state=None):
            await ws.send(json.dumps({"type": t, "id": i, "internalState": state, "payload": payload}))
            r = json.loads(await ws.recv()); assert r["id"] == i, r
            assert "errorMessage" not in r, r["errorMessage"]; return r["data"]
        m = await call(1, "loadModel", None, ANT)
        assert m["parameters"] == {"k1": 0.5, "k2": 0.2} and m["floatingSpecies"] == {"S1": 0.0}, m
        tc = await call(2, "timeCourse", {"startTime": 0, "endTime": 50, "numberOfPoints": 51, "resetInitialConditions": True,
                                          "selectionList": ["time", "S1", "J2", "S1'"], "variableValues": {}})
        last = tc["rows"][-1]; assert tc["columnNames"] == ["time", "S1", "J2", "S1'"]
        assert abs(last[1] - 25 * (1 - 2.718281828 ** -10)) < 1e-3, last  # S1(t) = 25(1 - e^{-0.2t})
        tc2 = await call(3, "timeCourse", {"startTime": 0, "endTime": 50, "numberOfPoints": 51, "resetInitialConditions": True,
                                           "selectionList": ["S1"], "variableValues": {"k2": 0.5}})
        assert abs(tc2["rows"][-1][1] - 10) < 1e-3, tc2["rows"][-1]  # slider value k2 = 0.5 -> S1 -> 10
        sc = await call(4, "timeCourse", {"startTime": 0, "endTime": 50, "numberOfPoints": 51, "resetInitialConditions": True,
                                          "selectionList": ["S1"], "variableValues": {}, "parameterScanOptions": {"varyingParameter": "init([S1])", "varyingParameterValue": 25}})
        assert abs(sc["rows"][0][1] - 25) < 1e-9, sc["rows"][0]
        ss = await call(5, "steadyState", {"variableValues": {}})
        assert abs(ss["concentrations"][0]["value"] - 25) < 1e-6, ss
        fcc = ss["fluxControl"]; j = fcc["rows"].index("J2"); c = fcc["columns"].index("J1")
        assert abs(fcc["values"][j][c] - 1) < 1e-4, fcc  # J1 controls all flux in this chain
        assert abs(ss["eigenValues"][0][0] + 0.2) < 1e-6, ss["eigenValues"]
        assert (await call(7, "core.ping", {"x": 1}))["echo"] == {"x": 1}
        assert (await call(8, "model.info", None))["reactions"] == ["J1", "J2"]
        await ws.send(json.dumps({"type": "timeCourse", "id": 6, "internalState": "this is not antimony ->", "payload": {}}))
        assert "errorMessage" in json.loads(await ws.recv())
    print("server OK")

p = subprocess.Popen([sys.executable, str(ROOT / "server/nitro_server.py")])
try:
    time.sleep(1.5); asyncio.run(main())
finally:
    p.terminate()
