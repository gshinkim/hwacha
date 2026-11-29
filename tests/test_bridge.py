"""App bridge end to end: engine subprocess + fake app socket + MCP server over stdio. Run: python3 tests/test_bridge.py"""
import json, os, pathlib, queue, socket, subprocess, sys, tempfile, threading, time
from websockets.sync.client import connect

ROOT = pathlib.Path(__file__).resolve().parent.parent
with socket.socket() as s:  # free port, so a running app on 47137 is never what gets tested
    s.bind(("127.0.0.1", 0)); PORT = s.getsockname()[1]
env = {**os.environ, "HWACHA_PORT": str(PORT)}

mcp = subprocess.Popen([sys.executable, str(ROOT / "server/mcp_server.py"), "--root", tempfile.mkdtemp()], env=env,
                       stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1)
lines, notes, engine, cancels = queue.Queue(), [], None, queue.Queue()
threading.Thread(target=lambda: [lines.put(l) for l in mcp.stdout], daemon=True).start()


def rpc(i, method, params=None):
    mcp.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params or {}}) + "\n")
    mcp.stdin.flush()
    while True:
        m = json.loads(lines.get(timeout=60))
        if m.get("method"):
            notes.append(m); continue
        assert m["id"] == i and "result" in m, m
        return m["result"]


def tool(i, name, args=None, ok=True, token=None):
    r = rpc(i, "tools/call", {"name": name, "arguments": args or {}, **({"_meta": {"progressToken": token}} if token else {})})
    assert r["isError"] is (not ok), r
    return r.get("structuredContent") or r["content"][0]["text"]


def fake_app(ready):
    """Registers like src/nitro/bridge/ and answers pushes the way the real app would."""
    with connect(f"ws://127.0.0.1:{PORT}") as ws:
        answer(ws, ready)


def answer(ws, ready):
    ws.send(json.dumps({"type": "bridge.hello", "id": 1, "payload": {"client": "hwacha-app", "version": 1}}))
    assert json.loads(ws.recv())["data"] == {"ok": True}
    ready.set()
    n = 100
    for raw in ws:
        m = json.loads(raw)
        if "bridge" not in m:
            continue  # {"ok":true} acks of our replies
        if m.get("cancel"):
            cancels.put(m["bridge"]); continue
        cid, action, args = m["bridge"], m["action"], m["args"]
        n += 1
        if action == "projects.create":
            ws.send(json.dumps({"type": "bridge.progress", "id": n, "payload": {"call": cid, "progress": {"step": "opening"}}}))
            reply = {"call": cid, "ok": True, "result": {"id": "p1", "name": args["name"]}}
        elif action == "model.set":
            reply = {"call": cid, "ok": False, "error": "Antimony error at line 1"}
        elif action in ("sim.timeCourse", "scripts.run"):
            continue  # never answers -> caller timeout
        elif action == "calibrate.run":
            ws.close(); return  # app window closes mid-call
        else:
            reply = {"call": cid, "ok": True, "result": {"action": action, "args": args}}
        ws.send(json.dumps({"type": "bridge.reply", "id": n, "payload": reply}))


