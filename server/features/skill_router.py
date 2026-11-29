"""The Skill router, ported from the SB Modeling Agent's backend/router.mjs.

Before a turn, one provider - TypeSafe's Jev (hosted API, needs a key) or Layla (a local fine-tuned Laya served by a
warm worker) - estimates for each Skill not yet loaded the probability that the next steps need it. Confident
(>= 0.85, and auto-load on) -> the SKILL.md goes into the turn, at most 3; likely (>= 0.5) -> a one-line hint;
otherwise nothing. It only ever adds help: off, keyless, failing or slow, the turn runs exactly as it would without
it. route() never raises. The Jev key is used only in the request header; it is never logged, stored or returned.
Not a handler module: ai.py exposes it as ai.skills / ai.router_test.
"""
import atexit
import json
import os
import queue
import re
import socket
import subprocess
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path
from user_paths import data_dir

ASSISTANT = Path(__file__).parents[1] / "assistant"
SKILLS = ASSISTANT / "skills"

JEV_URL = "https://api.typesafe.ai/v1/systemone"
# Pinned: the thresholds below are tuned against one version; "latest" can move under them.
JEV_MODEL = "jev-1.13.0"
AUTO, HINT, MAX_AUTO, TIMEOUT = 0.85, 0.5, 3, 2.0
# The first Layla call loads the model (~10 s); warm calls take ~100 ms.
LAYLA_TIMEOUT = 20.0


def active(cfg):
    """Exactly one provider per config: 'layla' needs no key, 'jev' (the reference default) does."""
    return isinstance(cfg, dict) and bool(cfg.get("enabled")) and (
        cfg.get("provider") == "layla" or (cfg.get("provider") == "jev" and _has_key(cfg)))


def _has_key(cfg):
    return isinstance(cfg.get("key"), str) and bool(cfg["key"].strip())

# ---------------------------------------------------------------- Jev

class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def _post(url, body, headers, timeout):
    """-> (status, text). Raises TimeoutError on a timeout. Tests replace this."""
    result = queue.Queue()

    def send():
        try:
            result.put((True, _request(url, body, headers, timeout)))
        except Exception as error:
            result.put((False, error))

    # urllib's timeout applies to socket operations. Bound the whole routing wait too.
    threading.Thread(target=send, daemon=True).start()
    try:
        ok, value = result.get(timeout=timeout)
    except queue.Empty:
        raise TimeoutError("Jev timed out") from None
    if not ok:
        raise value
    return value


def _request(url, body, headers, timeout):
    req = urllib.request.Request(url, data=body, method="POST", headers=headers)
    try:
        with urllib.request.build_opener(_NoRedirect()).open(req, timeout=timeout) as r:
            return r.status, r.read(1024 * 1024).decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        return e.code, ""
    except (socket.timeout, TimeoutError):
        raise TimeoutError("Jev timed out") from None
    except urllib.error.URLError as e:
        if isinstance(e.reason, (socket.timeout, TimeoutError)):
            raise TimeoutError("Jev timed out") from None
        raise RuntimeError("Jev is unreachable") from None


class JevError(RuntimeError):
    """A Jev error with a fixed message safe to return to chat or Settings."""


def jev(key, state, questions, timeout=TIMEOUT, post=None):
    """The only Jev-specific code. Raises on HTTP errors or bad JSON."""
    try:
        status, text = (post or _post)(
            JEV_URL, json.dumps({"model": JEV_MODEL, "state": state, "questions": questions}).encode(),
            {"authorization": "Bearer " + key, "content-type": "application/json"}, timeout)
    except TimeoutError:
        raise JevError("Jev timed out") from None
    except Exception:
        raise JevError("Jev is unreachable") from None
    if status in (401, 403):
        raise JevError("Jev rejected the API key")
    if not 200 <= status < 300:
        raise JevError(f"Jev HTTP {status}")
    try:
        answers = json.loads(text)["answers"]
        if not isinstance(answers, dict):
            raise ValueError("invalid answers")
        p = {k: answers[k]["noul"] for k in questions if k in answers}
        if not p or any(type(v) not in (int, float) or not 0 <= v <= 1 for v in p.values()):
            raise ValueError("invalid probability")
        return p
    except (ValueError, KeyError, TypeError):
        raise JevError("Jev returned invalid answers") from None

# ---------------------------------------------------------------- Layla


def layla_home():
    return Path(os.environ.get("HWACHA_LAYLA") or data_dir() / "layla").expanduser()


LAYLA_PYTHON = ".venv/Scripts/python.exe" if os.name == "nt" else ".venv/bin/python"


def layla_status():
    """{ready, home, missing:[...], install:[commands]}: needs a checkpoint and a virtual environment."""
    home = layla_home()
    py, ckpt = home / LAYLA_PYTHON, home / "checkpoint/model.safetensors"
    missing = [str(path) for path in (py, ckpt) if not path.is_file()]
    script = "scripts/setup-layla.sh"
    return {"ready": not missing, "home": str(home), "missing": missing,
            "install": [script] if missing else [], "script": script}


