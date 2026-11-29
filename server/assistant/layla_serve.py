"""Layla as a warm worker for server/features/skill_router.py: one JSON line in {id, state, questions},
one line out {id, ok, result: {skill: P(needed)}} - the same answer shape as Jev.

Ported from the SB Modeling Agent's `Layla (altlernative to jev)/serve.py`. The one change: the checkpoint path is
argv[1], because in Hwacha this script ships with the server while the weights live in the Layla home
(~/Library/Application Support/Hwacha/layla/checkpoint). Run with that home's own .venv python, never Hwacha's.
"""
import json
import os
import queue
import sys
import threading


def read_requests():
    for line in sys.stdin:
        requests.put(line)
    # The parent can exit during model startup or inference. End even if predict is busy.
    os._exit(0)


requests = queue.Queue()
threading.Thread(target=read_requests, daemon=True).start()

from laya import Agent  # noqa: E402

agent = Agent(sys.argv[1])
print("READY", file=sys.stderr, flush=True)
while True:
    m = json.loads(requests.get())
    try:
        a = agent.predict(m["state"], m["questions"])["answers"]
        out = {"id": m["id"], "ok": True, "result": {k: v["noul"] for k, v in a.items()}}
    except Exception as e:
        out = {"id": m["id"], "ok": False, "error": str(e)}
    print(json.dumps(out), flush=True)
