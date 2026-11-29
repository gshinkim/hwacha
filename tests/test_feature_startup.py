"""Check that registry import and validation listing never probe the external tool directory."""
import asyncio
import importlib._bootstrap_external as importlib_fs
import json
import os
from pathlib import Path
import sys
import tempfile
from unittest.mock import patch


async def blocked_run(started):
    # Exercise the engine's real request dispatch in memory, including its handler thread.
    from types import SimpleNamespace

    from nitro_server import serve_socket

    replies = []
    finished = asyncio.Event()

    class Socket:
        request = SimpleNamespace(headers={})

        async def __aiter__(self):
            yield json.dumps({"type": "val.chronocell.run", "id": 1})
            while not started.exists() and not finished.is_set():
                await asyncio.sleep(0.01)
            yield json.dumps({"type": "core.ping", "id": 2})
            await finished.wait()

        async def send(self, frame):
            replies.append(json.loads(frame))
            if len(replies) == 2:
                finished.set()

    await asyncio.wait_for(serve_socket(Socket()), timeout=5)
    assert started.exists(), "The worker did not reach the simulated blocked import"
    assert [r["id"] for r in replies] == [2, 1], replies
    assert replies[0]["data"]["echo"] == {}, replies[0]
    return replies[1]["data"]


def main():
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "server"))
    with tempfile.TemporaryDirectory() as tmp:
        davidson = Path(tmp) / "davidson"
        davidson.mkdir()

        def under_davidson(path):
            if not isinstance(path, (str, bytes, os.PathLike)):
                return False
            name = os.path.abspath(os.fsdecode(path))
            return name == str(davidson) or name.startswith(str(davidson) + os.sep)

        touched = []
        checking = True

        def reject(path):
            if checking and under_davidson(path):
                touched.append(path)
                raise AssertionError(f"External tool path probed at startup: {path}")

        def audit(event, args):
            if event in {"open", "os.listdir", "os.scandir"}:
                reject(args[0])

        def guarded(stat):
            def check(path, *args, **kwargs):
                reject(path)
                return stat(path, *args, **kwargs)
            return check

        sys.addaudithook(audit)
        with patch.dict(os.environ, {"HWACHA_DAVIDSON": str(davidson)}):
            with patch.object(os, "stat", guarded(os.stat)), \
                    patch.object(importlib_fs, "_path_stat", guarded(importlib_fs._path_stat)):
                import features

                tools = features.HANDLERS["val.tools"](None, {})["tools"]
                chrono = next(t for t in tools if t["id"] == "chronocell")
                assert (chrono["name"], chrono["status"], chrono["inputs"]) == (
                    "ChronoCell", "prototype", ["model", "data"]
                ), chrono
                assert not touched, f"External tool path probed at startup: {touched}"
                assert not any(under_davidson(p) for p in sys.path), sys.path
            checking = False

            from features import val_chronocell

            class Ctx:
                cancelled = False

            davidson.rmdir()
            missing = val_chronocell.run(Ctx(), {})
            assert missing["verdict"] == "error", missing
            assert "ModuleNotFoundError" in missing["summary"] and str(davidson) in missing["summary"], missing

            package = davidson / "chronocell/packages/core/src/chronocell_core"
            package.mkdir(parents=True)
            started = package / "started"
            (package / "__init__.py").write_text(
                "import os\nimport time\nfrom pathlib import Path\n"
                "os.write(1, b'partial diagnostic')\n"
                f"Path({str(started)!r}).touch()\n"
                "time.sleep(7)\n",
                encoding="utf-8",
            )
            with patch.object(val_chronocell, "IMPORT_TIMEOUT", 2.0):
                blocked = asyncio.run(blocked_run(started))
            assert blocked["verdict"] == "error", blocked
            assert "macOS may be asking for permission" in blocked["summary"], blocked
            assert str(davidson) in blocked["summary"], blocked

    print("feature startup and ChronoCell timeout OK")


if __name__ == "__main__":
    main()
