#!/bin/sh
# Build "build/Hwacha.app": native WKWebView shell + bundled UI (dist) + engine server.
# Usage: scripts/package-mac.sh [--skip-ui]   (from anywhere). Leaves build/IridiumNitro.app untouched.
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
APP="$ROOT/build/Hwacha.app"
MAC="$ROOT/packaging/macos"
if [ "$1" != "--skip-ui" ]; then
  # vite build only: `npm run build` also runs tsc -b, which other in-progress work can break.
  (cd "$ROOT/hwacha" && npx vite build)
fi
[ -f "$ROOT/hwacha/dist/index.html" ] || { echo "no hwacha/dist; run without --skip-ui"; exit 1; }
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
swiftc -O -o "$APP/Contents/MacOS/IridiumNitro" "$MAC/main.swift" -framework AppKit -framework WebKit
cp "$MAC/Info.plist" "$APP/Contents/Info.plist"
cp "$MAC/IridiumNitro.icns" "$APP/Contents/Resources/"
cp -R "$ROOT/hwacha/dist" "$APP/Contents/Resources/dist"
rsync -a --exclude __pycache__ --exclude tests "$ROOT/server/" "$APP/Contents/Resources/server/"
xattr -cr "$APP"
codesign --force --deep -s - "$APP"
echo "built $APP"
