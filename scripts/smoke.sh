#!/bin/sh
# Release check: PACKAGE_DIR holds only pure Rust output, BINARY answers --version, print sizes.
# Usage: scripts/smoke.sh PACKAGE_DIR BINARY RELEASE_FILE...
set -eu
dir=$1 bin=$2
shift 2
bad=$(find "$dir" \( -iname 'python*' -o -iname '*.py' -o -iname '*.pyc' -o -name node_modules -o -iname '*.wasm' \
  -o -iname '*webview*' -o -iname '*webkit*' -o -iname '*.asar' -o -iname 'index.html' \) -print)
[ -z "$bad" ] || { printf 'Not pure Rust, found:\n%s\n' "$bad"; exit 1; }
# No C, C++ or assembly built into the app for this OS (docs/RUN.md, Web readiness).
# cc may stay only as wayland-backend's build tool: it compiles C only with its `log` feature, which nothing turns on.
manifest=$(dirname "$0")/../app/Cargo.toml
tree=$(cargo tree --locked --manifest-path "$manifest" -e normal,build --prefix none)
c=$( { printf '%s\n' "$tree" | grep -E '^(ring|cmake|bindgen|openssl-sys) '
  cargo tree --locked --manifest-path "$manifest" -e normal,build --prefix none -i cc --depth 1 2>/dev/null \
    | grep -vE '^(cc|wayland-backend) '; } || true)
[ -z "$c" ] || { printf 'C code in the build:\n%s\n' "$c"; exit 1; }
libs=$(otool -L "$bin" 2>/dev/null || ldd "$bin" 2>/dev/null || true)
if printf '%s' "$libs" | grep -Eiq 'python|webkit|webview|libnode'; then
  printf 'Binary links a forbidden runtime:\n%s\n' "$libs"; exit 1
fi
# ponytail: --version only; add `--smoke` (load example, run time course, exit 0) once the app has it.
perl -e 'alarm shift; exec @ARGV' 30 "$bin" --version
du -h "$bin" "$@"
