"""Hwacha launcher: one process serving the built UI and the engine.

  http://127.0.0.1:47138/WebIridium/  -> hwacha/dist (static, SPA fallback)
  ws://127.0.0.1:47137               -> nitro_server.main()

Usage: python3 server/launcher.py [--dist DIR] [--http-port 47138]
The macOS app (packaging/macos/main.swift) spawns this and kills it on quit.
If the parent process dies (app crash), the launcher exits too.
"""
import argparse
import asyncio
import functools
import mimetypes
import os
import sys
import threading
import time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
BASE = "/WebIridium"  # vite.config.ts `base`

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
    while True:
        if os.getppid() != ppid:
            os._exit(0)
        time.sleep(1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dist", default=os.path.join(HERE, "..", "hwacha", "dist"))
    ap.add_argument("--http-port", type=int, default=47138)
    ap.add_argument("--watch-parent", action="store_true", help="exit when the spawning process dies")
    a = ap.parse_args()
    dist = os.path.abspath(a.dist)
    if not os.path.isfile(os.path.join(dist, "index.html")):
        sys.exit(f"launcher: no built UI at {dist} (run: cd hwacha && npx vite build)")
    httpd = make_http(dist, a.http_port)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    print(f"Hwacha UI on http://127.0.0.1:{a.http_port}{BASE}/ (from {dist})", flush=True)
    if a.watch_parent:
        threading.Thread(target=_watch_parent, args=(os.getppid(),), daemon=True).start()
    import socket
    with socket.socket() as s:
        engine_running = s.connect_ex(("127.0.0.1", 47137)) == 0
    try:
        if engine_running:  # e.g. scripts/dev.sh already started one; reuse it
            print("engine already listening on ws://127.0.0.1:47137; serving UI only", flush=True)
            threading.Event().wait()
        import nitro_server  # heavy import (tellurium_nitro) after the UI is already up
        asyncio.run(nitro_server.main())
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
