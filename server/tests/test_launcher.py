"""Launcher static server: base path, MIME types (.wasm/.mjs), SPA fallback, 404s. python3 server/tests/test_launcher.py"""
import os, sys, tempfile, threading, urllib.error, urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
import launcher

d = tempfile.mkdtemp()
for name, body in {"index.html": "<html>ok</html>", "a.wasm": "\0asm", "w.mjs": "export{}", "m.ant": "S1->S2;"}.items():
    open(os.path.join(d, name), "w").write(body)
httpd = launcher.make_http(d, 0)
port = httpd.server_address[1]
threading.Thread(target=httpd.serve_forever, daemon=True).start()


def get(path):
    try:
        r = urllib.request.urlopen(f"http://127.0.0.1:{port}{path}")
        return r.status, r.headers["Content-Type"], r.read(), r.url
    except urllib.error.HTTPError as e:
        return e.code, None, b"", None


assert get("/WebIridium/a.wasm")[1] == "application/wasm"
assert get("/WebIridium/w.mjs")[1] == "text/javascript"
assert get("/WebIridium/m.ant")[2] == b"S1->S2;"
s, _, body, url = get("/")  # redirect to base
assert s == 200 and body == b"<html>ok</html>" and url.endswith("/WebIridium/"), url
assert get("/WebIridium/some/route")[2] == b"<html>ok</html>"  # SPA fallback
assert get("/WebIridium/missing.js")[0] == 404
assert b"root:" not in get("/WebIridium/../../../../etc/passwd")[2]  # no path traversal
httpd.shutdown()
print("test_launcher OK")
