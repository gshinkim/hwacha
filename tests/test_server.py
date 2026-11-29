"""End-to-end check of server/nitro_server.py over its WebSocket protocol. Run: python3 tests/test_server.py"""
import asyncio, json, math, sys, pathlib
import websockets
ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "server"))
import nitro_server
ANT = "J1: X0 -> S1; k1*X0; J2: S1 -> ; k2*S1; k1 = 0.5; k2 = 0.2; X0 = 10; S1 = 0; const X0"
# compartment != 1, assignment rules (parameter + species), a rate rule and an event
RULES = """compartment C = 2; species S1 in C, S2 in C, S3 in C
J1: S1 -> S2; k1*S1; J2: S2 -> ; k2*S2
k1 = 0.5; k2 = 0.3; S1 = 10; S2 = 0
A := S1 + S2; S3 := 2*S1; p' = 0.1; p = 1
E1: at time > 5: k1 = 0.01"""
SSA = "J1: S1 -> S2; k1*S1; k1 = 0.1; S1 = 40; S2 = 0"


def tc(sel, **kw):
    return {"startTime": 0, "endTime": 50, "numberOfPoints": 51, "resetInitialConditions": True,
            "selectionList": sel, "variableValues": {}, **kw}


async def main():
    # in-process server on a free port, so a running app on 47137 is never what gets tested
    async with websockets.serve(nitro_server.serve_socket, "127.0.0.1", 0) as srv, \
            websockets.connect(f"ws://127.0.0.1:{srv.sockets[0].getsockname()[1]}") as ws:
        async def call(i, t, payload, state=None, ok=True):
            await ws.send(json.dumps({"type": t, "id": i, "internalState": state, "payload": payload}))
            r = json.loads(await ws.recv()); assert r["id"] == i, r
            if not ok:
                assert "errorMessage" in r, r; return r["errorMessage"]
            assert "errorMessage" not in r, r["errorMessage"]; return r["data"]

        # --- basic chain: categories, sliders, scans, steady state ---
        m = await call(1, "loadModel", None, ANT)
        assert m["parameters"] == {"k1": 0.5, "k2": 0.2} and m["floatingSpecies"] == {"S1": 0.0}, m
        assert m["boundarySpecies"] == {"X0": 10.0} and m["reactions"] == ["J1", "J2"], m
        r = await call(2, "timeCourse", tc(["time", "S1", "X0", "J2", "S1'", "k1"]))
        last = r["rows"][-1]; assert r["columnNames"] == ["time", "S1", "X0", "J2", "S1'", "k1"]
        assert abs(last[1] - 25 * (1 - math.exp(-10))) < 1e-3, last  # S1(t) = 25(1 - e^{-0.2t})
        assert last[2] == 10 and abs(last[3] - 0.2 * last[1]) < 1e-9 and last[5] == 0.5, last
        assert abs(last[4] - (5 - 0.2 * last[1])) < 1e-6, last  # S1' = J1 - J2
        r = await call(3, "timeCourse", tc(["S1"], variableValues={"k2": 0.5}))
        assert abs(r["rows"][-1][1] - 10) < 1e-3, r["rows"][-1]  # slider k2 = 0.5 -> S1 -> 10
        r = await call(4, "timeCourse", tc(["S1"], variableValues={"init([X0])": 4}))
        assert abs(r["rows"][-1][1] - 10 * (1 - math.exp(-10))) < 1e-3, r["rows"][-1]  # boundary slider
        r = await call(5, "timeCourse", tc(["S1"], parameterScanOptions={"varyingParameter": "init([S1])", "varyingParameterValue": 25}))
        assert abs(r["rows"][0][1] - 25) < 1e-9, r["rows"][0]
        # time-course scan over k2, as runParameterScanAtom fires them (all at once, results by id)
        ids = list(range(100, 105))
        for i, k in zip(ids, [0.1, 0.2, 0.3, 0.4, 0.5]):
            await ws.send(json.dumps({"type": "timeCourse", "id": i, "payload": tc(["S1"], endTime=200, numberOfPoints=11,
                                      parameterScanOptions={"varyingParameter": "k2", "varyingParameterValue": k})}))
        got = {}
        for _ in ids:
            x = json.loads(await ws.recv()); got[x["id"]] = x["data"]["rows"][-1][1]
        assert all(abs(got[i] - 5 / k) < 1e-2 for i, k in zip(ids, [0.1, 0.2, 0.3, 0.4, 0.5])), got
        # reset off continues from the last state (Iridium "Reset initial conditions" unchecked)
        a = await call(6, "timeCourse", tc(["S1"], endTime=5, numberOfPoints=6))
        b = await call(7, "timeCourse", tc(["S1"], endTime=5, numberOfPoints=6, resetInitialConditions=False))
        assert abs(b["rows"][0][1] - a["rows"][-1][1]) < 1e-9, (a, b)

        ss = await call(8, "steadyState", {"variableValues": {}})
        assert [c["name"] for c in ss["concentrations"]] == ["S1", "X0"], ss["concentrations"]
        assert abs(ss["concentrations"][0]["value"] - 25) < 1e-6, ss
        fcc = ss["fluxControl"]; j = fcc["rows"].index("J2"); c = fcc["columns"].index("J1")
        assert abs(fcc["values"][j][c] - 1) < 1e-4, fcc  # J1 controls all flux in this chain
        assert abs(ss["eigenValues"][0][0] + 0.2) < 1e-6, ss["eigenValues"]
        assert ss["jacobian"] == {"rows": ["S1"], "columns": ["S1"], "values": [[-0.2]]}, ss["jacobian"]
        ccc = ss["concentrationControl"]; assert ccc["rows"] == ["S1"] and ccc["columns"] == ["J1", "J2"], ccc
        assert abs(ccc["values"][0][0] - 1) < 1e-4 and abs(ccc["values"][0][1] + 1) < 1e-4, ccc
        el = ss["elasticities"]; assert el["rows"] == ["J1", "J2"] and el["columns"] == ["S1"], el
        assert abs(el["values"][1][0] - 1) < 1e-6, el  # J2 = k2*S1 is first order in S1
        # steady-state scan point + slider
        ss = await call(9, "steadyState", {"variableValues": {"k1": 1.0}, "parameterScanOptions": {"varyingParameter": "k2", "varyingParameterValue": 0.5}})
        assert abs(ss["concentrations"][0]["value"] - 20) < 1e-6, ss["concentrations"]

        # --- rules, events, compartment != 1 ---
        m = await call(10, "loadModel", None, RULES)
        assert set(m["parameters"]) == {"k1", "k2", "p"} and m["rateRules"] == ["p"], m
        assert m["assignmentRules"] == ["A"] and m["ruleSpecies"] == ["S3"], m
        r = await call(11, "timeCourse", tc(["time", "S1", "S1'", "S3", "A", "p", "J1"], endTime=10, numberOfPoints=11))
        t, s1, ds1, s3, a_, p_, j1 = r["rows"][-1]
        s1_exact = 10 * math.exp(-0.25 * 5) * math.exp(-0.005 * 5)  # event at t=5 drops k1 to 0.01
        assert abs(s1 - s1_exact) < 1e-3, (s1, s1_exact)
        assert abs(ds1 + 0.01 * s1 / 2) < 1e-6, ds1  # concentration rate, like COPASI's S1.Rate
        assert abs(s3 - 2 * s1) < 1e-9 and abs(p_ - 2) < 1e-6 and abs(j1 - 0.01 * s1) < 1e-9, r["rows"][-1]
        err = await call(12, "timeCourse", tc(["S1"], variableValues={"A": 1}), ok=False)
        assert "assignment rule" in err, err

        # --- stochastic (Gillespie) ---
        sto = lambda n, seed=1, **kw: tc(["time", "S1", "S2", "J1"], endTime=40, numberOfPoints=9, stochastic={"seed": seed, "replicates": n}, **kw)
        g1 = await call(13, "timeCourse", sto(1), SSA)
        g1b = await call(14, "timeCourse", sto(1))
        assert g1["rows"] == g1b["rows"], "same seed must reproduce"
        assert g1["columnNames"] == ["time", "S1", "S2", "J1"] and g1["rows"][0][1:3] == [40, 0], g1
        assert all(float(v).is_integer() and r_[1] + r_[2] == 40 for r_ in g1["rows"] for v in r_[1:3]), g1["rows"]
        assert g1["rows"] != (await call(15, "timeCourse", sto(1, seed=2)))["rows"], "other seed, other path"
        g = await call(16, "timeCourse", sto(200))
        assert g["columnNames"] == ["time", "S1", "S2", "J1", "S1 + sd", "S2 + sd", "S1 - sd", "S2 - sd"], g["columnNames"]
        for row in g["rows"]:
            ode = 40 * math.exp(-0.1 * row[0]); sd = row[4] - row[1]
            assert abs(row[1] - ode) < 4 * math.sqrt(40 * 0.25 / 200) + 1e-9, (row, ode)  # mean ~ ODE (linear model)
            assert abs(sd - math.sqrt(40 * math.exp(-0.1 * row[0]) * (1 - math.exp(-0.1 * row[0])))) < 1.0, row  # binomial sd
            assert abs(row[6] - (row[1] - sd)) < 1e-9, row
        await call(17, "timeCourse", sto(2, resetInitialConditions=False), ok=False)
        await call(18, "timeCourse", sto(0), ok=False)

        assert (await call(19, "core.ping", {"x": 1}))["echo"] == {"x": 1}
        assert (await call(20, "model.info", None, ANT))["reactions"] == ["J1", "J2"]
        await call(21, "timeCourse", {}, "this is not antimony ->", ok=False)
    print("server OK")

asyncio.run(main())
