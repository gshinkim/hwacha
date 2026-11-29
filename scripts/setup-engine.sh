#!/bin/sh
# Hwacha's own Python: tellurium-nitro and the RoadRunner Nitro Rust engine, with no libroadrunner, so every
# simulation runs on Nitro. Needs Homebrew python3, Rust (cargo) and a checkout of tellurium-nitro.
# Usage: scripts/setup-engine.sh [path/to/tellurium-nitro]   (default ~/Desktop/tellurium-nitro)
set -e
TN=${1:-$HOME/Desktop/tellurium-nitro}
V="$HOME/Library/Application Support/Hwacha/python"
/opt/homebrew/bin/python3 -m venv "$V"
"$V/bin/pip" install -q --upgrade pip
"$V/bin/pip" install -q "$TN/rrs"        # roadrunner_nitro (Rust; 1-3 minutes the first time)
"$V/bin/pip" install -q "$TN" websockets
"$V/bin/pip" uninstall -y -q libroadrunner 2>/dev/null || true
"$V/bin/python3" -c "import importlib.util as u, tellurium_nitro as te; assert u.find_spec('roadrunner') is None, 'libroadrunner is installed'; print('Nitro engine only:', te.turbo())"
