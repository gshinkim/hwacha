"""Hwacha launcher: one process serving the built UI and the engine.

  http://127.0.0.1:47138/hwacha/      -> hwacha/dist (static, SPA fallback)
  ws://127.0.0.1:47137               -> nitro_server.main()

Usage: python3 server/launcher.py [--dist DIR] [--http-port 47138]
The desktop app spawns this and kills it on quit.
If the parent process dies (app crash), the launcher exits too.
"""
import argparse
import asyncio
import functools
import mimetypes
import os
import socket
import sys
import threading
import time
from datetime import datetime
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
BASE = "/hwacha"  # vite.config.ts `base`

for ext, mime in {".wasm": "application/wasm", ".mjs": "text/javascript", ".js": "text/javascript",
                  ".ant": "text/plain", ".webmanifest": "application/manifest+json", ".svg": "image/svg+xml"}.items():
    mimetypes.add_type(mime, ext)


class Handler(SimpleHTTPRequestHandler):
    extensions_map = {**SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm",
                      ".mjs": "text/javascript", ".js": "text/javascript", ".ant": "text/plain"}

    def translate_path(self, path):
        p = path.split("?", 1)[0].split("#", 1)[0]
        if p == BASE or p.startswith(BASE + "/"):
            p = p[len(BASE):] or "/"
        full = super().translate_path(p)
        # SPA fallback: unknown extension-less route -> index.html
        if not os.path.exists(full) and not os.path.splitext(p)[1]:
            full = os.path.join(self.directory, "index.html")
        return full

    def do_GET(self):
        if self.path in ("/", ""):
            self.send_response(302)
            self.send_header("Location", BASE + "/")
            self.end_headers()
            return
        super().do_GET()

    def end_headers(self):
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()

    def log_message(self, *a):  # quiet; engine logs matter more
        pass


def make_http(dist, port):
    return ThreadingHTTPServer(("127.0.0.1", port), functools.partial(Handler, directory=dist))


def _watch_parent(ppid):
    if sys.platform == "win32":
        import _winapi

        # Windows keeps returning the original PID when the parent has exited.
        # An open process handle stays tied to the original process if its PID is reused.
        try:
            parent = _winapi.OpenProcess(_winapi.SYNCHRONIZE, False, ppid)
        except OSError:
            os._exit(0)
        try:
            _winapi.WaitForSingleObject(parent, _winapi.INFINITE)
        finally:
            _winapi.CloseHandle(parent)
    else:
        # The launcher may already have been reparented to init or launchd.
        while ppid != 1 and os.getppid() == ppid:
            time.sleep(1)
    os._exit(0)


def _startup_log(message):
    print(f"{datetime.now().astimezone().isoformat(timespec='milliseconds')} launcher: {message}", flush=True)


def _engine_port_status(port):
    with socket.socket() as s:
        s.settimeout(1)
        return s.connect_ex(("127.0.0.1", port))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dist", default=os.path.join(HERE, "..", "hwacha", "dist"))
    ap.add_argument("--http-port", type=int, default=47138)
    ap.add_argument("--watch-parent", action="store_true", help="exit when the spawning process dies")
    a = ap.parse_args()
    dist = os.path.abspath(a.dist)
    if not os.path.isfile(os.path.join(dist, "index.html")):
        sys.exit(f"launcher: no built UI at {dist} (run: cd hwacha && npx vite build)")
    if a.watch_parent:
        threading.Thread(target=_watch_parent, args=(os.getppid(),), daemon=True).start()
    httpd = make_http(dist, a.http_port)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    print(f"Hwacha UI on http://127.0.0.1:{a.http_port}{BASE}/ (from {dist})", flush=True)
    try:
        port = int(os.environ.get("HWACHA_PORT", 47137))  # same override as nitro_server
        _startup_log(f"checking engine port {port} (pid {os.getpid()}, parent {os.getppid()})")
        status = _engine_port_status(port)
        if status == 0:  # e.g. scripts/dev.sh already started one; reuse it while it listens
            _startup_log(f"engine already listening on ws://127.0.0.1:{port}, serving UI only")
            while status == 0:
                time.sleep(1)
                status = _engine_port_status(port)
        _startup_log(f"engine port {port} probe returned {status} ({os.strerror(status)}), importing nitro_server")
        import nitro_server  # heavy import (tellurium_nitro) after the UI is already up
        _startup_log(f"nitro_server imported, starting engine on port {port}")
        asyncio.run(nitro_server.main())
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
