"""Skill routing, failure fallback, and worker lifecycle. No hosted requests."""
import json
import os
import subprocess
import sys
import tempfile
import time
from contextlib import nullcontext
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
from features import ai, skill_router as router  # noqa: E402
from test_ai import Ctx  # noqa: E402

LAYLA = {"provider": "layla", "enabled": True, "auto": True}
JEV = {**LAYLA, "provider": "jev", "key": os.urandom(16).hex()}


def test_decisions():
    p = {"first": .99, "second": .91, "third": .85, "extra": .85, "hint": .5, "below": .4999}
    assert router.decide(p, cfg=LAYLA) == {
        "auto": [["first", .99], ["second", .91], ["third", .85]], "hint": [["extra", .85], ["hint", .5]]}
    assert router.decide({"edge": .85}, cfg={}) == {"auto": [], "hint": [["edge", .85]]}

    def post(url, body, headers, timeout):
        doc = json.loads(body)
        assert url == router.JEV_URL and timeout == 2
        assert headers["authorization"] == "Bearer " + JEV["key"]
        assert JEV["key"] not in body.decode()
        assert doc["state"] == {"request": "q" * 2000, "loaded": ["mca"], "recent": list(range(1, 7)),
                                "model": "has model", "step": 7}
        assert set(doc["questions"]) == {"pathway-modeling", "tellurium"}
        assert all(q["type"] == "noul" and q["instructions"] for q in doc["questions"].values())
        return 200, json.dumps({"answers": {name: {"noul": .85} for name in doc["questions"]}})

    outcome = router.route(JEV, "q" * 2001, ["mca"], range(7), True, 7, post=post)
    assert len(outcome["auto"]) == 2 and not outcome["hint"], outcome

    def test_post(_url, body, _headers, timeout):
        doc = json.loads(body)
        assert timeout == 10 and doc["state"]["request"] == "simulate this model for 100 seconds"
        return 200, json.dumps({"answers": {name: {"noul": .7} for name in doc["questions"]}})

    assert ai.router_test(Ctx(), {"router": {"provider": "jev"}})["error"] == "the Jev key is empty"
    assert router.test(JEV, post=test_post)["p"]["tellurium"] == .7


def test_failure_fallback():
    captured = []

    def cli(cmd, _cwd, _parse, _ctx, emit):
        captured.append(cmd)
        emit("same answer")
        return {"session": "unchanged"}

    class SSE(list):
        def close(self):
            pass

    def anthropic(req, **_):
        captured.append(json.loads(req.data))
        return SSE(['data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"same answer"}}'])

    def send(cfg, post=None):
        captured.clear()
        outcomes = []
        with tempfile.TemporaryDirectory() as folder, patch.object(ai, "_workdir", return_value=nullcontext(Path(folder))), \
                patch.object(ai, "find_cli", return_value="stub-claude"), patch.object(ai, "run_cli", cli), \
                patch.object(ai.urllib.request, "urlopen", anthropic), patch.object(router, "_post", post):
            for kind in ("claude-code", "anthropic-key"):
                ctx = Ctx()
                result = ai.chat(ctx, {"provider": kind, "router": cfg, "apiKey": os.urandom(16).hex(),
                                       "messages": [{"role": "user", "content": "build a model"}]})
                assert result["text"] == "same answer" and result["proposals"] == []
                assert ctx.events == [{"router": result["skills"]}, {"delta": "same answer"}]
                assert JEV["key"] not in json.dumps([result, ctx.events, captured])
                outcomes.append(result["skills"])
        return outcomes

    send(None)
    baseline = list(captured)

    def check(cfg, expected=None, post=None):
        outcomes = send(cfg, post)
        assert captured == baseline
        for r in outcomes:
            assert r["auto"] == r["hint"] == [], r
            if expected:
                assert expected in r["error"], r
            else:
                assert "error" not in r, r

    for status, data, error in [(401, "", "rejected"), (403, "", "rejected"), (500, "", "HTTP 500"),
                                (200, "not JSON", "invalid answers"), (200, "{}", "invalid answers")]:
        check(JEV, error, lambda *_: (status, data))

    def timeout(*_):
        raise TimeoutError(JEV["key"])  # even an exception containing credentials must be safe

    check(JEV, "timed out", timeout)
    check({"provider": "jev", "enabled": True})
    check({**JEV, "enabled": False})

    with tempfile.TemporaryDirectory() as home, patch.dict(os.environ, {"HWACHA_LAYLA": home}):
        assert len(router.layla_status()["missing"]) == 2
        check(LAYLA, "Layla is not set up")

    worker = router.Worker()
    call = worker.call
    try:
        for mode, error in [("crash", "worker"), ("hang", "timed out")]:
            with patch.object(router, "layla_status", return_value={"ready": True, "home": "unused"}), \
                    patch.object(router, "WORKER", worker), patch.object(worker, "call", side_effect=(
                        lambda _cmd, payload, _timeout: call([sys.executable, "-u", "-c", WORKER_SCRIPT],
                                                            {**payload, "mode": mode}, 0.5))):
                check(LAYLA, error)
    finally:
        worker.stop()