def _not_set_up(st):
    return f"Layla is not set up: missing {' and '.join(st['missing'])}. Run {st['script']}."


class Worker:
    """One warm Python process fed newline-delimited JSON (the reference's Tellurium class). A timed-out call kills
    it; a dead one is restarted on the next call. It also exits by itself when the server dies (stdin closes)."""

    def __init__(self, name="Layla"):
        self.name, self.proc, self.lines, self.seq, self.err = name, None, None, 0, []
        self.lock = threading.Lock()  # ponytail: one call at a time; routing is once per chat turn

    def _start(self, cmd):
        self.proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                     encoding="utf-8", errors="replace", bufsize=1,
                                     creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
        self.lines, self.err = queue.Queue(), []
        p, q, err = self.proc, self.lines, self.err

        def read_output():
            with p.stdout:
                for line in p.stdout:
                    q.put(line)
            q.put(None)

        def read_errors():
            with p.stderr:
                for line in p.stderr:
                    if line.strip() != "READY":
                        err.append(line)
                        del err[:-3]

        threading.Thread(target=read_output, daemon=True).start()
        threading.Thread(target=read_errors, daemon=True).start()

    def stop(self):
        p, self.proc = self.proc, None
        if p:
            if p.poll() is None:
                p.kill()
            p.wait(timeout=1)
            try:
                p.stdin.close()
            except OSError:
                pass

    def call(self, cmd, payload, timeout):
        """-> {ok, result} or {ok: False, error}. Never raises, never hangs past timeout."""
        deadline = time.monotonic() + timeout
        expired = {"ok": False, "error": f"{self.name} call timed out after {timeout:g}s"}
        if not self.lock.acquire(timeout=timeout):
            return expired
        try:
            if self.proc is None or self.proc.poll() is not None:
                self.stop()
                try:
                    self._start(cmd)
                except OSError as e:
                    self.proc = None
                    return {"ok": False, "error": f"{self.name} worker could not start: {e}"}
            self.seq += 1
            p, q, seq = self.proc, self.lines, self.seq
            message = json.dumps({**payload, "id": seq}) + "\n"

            def send():
                try:
                    p.stdin.write(message)
                    p.stdin.flush()
                except (OSError, ValueError):
                    q.put(None)

            threading.Thread(target=send, daemon=True).start()
            while time.monotonic() < deadline:
                try:
                    line = q.get(timeout=max(deadline - time.monotonic(), 0))
                except queue.Empty:
                    break
                if line is None:  # stdout closed: the worker died
                    code = p.poll()
                    self.stop()  # stdout can close while the process is still alive
                    tail = "".join(self.err[-3:]).strip()[-300:]
                    detail = f"exited ({code})" if code is not None else "closed its pipe"
                    return {"ok": False, "error": f"{self.name} worker {detail}" + (f": {tail}" if tail else "")}
                try:
                    msg = json.loads(line)
                except ValueError:
                    continue
                if isinstance(msg, dict) and msg.get("id") == seq:
                    return msg
            self.stop()
            return expired
        finally:
            self.lock.release()


WORKER = Worker()
atexit.register(WORKER.stop)


def layla(state, questions, timeout=LAYLA_TIMEOUT):
    """Layla over the warm worker. Raises on any failure, like jev()."""
    st = layla_status()
    if not st["ready"]:
        raise RuntimeError(_not_set_up(st))
    home = Path(st["home"])
    cmd = [str(home / LAYLA_PYTHON), "-I", "-X", "utf8", str(ASSISTANT / "layla_serve.py"), str(home / "checkpoint")]
    r = WORKER.call(cmd, {"state": state, "questions": questions}, timeout)
    if not r.get("ok"):
        raise RuntimeError(r.get("error") or "Layla failed")
    return r["result"]

# ---------------------------------------------------------------- questions and decisions


def describe(md):
    """The frontmatter description, folded (`description: >`) or inline."""
    m = re.search(r"^description:[ \t]*(.*)\n((?:[ \t]+.*\n)*)", md, re.M)
    if not m:
        return ""
    head = "" if re.fullmatch(r"[>|]-?", m.group(1).strip()) else re.sub(r"^[\"']|[\"']$", "", m.group(1))
    return re.sub(r"\s+", " ", head + " " + m.group(2)).strip()


_QUESTIONS = {}


def skills(root=SKILLS):
    """{name: SKILL.md text} for every Skill folder."""
    return {d.name: (d / "SKILL.md").read_text() for d in sorted(Path(root).iterdir())
            if d.is_dir() and (d / "SKILL.md").is_file()}


def questions(root=SKILLS):
    """One 'noul' per Skill folder, built once per process: a new Skill needs a restart."""
    if root not in _QUESTIONS:
        _QUESTIONS[root] = {name: {"type": "noul", "instructions":
                                   "Given the request and what the agent has already done, will the agent's NEXT steps "
                                   f"need the '{name}' Skill? That Skill covers: {describe(md)}"}
                            for name, md in skills(root).items()}
    return _QUESTIONS[root]


