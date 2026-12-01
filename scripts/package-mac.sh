#!/bin/sh
# Build build/Hwacha.app and build/release/Hwacha-VERSION-macos-arm64.dmg from app/ (pure Rust, one binary).
# Usage: scripts/package-mac.sh [VERSION]
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
VERSION=${1:-0.2.1}
APP="$ROOT/build/Hwacha.app"
[ "$(uname -m)" = arm64 ] || { echo "Build on an Apple Silicon Mac."; exit 1; }
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked --manifest-path "$ROOT/app/Cargo.toml"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$ROOT/build/release"
cp "$ROOT/app/target/release/hwacha" "$APP/Contents/MacOS/hwacha"
cp "$ROOT/packaging/macos/Info.plist" "$APP/Contents/Info.plist"
cp "$ROOT/packaging/macos/IridiumNitro.icns" "$APP/Contents/Resources/"
for key in CFBundleShortVersionString CFBundleVersion; do
  /usr/libexec/PlistBuddy -c "Set :$key ${VERSION%%-*}" "$APP/Contents/Info.plist"
done
codesign --force -s - "$APP"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
ditto "$APP" "$STAGE/Hwacha.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -ov -format UDZO -volname Hwacha -srcfolder "$STAGE" "$ROOT/build/release/Hwacha-$VERSION-macos-arm64.dmg"