WORKER_SCRIPT = """
import json, os, sys, time
print('READY', file=sys.stderr, flush=True)
print('a harmless warning', file=sys.stderr, flush=True)
for line in sys.stdin:
    call = json.loads(line)
    if call.get('mode') == 'crash':
        os._exit(9)
    if call.get('mode') == 'hang':
        time.sleep(30)
    if call.get('mode') == 'closed_stdout':
        os.close(1)
        time.sleep(30)
    print(json.dumps({'id': call['id'], 'ok': True, 'result': os.getpid()}), flush=True)
"""


def test_worker():
    worker, cmd = router.Worker(), [sys.executable, "-u", "-c", WORKER_SCRIPT]
    try:
        first = worker.call(cmd, {}, 2)
        assert first["ok"] and worker.call(cmd, {}, 2)["result"] == first["result"]
        crash = worker.call(cmd, {"mode": "crash"}, 2)
        assert not crash["ok"] and "worker" in crash["error"], crash
        restarted = worker.call(cmd, {}, 2)
        assert restarted["ok"] and restarted["result"] != first["result"]

        start = time.monotonic()
        failed = worker.call(cmd, {"mode": "hang"}, .15)
        assert not failed["ok"] and "timed out" in failed["error"] and time.monotonic() - start < 2
        assert worker.proc is None
        assert worker.call(cmd, {}, 2)["ok"]
        closed = worker.call(cmd, {"mode": "closed_stdout"}, .5)
        assert not closed["ok"] and worker.proc is None
        start = time.monotonic()
        blocked = worker.call([sys.executable, "-c", "import time; time.sleep(30)"], {"body": "x" * 500_000}, .15)
        assert not blocked["ok"] and "timed out" in blocked["error"] and time.monotonic() - start < 2
        assert worker.call(cmd, {}, 2)["ok"]
    finally:
        proc = worker.proc
        worker.stop()
        assert proc is None or proc.poll() is not None


def test_worker_parent_exit():
    # Run the real worker entry point with a fake model import blocked during startup.
    with tempfile.TemporaryDirectory() as folder:
        fake = Path(folder) / "laya.py"
        fake.write_text("import time\nprint('starting', flush=True)\ntime.sleep(30)\n")
        command = [sys.executable, "-c", "import runpy, sys; sys.path.insert(0, sys.argv[1]); "
                   "runpy.run_path(sys.argv[2], run_name='__main__')", folder,
                   str(router.ASSISTANT / "layla_serve.py")]
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            try:
                import select
                assert select.select([proc.stdout], [], [], 2)[0]
                assert proc.stdout.readline() == b"starting\n"
                proc.stdin.close()
                assert proc.wait(timeout=2) == 0
            finally:
                if proc.poll() is None:
                    proc.kill()


def test_real_layla():
    """Optional smoke test with the installed checkpoint and a stubbed chat provider."""
    probabilities = {}
    predict = router.layla

    def capture(state, questions):
        probabilities.update(predict(state, questions))
        return probabilities

    def provider(_ctx, _payload, _kind, emit, text):
        indexes = [name for name, md in router.skills().items() if md in text]
        assert {"mca", "tellurium"}.issubset(indexes), (indexes, probabilities)
        print("Layla probabilities:", json.dumps(probabilities, sort_keys=True))
        print("Indexes present in the chat prompt:", ", ".join(indexes))
        emit("stubbed reply")
        return {}, None

    with patch.object(router, "layla", capture), patch.object(ai, "_provider_call", side_effect=provider):
        result = ai.chat(Ctx(), {"provider": "claude-code", "router": LAYLA,
                                "messages": [{"role": "user", "content": "What are the flux control "
                                              "coefficients for this model at steady state?"}]})
    assert result["text"] == "stubbed reply"
    print("Layla router result:", json.dumps(result["skills"]))
    process = router.WORKER.proc
    assert process is not None and process.poll() is None
    print(f"Layla worker PID before parent exit: {process.pid}", flush=True)


if __name__ == "__main__":
    test_decisions()
    test_failure_fallback()
    test_worker()
    test_worker_parent_exit()
    print("test_skill_router: all passed")
    if "--real-layla" in sys.argv:
        test_real_layla()