def decide(p, loaded=(), cfg=None):
    """p -> {auto, hint} as [name, p] pairs, highest first. Pure."""
    cfg, auto, hint = cfg or {}, [], []
    for k, v in sorted(((k, v) for k, v in p.items() if k not in loaded and HINT <= v <= 1), key=lambda e: -e[1]):
        (auto if cfg.get("auto") and v >= AUTO and len(auto) < MAX_AUTO else hint).append([k, v])
    return {"auto": auto, "hint": hint}


# Building or changing a model needs pathway-modeling; the provider was measured to miss it for "build a model".
MODEL_ASK = re.compile(r"\b(build|write|create|make|add|change|modify|edit|extend|remove|replace|set up)\b[^.?!\n]*"
                       r"\b(models?|reactions?|rate laws?|kinetics|feedback|enzymes?|species|moiet(y|ies)|steps?)\b", re.I)


def route(cfg, request, loaded=(), recent=(), has_model=False, step=0, post=None, timeout=TIMEOUT, layla_fn=None,
          root=SKILLS):
    """Never raises: any failure is {auto: [], hint: [], ms, error}."""
    t0, none = time.monotonic(), {"auto": [], "hint": []}
    if not active(cfg):
        return {**none, "ms": 0}
    ms = lambda: int((time.monotonic() - t0) * 1000)  # noqa: E731
    try:
        known = questions(root)
        loaded = [k for k in loaded if isinstance(k, str) and k in known] if isinstance(loaded, (list, tuple)) else []
        ask = {k: q for k, q in known.items() if k not in loaded}
        if not ask:
            return {**none, "ms": 0}
        force = {"pathway-modeling": 1} if "pathway-modeling" in ask and MODEL_ASK.search(str(request or "")) else {}
        state = {"request": str(request or "")[:2000], "loaded": list(loaded), "recent": list(recent)[-6:],
                 "model": "has model" if has_model else "empty", "step": step}
        p = _predict(cfg, state, ask, timeout, post, layla_fn)
        return {**decide({**p, **force}, loaded, cfg), "ms": ms()}
    except Exception as e:  # noqa: BLE001 - the router only ever adds help
        # Deviation from router.mjs: no forced pathway-modeling on failure, so a failed turn equals a router-off one.
        return {**none, "ms": ms(), "error": _error(cfg, e)}


def _predict(cfg, state, ask, timeout, post, layla_fn):
    if cfg["provider"] == "jev":
        return jev(cfg["key"], state, ask, timeout, post)
    result = (layla_fn or layla)(state, ask)
    p = {k: result[k] for k in ask if k in result} if isinstance(result, dict) else {}
    if not p or any(type(v) not in (int, float) or not 0 <= v <= 1 for v in p.values()):
        raise RuntimeError("Layla returned invalid answers")
    return p


def _error(cfg, error):
    if cfg["provider"] == "jev" and not isinstance(error, JevError):
        return "Jev routing failed"
    return str(error) or type(error).__name__


def test(cfg, post=None, layla_fn=None):
    """The settings Test button: one fixed routing call, which should say tellurium. Warms Layla too."""
    t0 = time.monotonic()
    cfg = cfg if isinstance(cfg, dict) else {}
    provider = cfg.get("provider")
    if provider not in ("layla", "jev"):
        return {"ok": False, "error": "Select Layla or Jev"}
    if provider == "jev" and not _has_key(cfg):
        return {"ok": False, "provider": provider, "error": "the Jev key is empty"}
    state = {"request": "simulate this model for 100 seconds", "loaded": [], "recent": [], "model": "has model",
             "step": 0}
    try:
        p = _predict(cfg, state, questions(), 10.0, post, layla_fn)
        return {"ok": True, "provider": provider, "ms": int((time.monotonic() - t0) * 1000), "p": p}
    except Exception as e:  # noqa: BLE001
        return {"ok": False, "provider": provider, "error": _error(cfg, e)}

# ---------------------------------------------------------------- text the model sees


def hint_line(hint, can_read):
    if not hint:
        return ""
    names = ", ".join(f"{k} ({v:.2f})" for k, v in hint)
    how = (f"Open its SKILL.md under {SKILLS} with Read." if can_read else
           "You cannot open Skill files in this chat; if your answer depends on one, say it was not loaded.")
    return f"\n\n[router] likely needed: {names}. {how}"


def auto_block(auto, can_read, root=SKILLS):
    out = ""
    for name, _ in auto:
        f = Path(root) / name / "SKILL.md"
        tail = (f"open the reference files it points to (under {Path(root) / name}) before you rely on this Skill, "
                "as many of them and as often as you need." if can_read else
                "you cannot open its reference files in this chat, so rely only on what this index says and say "
                "which parts of your answer would need a reference file you could not read.")
        out += f"\n\n[router] The {name} Skill's index is below; do not load it again. It is only the index: {tail}\n\n"
        out += f.read_text()
    return out


def log_line(r):
    fmt = lambda xs: ", ".join(f"{k} {v:.2f}" for k, v in xs) or "none"  # noqa: E731
    return f"router: {r['error']}" if r.get("error") else f"router {r['ms']}ms: hint {fmt(r['hint'])} | auto {fmt(r['auto'])}"
