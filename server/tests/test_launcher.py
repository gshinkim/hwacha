"""Launcher startup and static server checks. Run: python3 server/tests/test_launcher.py"""
import errno
import os, sys, tempfile, threading, urllib.error, urllib.request
from pathlib import Path
from unittest.mock import Mock, call, patch

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
import launcher

def test_engine_reuse_falls_back():
    port = 12345
    engine = Mock()
    with tempfile.TemporaryDirectory() as dist:
        Path(dist, "index.html").touch()
        with (
            patch.object(sys, "argv", ["launcher.py", "--dist", dist, "--http-port", "0"]),
            patch.dict(os.environ, HWACHA_PORT=str(port)),
            patch.dict(sys.modules, nitro_server=engine),
            patch.object(launcher, "make_http"),
            patch("socket.socket") as socket,
            patch("threading.Event.wait", side_effect=AssertionError("Waiting indefinitely on a borrowed engine")),
            patch("threading.Thread"),
            patch("time.sleep") as sleep,
            patch("asyncio.run") as run,
        ):
            probe = socket.return_value.__enter__.return_value
            probe.connect_ex.side_effect = [0, 0, errno.ECONNREFUSED]
            launcher.main()
            assert probe.connect_ex.call_args_list == [call(("127.0.0.1", port))] * 3
            assert sleep.call_args_list == [call(1), call(1)]
            engine.main.assert_called_once_with()
            run.assert_called_once_with(engine.main.return_value)
    print("test_engine_reuse_falls_back OK")


def test_watch_parent_already_exited():
    with (
        patch.object(launcher.os, "getppid", return_value=1),
        patch.object(launcher.os, "_exit") as exit_process,
        patch.object(launcher.time, "sleep", side_effect=AssertionError("Waiting on launchd")),
    ):
        launcher._watch_parent(os.getppid())
    exit_process.assert_called_once_with(0)
    print("test_watch_parent_already_exited OK")


def test_static_server():
    with tempfile.TemporaryDirectory() as dist:
        for name, body in {"index.html": "<html>ok</html>", "a.wasm": "\0asm", "w.mjs": "export{}", "m.ant": "S1->S2;"}.items():
            Path(dist, name).write_text(body)
        with launcher.make_http(dist, 0) as httpd:
            port = httpd.server_address[1]
            threading.Thread(target=httpd.serve_forever, daemon=True).start()

            def get(path):
                try:
                    with urllib.request.urlopen(f"http://127.0.0.1:{port}{path}") as r:
                        return r.status, r.headers["Content-Type"], r.read(), r.url
                except urllib.error.HTTPError as e:
                    return e.code, None, b"", None

            try:
                assert get("/hwacha/a.wasm")[1] == "application/wasm"
                assert get("/hwacha/w.mjs")[1] == "text/javascript"
                assert get("/hwacha/m.ant")[2] == b"S1->S2;"
                s, _, body, url = get("/")  # redirect to base
                assert s == 200 and body == b"<html>ok</html>" and url.endswith("/hwacha/"), url
                assert get("/hwacha/some/route")[2] == b"<html>ok</html>"  # SPA fallback
                assert get("/hwacha/missing.js")[0] == 404
                assert b"root:" not in get("/hwacha/../../../../etc/passwd")[2]  # no path traversal
            finally:
                httpd.shutdown()


if __name__ == "__main__":
    test_engine_reuse_falls_back()
    test_watch_parent_already_exited()
    test_static_server()
    print("test_launcher OK")
