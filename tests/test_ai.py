"""ai.* checks with fake CLIs on PATH and a local fake SSE server. No real paid API is called.
Run: python3 tests/test_ai.py [--no-loopback]"""
import http.server
import json
import os
import stat
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
from features import ai  # noqa: E402

ANT = "model m\n  S1 -> S2; k1*S1\n  S1 = 10; k1 = 0.1\nend\n"
NEW = "model m\n  S1 -> S2; k1*S1\n  S1 = 10; k1 = 0.2\nend\n"


class Ctx:
    def __init__(self, source=ANT):
        self.source, self.cancelled, self.events = source, False, []

    def progress(self, d):
        self.events.append(d)


FAKE = r'''#!/usr/bin/env python3
import json, os, sys, time
args = sys.argv[1:]
open(os.path.join(os.getcwd(), "args.json"), "w").write(json.dumps(args))
mode = os.environ.get("FAKE_MODE", "ok")
p = lambda o: (print(json.dumps(o)), sys.stdout.flush())
if os.path.basename(sys.argv[0]) == "codex":
    p({"type": "thread.started", "thread_id": "th-1"})
    p({"type": "item.completed", "item": {"type": "agent_message", "text": "codex says hi"}})
    sys.exit(0)
p({"type": "system", "subtype": "init"})
for t in ["Here ", "is ", "a model:\n```antimony\n", open("model.ant").read().replace("0.1", "0.3"), "```\n"]:
    p({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": t}}})
if mode == "slow":
    time.sleep(30)
if mode == "edit":
    s = open("model.ant").read(); open("model.ant", "w").write(s.replace("0.1", "0.2"))
if mode == "error":
    p({"type": "result", "is_error": True, "result": "boom"}); sys.exit(1)
p({"type": "result", "session_id": "sess-9", "result": "Here is a model"})
'''


def install_fakes():
    bindir = Path(tempfile.mkdtemp())
    for name in ("claude", "codex"):
        f = bindir / name
        f.write_text(FAKE)
        f.chmod(f.stat().st_mode | stat.S_IEXEC)
    os.environ["PATH"] = f"{bindir}{os.pathsep}{os.environ['PATH']}"
    return bindir


def test_proposals():
    t = "a\n```antimony\nmodel x\nend\n```\nb\n```python\nprint(1)\n```\n```ant\nmodel x\nend\n```\n```Antimony\nS1=2\n```"
    ps = ai.extract_proposals(t)
    assert [p["content"] for p in ps] == ["model x\nend\n", "S1=2\n"], ps
    assert ai.extract_proposals("no code") == []


def test_detection(bindir):
    assert ai.find_cli("claude") == str(bindir / "claude")
    r = ai.providers(Ctx(), {"scanLocal": False})
    by = {p["id"]: p for p in r["providers"]}
    assert set(by) == {"claude-code", "codex", "anthropic-key", "openai-key", "local"}
    assert by["claude-code"]["available"] and by["codex"]["available"] and r["default"] == "claude-code"
    assert not by["anthropic-key"]["available"]
    assert ai.providers(Ctx(), {"scanLocal": False, "apiKey": "x"})["providers"][2]["available"]
    assert ai.find_cli("definitely-not-a-cli-xyz") is None


def test_claude_stream():
    os.environ["FAKE_MODE"] = "ok"
    ctx = Ctx()
    r = ai.chat(ctx, {"provider": "claude-code", "conversationId": "t1",
                      "messages": [{"role": "user", "content": "hi"}, {"role": "assistant", "content": "yo"},
                                   {"role": "user", "content": "raise k1"}],
                      "context": {"calibration": {"cost": 1.5}}})
    assert r["provider"] == "claude-code" and r["session"] == "sess-9", r
    assert r["text"].startswith("Here is a model:") and "Here is a modelHere" not in r["text"]
    assert [e["delta"] for e in ctx.events if "delta" in e][:2] == ["Here ", "is "]
    assert len(r["proposals"]) == 1 and "k1 = 0.3" in r["proposals"][0]["content"]
    d = Path(tempfile.gettempdir()) / "hwacha-ai" / "t1"
    args = json.loads((d / "args.json").read_text())
    assert args[args.index("--tools") + 1] == "Read,Glob,Grep", args  # read-only by default
    assert "earlier conversation" in args[args.index("-p") + 1].lower()
    assert '"cost": 1.5' in (d / "CONTEXT.md").read_text()
    assert (d / "model.ant").read_text() == ANT