try:
    rpc(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}})
    names = {t["name"]: t for t in rpc(2, "tools/list")["tools"]}
    for n in ["app_status", "app_projects_create", "app_projects_delete", "app_sim_time_course", "app_calibrate_run",
              "app_export", "simulate", "load_model"]:
        assert n in names, n
    assert names["app_projects_delete"]["inputSchema"]["required"] == ["id", "confirm"]
    assert "does not show in the Hwacha app window" in names["simulate"]["description"]
    assert "File > New" in names["app_projects_create"]["description"]

    assert "open Hwacha.app" in tool(3, "app_status", ok=False)  # engine not running at all
    assert tool(4, "simulate", ok=False)  # headless tools still answer (no model loaded -> clear error, no crash)

    engine = subprocess.Popen([sys.executable, str(ROOT / "server/nitro_server.py")], env=env,
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    assert "Hwacha engine on" in engine.stdout.readline()
    assert "The Hwacha app is not open" in tool(5, "app_status", ok=False)  # engine up, no app registered

    ready = threading.Event()
    threading.Thread(target=fake_app, args=(ready,), daemon=True).start()
    assert ready.wait(10)
    assert tool(6, "app_status") == {"action": "app.status", "args": {}}
    assert tool(7, "app_projects_create", {"name": "Glycolysis"}, token="tok") == {"id": "p1", "name": "Glycolysis"}
    assert any(m["params"]["progressToken"] == "tok" and "opening" in m["params"]["message"] for m in notes), notes
    assert "Antimony error at line 1" in tool(8, "app_model_set", {"antimony": "x"}, ok=False)
    assert "confirm:true" in tool(9, "app_projects_delete", {"id": "p1"}, ok=False)  # refused before reaching the app
    assert tool(10, "app_projects_delete", {"id": "p1", "confirm": True})["args"] == {"id": "p1", "confirm": True}
    # every irreversible removal is refused before it reaches the app unless confirm:true; reversible ones pass through
    for name, args in [("app_scripts_delete", {"name": "a.py"}), ("app_calibrate_data", {"id": "exp1", "remove": True})]:
        assert "confirm:true" in tool(20, name, args, ok=False), name
        assert tool(21, name, {**args, "confirm": True})["args"] == {**args, "confirm": True}, name
    assert tool(22, "app_calibrate_data", {"id": "exp1", "mapping": {"S1_obs": None}})["action"] == "calibrate.data"
    for name, action in [("app_projects_close", "projects.close"), ("app_model_undo", "model.undo"),
                         ("app_sliders_reset", "sliders.reset"), ("app_pathway_discard", "pathway.discard"),
                         ("app_scripts_proposal", "scripts.proposal"), ("app_calibrate_export", "calibrate.export")]:
        assert tool(23, name)["action"] == action, name
    assert set(names["app_calibrate_data"]["inputSchema"]["properties"]) >= {"id", "mapping", "conditions", "remove", "confirm",
                                                                         "exclude", "missing", "undo", "rename"}
    assert "reset" in names["app_calibrate_parameters"]["inputSchema"]["properties"]

    t0 = time.time()
    err = tool(11, "app_sim_time_course", {"end": 10, "timeoutSec": 1}, ok=False)
    assert "sim.timeCourse" in err and "1 s" in err and time.time() - t0 < 10, err

    # concurrent calls: two in flight on one MCP server, answered independently
    for i in (12, 13):
        mcp.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": "tools/call",
                                    "params": {"name": "app_examples_load", "arguments": {"name": f"ex{i}"}}}) + "\n")
    mcp.stdin.flush()
    got = {}
    while len(got) < 2:
        m = json.loads(lines.get(timeout=30))
        if "id" in m:
            got[m["id"]] = m["result"]["structuredContent"]["args"]["name"]
    assert got == {12: "ex12", 13: "ex13"}, got

    # notifications/cancelled reaches the app as {"bridge": callId, "cancel": true}
    mcp.stdin.write(json.dumps({"jsonrpc": "2.0", "id": 16, "method": "tools/call",
                                "params": {"name": "app_scripts_run", "arguments": {"code": "1"}}}) + "\n")
    mcp.stdin.flush()
    time.sleep(0.5)
    rpc_note = {"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 16}}
    mcp.stdin.write(json.dumps(rpc_note) + "\n"); mcp.stdin.flush()
    assert isinstance(cancels.get(timeout=10), int)
    m = json.loads(lines.get(timeout=10))
    assert m["id"] == 16 and m["result"]["isError"] and "Cancelled" in m["result"]["content"][0]["text"], m

    # a second window (dev tab) says hello last, then closes: the AI falls back to the app window, not "not open"
    with connect(f"ws://127.0.0.1:{PORT}") as tab:
        tab.send(json.dumps({"type": "bridge.hello", "id": 1, "payload": {"client": "hwacha-app", "version": 1}}))
        assert json.loads(tab.recv())["data"] == {"ok": True}
    time.sleep(0.3)
    assert tool(17, "app_status") == {"action": "app.status", "args": {}}

    err = tool(14, "app_calibrate_run", {"preset": "Quick"}, ok=False)
    assert "closed" in err and "Open Hwacha.app" in err, err
    assert "The Hwacha app is not open" in tool(15, "app_status", ok=False)  # registration dropped on close
    print("test_bridge: ok")
finally:
    mcp.stdin.close(); mcp.wait(10)
    if engine:
        engine.terminate(); engine.wait(10)
