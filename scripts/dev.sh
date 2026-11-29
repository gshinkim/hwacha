#!/bin/sh
# Dev loop: engine server (ws://127.0.0.1:47137) + vite dev server with hot reload.
# Usage: scripts/dev.sh   Ctrl-C stops both.
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
"$HOME/Library/Application Support/Hwacha/python/bin/python3" -u "$ROOT/server/nitro_server.py" &
SERVER=$!
trap 'kill $SERVER 2>/dev/null' EXIT INT TERM
cd "$ROOT/hwacha" && npx vite