def test_claude_edit_becomes_proposal():
    os.environ["FAKE_MODE"] = "edit"
    r = ai.chat(Ctx(), {"provider": "claude-code", "allowEdits": True, "messages": [{"role": "user", "content": "x"}]})
    assert r["proposals"][0] == {"kind": "antimony", "content": NEW, "source": "model.ant"}, r["proposals"]


def test_claude_error():
    os.environ["FAKE_MODE"] = "error"
    try:
        ai.chat(Ctx(), {"provider": "claude-code", "messages": [{"role": "user", "content": "x"}]})
    except RuntimeError as e:
        assert "boom" in str(e)
    else:
        raise AssertionError("error not raised")


def test_cancel():
    os.environ["FAKE_MODE"] = "slow"
    ctx = Ctx()
    threading.Timer(1.0, lambda: setattr(ctx, "cancelled", True)).start()
    t0 = time.time()
    r = ai.chat(ctx, {"provider": "claude-code", "messages": [{"role": "user", "content": "x"}]})
    assert r.get("cancelled") and time.time() - t0 < 5, (r, time.time() - t0)
    assert r["text"].startswith("Here is")


def test_codex():
    r = ai.chat(Ctx(), {"provider": "codex", "messages": [{"role": "user", "content": "x"}]})
    assert r["text"].strip() == "codex says hi" and r["session"] == "th-1", r


