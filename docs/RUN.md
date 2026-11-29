# Running Hwacha

Requires macOS 13+, Hwacha's own Python at `~/Library/Application Support/Hwacha/python` (made by `scripts/setup-engine.sh`: tellurium-nitro + RoadRunner Nitro built from this repo's `libroadrunner_nitro/`, no libroadrunner), plus Node (for building the UI) and the Xcode command-line tools (`swiftc`).

## Desktop app

```sh
scripts/package-mac.sh            # vite build + compile shell + bundle -> build/Hwacha.app
scripts/package-mac.sh --skip-ui  # reuse the existing hwacha/dist
open "build/Hwacha.app"
```

For a build that must run on macOS 13, check the executable's `minos` with `xcrun vtool -show-build build/Hwacha.app/Contents/MacOS/IridiumNitro`. The packaging script uses the Swift compiler's default target, which can be newer than 13.0. After packaging and before opening the app, rebuild and re-sign the executable if needed.

```sh
swiftc -target "$(uname -m)-apple-macos13.0" -O -o build/Hwacha.app/Contents/MacOS/IridiumNitro packaging/macos/main.swift -framework AppKit -framework WebKit
codesign --force --deep -s - build/Hwacha.app
```

- The app is a native AppKit window with a WKWebView. On launch it starts `Contents/Resources/server/launcher.py`, which serves the bundled UI on `http://127.0.0.1:47138/hwacha/` and runs the engine on `ws://127.0.0.1:47137`, both in one Python process.
- Quitting the app stops that process. If the app crashes, the launcher notices that its parent is gone and exits within about 1 s.
- If an engine is already listening on 47137 (for example from `scripts/dev.sh`), the launcher serves the UI and reuses that engine while its port is open. If the listener goes away, the launcher starts its own engine.
- The engine log is at `~/Library/Logs/IridiumNitro.log`. Startup entries timestamp the engine-port check and Python import. If the launcher exits, the window shows the end of the log.
- Copy and paste work through the Edit menu. File pickers open the native panel. Downloads go to `~/Downloads`, and a number is added to the name when the file already exists. Use View > Reload (Cmd-R) to reload and Cmd-+/- to zoom. You can right-click and choose Inspect Element.
- The app copies `server/` and `hwacha/dist` into the bundle. Rebuild after changing either one.
- The app is ad-hoc signed only. On another Mac, right-click it and choose Open the first time.
- `build/IridiumNitro.app` (no space) is a separate app: the original desktop Iridium with its engine swapped (`scripts/swap-engine.sh`). This script does not touch it.

## Development

ChronoCell and the BioProof CLI are optional external tools under `HWACHA_DAVIDSON` (default `~/Desktop/davidson`). Hwacha loads them only when their validation tools run.

```sh
scripts/dev.sh     # engine (ws://127.0.0.1:47137) + vite dev server with hot reload; Ctrl-C stops both
```

Run the UI only from a build, without the app: `python3 server/launcher.py` serves http://127.0.0.1:47138/hwacha/.

## Checks

```sh
python3 server/tests/test_launcher.py   # static server: base path, .wasm/.mjs MIME, SPA fallback, traversal
```
