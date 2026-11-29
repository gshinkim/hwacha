"""End-to-end check of server/mcp_server.py over stdio. Run: python3 tests/test_mcp.py"""
import json, pathlib, re, subprocess, sys, tempfile, threading, queue
ROOT = pathlib.Path(__file__).resolve().parent.parent
ANT = "J1: X0 -> S1; k1*X0; J2: S1 -> ; k2*S1; k1 = 0.5; k2 = 0.2; X0 = 10; S1 = 0; const X0"

tmp = pathlib.Path(tempfile.mkdtemp())
(tmp / "data.csv").write_text("time,S1\n0,0\n5,15.8\n10,21.6\n")
p = subprocess.Popen([sys.executable, str(ROOT / "server/mcp_server.py"), "--root", str(tmp)],
                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1)
lines = queue.Queue()
threading.Thread(target=lambda: [lines.put(l) for l in p.stdout], daemon=True).start()
notes = []


def rpc(i, method, params=None, err=False):
    p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params or {}}) + "\n")
    p.stdin.flush()
    while True:
        m = json.loads(lines.get(timeout=120))
        if m.get("method"):
            notes.append(m); continue
        assert m["id"] == i and m["jsonrpc"] == "2.0", m
        assert ("error" in m) is err, m
        return m["error"] if err else m["result"]


def tool(i, name, args=None, ok=True, token=None):
    r = rpc(i, "tools/call", {"name": name, "arguments": args or {}, **({"_meta": {"progressToken": token}} if token else {})})
    assert r["isError"] is (not ok), r
    return r.get("structuredContent") or r["content"][0]["text"]


try:
    init = rpc(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}})
    assert init["protocolVersion"] == "2025-06-18" and "tools" in init["capabilities"], init
    p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
    assert rpc(2, "ping") == {}
    names = {t["name"]: t for t in rpc(3, "tools/list")["tools"]}
    for n in ["load_model", "simulate", "steady_state", "mca", "parameter_scan", "import_dataset", "calib_parse_data", "model_info", "core_ping"]:
        assert n in names, n
    assert not any(n.startswith(("script_", "ai_")) for n in names), "shell-like tools must not be exposed"
    assert all(t["inputSchema"]["type"] == "object" for t in names.values())
    for t in names.values():  # a required argument the schema does not define makes the tool uncallable
        s = t["inputSchema"]
        assert set(s.get("required", [])) <= set(s.get("properties", {})), t["name"]
        assert t["description"] and len(t["name"]) <= 64, t["name"]
    # the docs tables list exactly the catalogue's actions (server/app_actions.json)
    actions = set(json.loads((ROOT / "server/app_actions.json").read_text())["actions"])
    mcp_doc = set(re.findall(r"^\| `(app_\w+)` \|", (ROOT / "docs/MCP.md").read_text(), re.M))
    assert mcp_doc == {n for n in names if n.startswith("app_")}, mcp_doc ^ {n for n in names if n.startswith("app_")}
    bridge = (ROOT / "docs/CONTRACTS.md").read_text().split("## App bridge", 1)[1]
    contract_doc = {a.strip() for row in re.findall(r"^\| ([a-zA-Z.][^|]*?) \|", bridge, re.M) if row != "action"
                    for a in row.split(" / ")}
    assert contract_doc == actions, contract_doc ^ actions

    assert tool(4, "load_model", {"antimony": ANT})["parameters"] == {"k1": 0.5, "k2": 0.2}
    sim = tool(5, "simulate", {"end": 50, "points": 51, "selections": ["time", "S1"]})
    assert sim["columnNames"] == ["time", "S1"] and abs(sim["rows"][-1][1] - 25 * (1 - 2.718281828 ** -10)) < 1e-3, sim["rows"][-1]
    ss = tool(6, "steady_state")
    assert abs(ss["concentrations"][0]["value"] - 25) < 1e-6, ss
    mca = tool(7, "mca")["fluxControl"]
    assert abs(mca["values"][mca["rows"].index("J2")][mca["columns"].index("J1")] - 1) < 1e-4, mca
    scan = tool(8, "parameter_scan", {"parameter": "k2", "values": [0.2, 0.5]}, token="scan")
    assert [round(r["concentrations"]["S1"], 6) for r in scan["results"]] == [25, 10], scan
    assert any(n["method"] == "notifications/progress" and n["params"]["progressToken"] == "scan" for n in notes), notes

    ds = tool(9, "import_dataset", {"path": "data.csv"})  # calibration tool backed by calib.parseData
    assert "S1" in json.dumps(ds["columns"]) and ds["mapping"]["mappings"], ds
    assert "outside" in tool(10, "import_dataset", {"path": "../../etc/hosts"}, ok=False)

    # a result too big for one stdout line is an error result, not a line that makes the client drop the server
    big = tool(18, "simulate", {"end": 50, "points": 100000, "selections": ["time"] + ["S1"] * 10}, ok=False)
    assert "MB" in big and "fewer" in big, big
    assert rpc(19, "ping") == {}

    prop = tool(11,"propose_parameter_update", {"parameters": {"k1": 0.75}})
    assert "k1 = 0.75" in prop["antimony"] and "written" not in prop and not (tmp / "model_proposed.ant").exists()
    assert tool(12, "get_model")["antimony"] == ANT  # proposals never change the loaded model
    tool(13, "propose_parameter_update", {"parameters": {"k1": 0.75}, "write": True})
    assert (tmp / "model_proposed.ant").exists()

    if "run_local_fit" in names:  # present once the calibration engine (calib.fit) is registered
        prob = {"experiments": [{"id": "e", "conditions": {}, "time": [0, 5, 10],
                                 "observables": {"S1": {"expr": "S1", "values": [0, 15.8, 21.6], "sd": None}}}],
                "parameters": [{"id": "k2", "value": 0.5, "lower": 1e-3, "upper": 10, "scale": "log10", "fit": True}],
                "objective": "sse"}
        fit = tool(14, "run_local_fit", {"problem": prob}, token="fit")
        assert fit["status"] in ("converged", "maxiter"), fit
        assert tool(15, "get_fit_results")["fit_id"] == fit["fit_id"]
        print("fit k2 =", fit["parameters"][0]["estimate"])
    assert rpc(16, "tools/call", {"name": "nope"}, err=True)["code"] == -32602
    assert rpc(17, "initialize", {"protocolVersion": "2099-01-01"})["protocolVersion"] == "2025-06-18"
finally:
    p.stdin.close(); p.wait(timeout=10)
print("mcp OK")