def test_anthropic_sse_and_openai_local():
    seen = {}

    class H(http.server.BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def do_GET(self):  # /v1/models for local detection
            b = json.dumps({"data": [{"id": "tiny"}]}).encode()
            self.send_response(200); self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(b))); self.end_headers(); self.wfile.write(b)

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["content-length"])))
            seen[self.path] = ({k.lower(): v for k, v in self.headers.items()}, body)
            self.send_response(200); self.send_header("content-type", "text/event-stream"); self.end_headers()
            if self.path.endswith("/messages"):
                evs = [{"type": "message_start"},
                       {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "ok "}},
                       {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "done"}},
                       {"type": "message_stop"}]
                for e in evs:
                    self.wfile.write(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n".encode())
            else:
                for t in ["lo", "cal"]:
                    c = {"id": "1", "object": "chat.completion.chunk", "created": 0, "model": "tiny",
                         "choices": [{"index": 0, "delta": {"content": t}, "finish_reason": None}]}
                    self.wfile.write(f"data: {json.dumps(c)}\n\n".encode())
                self.wfile.write(b"data: [DONE]\n\n")

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    port = srv.server_address[1]
    ctx = Ctx()
    ai.chat_anthropic(ctx, {"apiKey": "sk-test", "messages": [{"role": "user", "content": "q"}]},
                      lambda t: ctx.events.append(t), url=f"http://127.0.0.1:{port}/v1/messages")
    assert ctx.events == ["ok ", "done"], ctx.events
    hdr, body = seen["/v1/messages"]
    assert hdr["x-api-key"] == "sk-test" and body["model"] == "claude-sonnet-5-5" and body["stream"]
    assert "Never invent numbers" in body["system"] and "k1 = 0.1" in body["system"]

    assert ai.scan_local([(port, "Test")])[0]["models"] == ["tiny"]
    r = ai.chat(Ctx(), {"provider": "local", "baseUrl": f"http://127.0.0.1:{port}/v1", "model": "tiny",
                        "messages": [{"role": "user", "content": "q"}]})
    assert r["text"] == "local" and r["provider"] == "local", r
    srv.shutdown()


def test_router_turns():
    os.environ["FAKE_MODE"] = "ok"
    credential = os.urandom(16).hex()
    payload = {
        "router": {"enabled": True, "provider": "jev", "key": credential, "auto": True},
        "messages": [{"role": "user", "content": "first question"}, {"role": "assistant", "content": "prior reply"},
                     {"role": "user", "content": "analyse flux control"}],
        "session": "previous-session", "loadedSkills": ["pathway-modeling"],
    }
    seen_states = []

    def post(_url, data, headers, _timeout):
        body = json.loads(data)
        assert headers["authorization"] == "Bearer " + credential
        assert credential not in data.decode() and ANT not in data.decode()
        seen_states.append(body["state"])
        return 200, json.dumps({"answers": {
            name: {"noul": .9 if name == "mca" else .6} for name in body["questions"]}})

    class SSE(list):
        def close(self):
            pass

    def fake_anthropic(request, timeout):
        nonlocal api_body
        api_body = json.loads(request.data)
        return SSE(['data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"answer"}}'])

    api_body = None
    with patch.object(ai.skill_router, "_post", post), patch.object(ai.urllib.request, "urlopen", fake_anthropic):
        cli, codex, api = Ctx(), Ctx(), Ctx()
        result_cli = ai.chat(cli, {**payload, "provider": "claude-code", "conversationId": "test-router-claude"})
        result_codex = ai.chat(codex, {**payload, "provider": "codex", "conversationId": "test-router-codex"})
        result_api = ai.chat(api, {**payload, "provider": "anthropic-key", "apiKey": os.urandom(16).hex()})

    assert [state["loaded"] for state in seen_states] == [["pathway-modeling"], ["pathway-modeling"], []]
    assert seen_states[0]["recent"] == ["user", "assistant"]
    for ctx, result in [(cli, result_cli), (codex, result_codex), (api, result_api)]:
        assert ctx.events[0] == {"router": result["skills"]}
        assert result["skills"]["auto"] == [["mca", .9]]
        assert credential not in json.dumps([ctx.events, result])
    workdir = Path(tempfile.gettempdir()) / "hwacha-ai"
    args = json.loads((workdir / "test-router-claude/args.json").read_text())
    codex_args = json.loads((workdir / "test-router-codex/args.json").read_text())
    assert args[args.index("--add-dir") + 1] == str(ai.skill_router.SKILLS)
    assert args[args.index("--resume") + 1] == "previous-session"
    assert codex_args[:-1] == ["exec", "--json", "--skip-git-repo-check", "--sandbox", "read-only",
                               "resume", "previous-session"]
    index = (ai.skill_router.SKILLS / "mca/SKILL.md").read_text()
    for system, prompt in [(args[args.index("--append-system-prompt") + 1], args[args.index("-p") + 1]),
                           tuple(codex_args[-1].rsplit("\n\n---\n\n", 1)),
                           (api_body["system"], api_body["messages"][-1]["content"])]:
        assert system.startswith("# Model scientist") and "A loaded index is not a used Skill" in system
        assert index in prompt and "analyse flux control" in prompt and "tellurium (0.60)" in prompt
        assert credential not in system + prompt
    assert credential not in json.dumps([args, codex_args, api_body])
    assert api_body["messages"][0]["content"] == "first question"
    assert "You cannot open files" in api_body["system"]
    runtime = ai.HANDLERS["ai.skills"](Ctx(), {})
    assert runtime["agent"].startswith("# Model scientist")
    assert {s["name"] for s in runtime["skills"]} == {"mca", "pathway-modeling", "tellurium"}


def test_max_effort():
    payload = {"provider": "claude-code", "session": "previous", "conversationId": "original", "allowEdits": True,
               "messages": [{"role": "user", "content": "explain the controls"}]}
    ordinary = Ctx()
    with patch.object(ai, "_provider_call", return_value=({"session": "ordinary"}, None)) as provider:
        assert ai.chat(ordinary, payload)["session"] == "ordinary"
        assert provider.call_count == 1 and provider.call_args.args[1]["session"] == "previous"
        assert not any("phase" in e for e in ordinary.events)

    def run(replies, status, *, evidence=None, cancel_at=None):
        ctx, phases = Ctx(), []
        queue = list(replies)
        key = os.urandom(16).hex()

        def provider(_ctx, p, _kind, emit, _skill_text):
            assert "session" not in p
            text = ai._api_history(p, "")[-1]["content"]
            assert "explain the controls" in text and key not in json.dumps(p)
            if queue:
                phase, reply = queue.pop(0)
                assert f"Max Effort stage: {phase}" in text and "fields and types" in text
                assert "allowEdits" not in p
                assert "conversationId" not in p
                phases.append(phase)
                if reply is None:
                    raise ai.NoAssistantReply("no stage reply")
                emit("Draft with fenced JSON\n```json\n" + (reply if isinstance(reply, str) else json.dumps(reply)) + "\n```")
                if cancel_at == phase:
                    ctx.cancelled = True
            else:
                assert p["allowEdits"] is True
                assert p["conversationId"] == "original"
                assert json.loads(text.rsplit("\n\n", 1)[-1])["status"] == status
                phases.append("Final answer")
                emit("final answer")
            return {"session": "fresh"}, None

        with patch.object(ai, "_provider_call", side_effect=provider), patch.object(ai.skill_router, "_post", return_value=(401, "")):
            result = ai.chat(ctx, {**payload, "maxEffort": True,
                                   "router": {"provider": "jev", "enabled": True, "key": key},
                                   "context": {"validation": evidence} if evidence is not None else {}})
        assert key not in json.dumps([ctx.events, result])
        assert not queue and [e["phase"] for e in ctx.events if "phase" in e] == phases
        assert [e["delta"] for e in ctx.events if "delta" in e] == ([] if cancel_at else ["final answer"])
        assert bool(result.get("cancelled")) == bool(cancel_at)
        assert result["text"] == ("" if cancel_at else "final answer")

    concept = [("MCA frame", {"needs_numbers": False}), ("Tellurium plan", {}), ("MCA interpret", {})]
    run([*concept, ("Tellurium audit", {"ok": True})], "FRAMED")
    run([*concept, ("Tellurium audit", {"ok": "true"})], "AUDIT_FAILED")
    run([*concept, ("Tellurium audit", None)], "AUDIT_FAILED")
    run([*concept, ("Tellurium audit", '[{"ok":true}]')], "AUDIT_FAILED")
    run([*concept, ("Tellurium audit", "[" * 2000 + "]" * 2000)], "AUDIT_FAILED")
    run([("MCA frame", {"missing_from_user": ["target flux"]})], "UNDERSPECIFIED")
    run([("MCA frame", {}), ("Tellurium plan", {}),
         ("Execute", {"ran": True, "results": "invented", "script": "print(rr.steadyState())"}),
         ("Diagnose", {})], "UNVALIDATED")
    run([("MCA frame", {}), ("Tellurium plan", {}),
         ("Execute", {"ran": True, "results": '"coefficient": 0.6'}),
         ("Diagnose", {})], "UNVALIDATED", evidence={"coefficient": 0.5})
    execute = ("Execute", {"ran": True, "results": '"coefficient": 0.5'})
    run([("MCA frame", {}), ("Tellurium plan", {}), execute, ("Diagnose", {})],
        "UNVALIDATED", evidence={"coefficient": 0.59})
    failed = ("MCA validate", {"verdict": "fail"})
    repair = ("Diagnose", {"repairable": True, "fix": "recheck baseline"})
    run([("MCA frame", {}), ("Tellurium plan", {}), execute, failed, repair, execute, failed, repair, execute,
         ("MCA validate", {"verdict": "pass"}), ("MCA interpret", {}), ("Tellurium audit", {"ok": True})],
        "VALIDATED", evidence={"coefficient": 0.5})
    run([("MCA frame", {})], None, cancel_at="MCA frame")


def test_cancel_during_blocking_calls():
    payload = {"provider": "anthropic-key", "apiKey": os.urandom(16).hex(),
               "messages": [{"role": "user", "content": "question"}], "maxEffort": True}
    for phase in ("jev", "layla", "stage"):
        ctx, entered, release, ended = Ctx(), threading.Event(), threading.Event(), threading.Event()

        def block(*_args, **_kwargs):
            entered.set()
            try:
                assert release.wait(5)
                return {}
            finally:
                ended.set()

        cfg = {"provider": phase, "enabled": True, "key": os.urandom(16).hex()}
        with patch.object(ai.skill_router, "_post", block), patch.object(ai.skill_router, "layla", block), \
                patch.object(ai.urllib.request, "urlopen", side_effect=block if phase == "stage" else AssertionError), \
                ThreadPoolExecutor() as pool:
            task = pool.submit(ai.chat, ctx, {**payload, "router": cfg})
            try:
                assert entered.wait(2)
                ctx.cancelled = True
                result = task.result(timeout=1)
                assert result["cancelled"] and not result["text"]
                phases = [e["phase"] for e in ctx.events if "phase" in e]
                assert phases == (["MCA frame"] if phase == "stage" else [])
            finally:
                release.set()
                assert ended.wait(2)


def test_workflow_instruction_survives_history_limit():
    message = {"role": "user", "content": "U" * ai.CONTEXT_LIMIT}
    instruction = "\n\nWorkflow result:\n" + json.dumps({"status": "UNVALIDATED", "detail": "J" * ai.CONTEXT_LIMIT})
    history = ai._api_history({"messages": [message], "_instruction": instruction}, "")
    assert history[-1]["content"] == message["content"] + instruction


def test_fresh_cli_workdir_cleanup():
    for fail in (False, True):
        def run(_cmd, cwd, _parse, _ctx, _emit):
            nonlocal directory
            directory = Path(cwd)
            assert (directory / "model.ant").read_text() == ANT
            if fail:
                raise ai.NoAssistantReply("empty reply")
            return {}

        directory = None
        with patch.object(ai, "run_cli", side_effect=run):
            try:
                ai.chat_cli(Ctx(), {"messages": [{"role": "user", "content": "question"}]}, "claude-code", None)
            except ai.NoAssistantReply:
                assert fail
        assert directory is not None and not directory.exists()


def test_openai_compatible_turns():
    class Stream(list):
        def close(self):
            pass

    def create(**kwargs):
        messages = kwargs["messages"]
        assert messages[0]["role"] == "system" and messages[0]["content"].startswith("# Model scientist")
        assert "You cannot open files" in messages[0]["content"] and ANT.strip() in messages[0]["content"]
        assert messages[-1]["content"].startswith("question\n\n[router]")
        assert (ai.skill_router.SKILLS / "tellurium/SKILL.md").read_text() in messages[-1]["content"]
        return Stream([SimpleNamespace(choices=[SimpleNamespace(delta=SimpleNamespace(content="response"))])])

    client = SimpleNamespace(chat=SimpleNamespace(completions=SimpleNamespace(create=create)))
    with patch("openai.OpenAI", return_value=client), patch.object(ai.skill_router, "layla", return_value={"tellurium": .9}):
        for kind in ("openai-key", "local"):
            result = ai.chat(Ctx(), {"provider": kind, "model": "stub", "baseUrl": "http://127.0.0.1:1/v1",
                                    "apiKey": os.urandom(16).hex() if kind == "openai-key" else None,
                                    "messages": [{"role": "user", "content": "question"}],
                                    "router": {"provider": "layla", "enabled": True, "auto": True}})
            assert result["text"] == "response" and result["skills"]["auto"] == [["tellurium", .9]]


if __name__ == "__main__":
    bindir = install_fakes()
    test_proposals()
    test_detection(bindir)
    test_claude_stream()
    test_claude_edit_becomes_proposal()
    test_claude_error()
    test_cancel()
    test_codex()
    test_router_turns()
    test_max_effort()
    test_cancel_during_blocking_calls()
    test_workflow_instruction_survives_history_limit()
    test_fresh_cli_workdir_cleanup()
    test_openai_compatible_turns()
    print("test_ai: CLI, mocked API, routing, and Max Effort checks passed", flush=True)
    if "--no-loopback" in sys.argv:
        print("test_ai: skipped the loopback transport check (--no-loopback)")
    else:
        test_anthropic_sse_and_openai_local()
    print("test_ai: all passed")
