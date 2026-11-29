# Running Hwacha

Desktop downloads are on the [GitHub Releases page](https://github.com/gshinkimchi/hwacha/releases). The releases include Python and the engine.

## Build from source on a Mac

Use an Apple Silicon Mac running macOS 13 or newer. Install the Xcode command-line tools and use Homebrew to install Python, Node and Rust.

```sh
brew install python node rust
xcode-select --install   # skip if already installed
```

Clone Hwacha and Tellurium Nitro side by side, and clone RoadRunner Nitro into the Hwacha checkout. If you already have these checkouts, reuse them.

```sh
git clone --branch develop https://github.com/gshinkimchi/tellurium-nitro.git
git clone https://github.com/gshinkimchi/hwacha.git
cd hwacha
git clone --branch main https://github.com/gshinkimchi/libroadrunner_nitro.git
scripts/setup-engine.sh ../tellurium-nitro
(cd hwacha && npm ci)
scripts/package-mac.sh
open build/Hwacha.app
```

The engine setup installs into `~/Library/Application Support/Hwacha/python`. The Mac shell uses that Python for source builds and the bundled Python for release builds. After pulling changes, run `scripts/package-mac.sh` again. Re-run engine setup if the engine projects or server dependencies changed. Use `scripts/package-mac.sh --skip-ui` to reuse the existing UI build.

The packaging script targets macOS 13. To check the target, run `xcrun vtool -show-build build/Hwacha.app/Contents/MacOS/IridiumNitro` and look for `minos 13.0`.

## How desktop builds run

- The app starts `server/launcher.py`, which serves the UI at `http://127.0.0.1:47138/hwacha/` and the engine at `ws://127.0.0.1:47137` in one Python process.
- Quitting the app stops the launcher it started. The launcher also exits if the app crashes.
- If an engine is already listening on 47137 (for example from `scripts/dev.sh`), the launcher serves the UI and reuses that engine while its port is open. If the listener goes away, the launcher starts its own engine.
- On macOS the engine log is at `~/Library/Logs/IridiumNitro.log`. On Windows it is at `%LOCALAPPDATA%\Hwacha\IridiumNitro.log`. On Linux it is at `$XDG_DATA_HOME/Hwacha/IridiumNitro.log` or `~/.local/share/Hwacha/IridiumNitro.log`. Startup entries timestamp the engine-port check and Python import.
- File pickers use the system dialog and downloads are saved in Downloads. On macOS, use View > Reload (Cmd-R) to reload and Cmd-+/- to zoom. You can right-click and choose Inspect Element.
- If a Linux system cannot mount the AppImage, install its FUSE 2 compatibility package or run the AppImage with `APPIMAGE_EXTRACT_AND_RUN=1`.

## Build release packages

The [release workflow](../.github/workflows/release.yml) builds a Mac DMG, a Windows NSIS installer and Linux AppImage and Debian packages. Push a version tag such as `v0.1.0` or run **Build Hwacha releases** in GitHub Actions. A manual run without a tag creates a prerelease. Follow the repository's licence notice before distributing builds.

In CI, `scripts/prepare-release-python.py` downloads CPython and installs the engine. `scripts/package-release-mac.sh` takes the release version and the bundled Python directory after the UI is built. The Windows and Linux jobs pass the staged Python, UI and server directories to the Tauri bundler. The workflow smoke-tests the packaged launcher before publishing.

## Development

Set `HWACHA_DAVIDSON` if you use the optional ChronoCell package or BioProof CLI. It defaults to `~/Desktop/davidson` on macOS, `%LOCALAPPDATA%\Hwacha\davidson` on Windows and `$XDG_DATA_HOME/Hwacha/davidson` (or `~/.local/share/Hwacha/davidson`) on Linux. Hwacha loads these tools when you run their checks.

```sh
scripts/dev.sh     # engine (ws://127.0.0.1:47137) + vite dev server with hot reload; Ctrl-C stops both
```

Run the UI only from a build, without the app: `python3 server/launcher.py` serves http://127.0.0.1:47138/hwacha/.

## Checks

```sh
python3 server/tests/test_launcher.py   # static server: base path, .wasm/.mjs MIME, SPA fallback, traversal
```
