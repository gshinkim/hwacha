#!/bin/sh
# Usage: scripts/package-release-mac.sh VERSION /path/to/bundled/python
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BUILD=${HWACHA_BUILD_DIR:-$ROOT/build}
VERSION=$1
PYTHON=$(cd "$2" && pwd)
[ "$(uname -m)" = "arm64" ] || { echo "Build the DMG on an Apple Silicon Mac."; exit 1; }
HWACHA_BUNDLE_PYTHON="$PYTHON" HWACHA_VERSION="$VERSION" "$ROOT/scripts/package-mac.sh" --skip-ui
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
ditto "$BUILD/Hwacha.app" "$STAGE/Hwacha.app"
ln -s /Applications "$STAGE/Applications"
mkdir -p "$BUILD/release"
hdiutil create -ov -format UDZO -volname Hwacha -srcfolder "$STAGE" \
  "$BUILD/release/Hwacha-$VERSION-macos-arm64.dmg"
