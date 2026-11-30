# Running and building Hwacha

Downloads are on the [GitHub Releases page](https://github.com/gshinkimchi/hwacha/releases). Each is one binary with the engine built in.

## Build and run from source

Install Rust 1.95 or newer and git. Then, in the repository:

```sh
scripts/dev.sh                                         # cargo run --release for app/, extra arguments go to hwacha
cargo build --release --manifest-path app/Cargo.toml   # app/target/release/hwacha
cargo build --release --no-default-features --manifest-path app/Cargo.toml   # without the assistant
```

The engine (`roadrunner_nitro`, `antimony-rs`, `sbml-io`), bifurcata-rs and PathwayDesigner's `pd-core` are git dependencies pinned by revision. Cargo fetches them on the first build. To move to a newer engine, change the `rev` in `engine/Cargo.toml` and in the feature crates that name it, then build again. Cargo updates `app/Cargo.lock`.

Binary options:

| Command | What it does |
|---|---|
| `hwacha` | Opens the window. |
| `hwacha --version` | Prints the version. |
| `hwacha --smoke` | Simulates a built-in example without a window. Exits 1 on failure. |
| `hwacha mcp [--root DIR]` | MCP server over stdio. See [MCP.md](MCP.md). |

## Tests

```sh
cargo test --manifest-path app/Cargo.toml
cargo test --workspace --manifest-path engine/Cargo.toml
```

## Packages

- macOS: `scripts/package-mac.sh [VERSION]` on an Apple Silicon Mac. It builds with `MACOSX_DEPLOYMENT_TARGET=14.0`, ad-hoc signs `build/Hwacha.app` and writes `build/release/Hwacha-VERSION-macos-arm64.dmg`.
- Release: push a tag such as `v0.1.0`, or run **Build Hwacha releases** in GitHub Actions. [release.yml](../.github/workflows/release.yml) builds the macOS `.dmg`, the Windows `.zip` (with the icon from `packaging/windows/hwacha.rc`) and the Linux `.tar.gz`. A manual run without a tag makes a prerelease.
- `scripts/smoke.sh PACKAGE_DIR BINARY RELEASE_FILE...` fails if a package contains Python, Node, WebAssembly or web view files, or if the binary links Python, WebKit or Node. It then runs `--version` and prints sizes. The workflow runs it on every package.

## Where Hwacha keeps files

On macOS everything is in `~/Library/Application Support/Hwacha`. Other systems use their user data folder.

- `projects/`: one JSON file per project.
- `settings.json`: theme, last project, sliders shown or hidden.
- `layla/`: the Layla router weights, only after you download them. Set `HWACHA_LAYLA` to use another folder.

The BioProof check can cross-check its result with the external BioProof CLI when it is built. It looks at `BIOPROOF_BIN`, then at `$HWACHA_DAVIDSON/bioproof/target/release/bioproof` (default `~/Desktop/davidson` on macOS). Without the CLI the check still runs and says the cross-check was skipped.
