#!/bin/sh
# Put the RoadRunner Nitro C API under a copy of the official Iridium macOS release.
# Usage: scripts/swap-engine.sh   (run from SB_Workspace). Output: build/IridiumNitro.app
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
SRC="$ROOT/reference/iridium-release/IridiumSimulator.app"
APP="$ROOT/build/IridiumNitro.app"
LIB="$ROOT/libroadrunner_nitro/target/release/libroadrunner_nitro_c_api.dylib"
(cd "$ROOT/libroadrunner_nitro" && cargo build --release -p roadrunner_nitro_c_api)
rm -rf "$APP" && mkdir -p "$ROOT/build" && cp -R "$SRC" "$APP"
M="$APP/Contents/MacOS"
mv "$M/libroadrunner_c_api.dylib" "$M/libroadrunner_c_api.libroadrunner.dylib"   # original kept for A/B
cp "$LIB" "$M/libroadrunner_c_api.dylib"
install_name_tool -id @rpath/libroadrunner_c_api.dylib "$M/libroadrunner_c_api.dylib"
xattr -cr "$APP"
codesign --force --deep -s - "$APP"
echo "built $APP"
