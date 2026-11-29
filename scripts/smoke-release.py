"""Start the relocated desktop resources and check the engine and UI listeners."""
import argparse
from pathlib import Path
import os
import socket
import subprocess
import tempfile
import time
import urllib.request


def listening(port):
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=0.25):
            return True
    except OSError:
        return False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("resources", type=Path, help="directory containing python/, server/, and dist/")
    root = parser.parse_args().resources.resolve()
    python = root / "python" / ("python.exe" if os.name == "nt" else "bin/python3")
    if any(listening(port) for port in (47137, 47138)):
        raise SystemExit("Smoke test needs ports 47137 and 47138 to be free.")
    env = {**os.environ, "HWACHA_PORT": "47137"}
    with tempfile.TemporaryFile() as log:
        process = subprocess.Popen(
            [python, "-EsBu", "-X", "utf8", root / "server/launcher.py", "--dist", root / "dist", "--watch-parent"],
            stdout=log, stderr=subprocess.STDOUT, env=env,
        )
        try:
            deadline = time.monotonic() + 60
            while process.poll() is None and time.monotonic() < deadline:
                if listening(47137) and listening(47138):
                    with urllib.request.urlopen("http://127.0.0.1:47138/hwacha/", timeout=3) as response:
                        if response.status == 200 and response.read():
                            print("Engine listening on 47137 and /hwacha/ returned HTTP 200 on 47138.")
                            return
                        raise RuntimeError("The UI response was empty or unsuccessful.")
                time.sleep(0.2)
            raise RuntimeError(f"Bundled launcher failed to start (exit status: {process.poll()}).")
        except Exception:
            log.seek(0, os.SEEK_END)
            log.seek(max(0, log.tell() - 8000))
            print(log.read().decode("utf-8", errors="replace"), flush=True)
            raise
        finally:
            if process.poll() is None:
                process.kill()
            process.wait(timeout=10)


if __name__ == "__main__":
    main()
