"""ai.* checks with fake CLIs on PATH and a local fake SSE server. No real paid API is called.
Run: python3 tests/test_ai.py"""
import http.server
import json
import os
import stat
import sys
import tempfile
import threading
import time
from pathlib import Path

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
    assert [e["delta"] for e in ctx.events][:2] == ["Here ", "is "]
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


if __name__ == "__main__":
    bindir = install_fakes()
    test_proposals()
    test_detection(bindir)
    test_claude_stream()
    test_claude_edit_becomes_proposal()
    test_claude_error()
    test_cancel()
    test_codex()
    test_anthropic_sse_and_openai_local()
    print("test_ai: all passed")
