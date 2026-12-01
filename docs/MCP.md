# Hwacha MCP server

`hwacha mcp` turns the Hwacha binary into a Model Context Protocol server. An AI client you already use (Claude Code, Codex, any MCP client) can then load a model, simulate, scan, compute steady state and MCA, run bifurcation, validation, calibration and exports through Hwacha's own Rust engine.

- It speaks JSON-RPC 2.0 over stdio, one JSON message per line. There are no sockets and no ports.
- It calls the same feature registry as the app (`app/src/registry.rs`) in process, so results match the GUI.
- It opens no window and needs no Python.
- The code is in `app/src/mcp.rs` and the test is in `app/tests/mcp.rs`.

```sh
hwacha mcp [--root DIR]
```

`DIR` is the project folder that the server may read and write. The default is the current directory, which is where an MCP client starts the server. Logs go to stderr. stdout carries only protocol messages.

Where the binary is:

- macOS: `/Applications/Hwacha.app/Contents/MacOS/hwacha`
- Windows: `hwacha.exe`
- Linux: `hwacha`
- Built from source: `app/target/release/hwacha`

## Add to Claude Code

```sh
claude mcp add hwacha -- /Applications/Hwacha.app/Contents/MacOS/hwacha mcp --root ~/models/glycolysis
```

Add `--scope user` to make it available in every project. Check it with `claude mcp list`, or with `/mcp` inside Claude Code. For a one-off run without changing any configuration, put this in a file and pass it with `claude --mcp-config <file> --strict-mcp-config`:

```json
{"mcpServers": {"hwacha": {"command": "/Applications/Hwacha.app/Contents/MacOS/hwacha", "args": ["mcp"]}}}
```

## Add to Codex

Put this in `~/.codex/config.toml`:

```toml
[mcp_servers.hwacha]
command = "/Applications/Hwacha.app/Contents/MacOS/hwacha"
args = ["mcp", "--root", "/path/to/project"]
```

Or run `codex mcp add hwacha -- /Applications/Hwacha.app/Contents/MacOS/hwacha mcp --root /path/to/project`.

## Any other client

Set `command` to the path of the `hwacha` binary and `args` to `["mcp"]`. Add `"--root", "<dir>"` if the client does not start the server in the project folder.

## Tools

The server holds one model session. Call `load_model` first. The other tools then run against that model.

| Tool | What it does |
|---|---|
| `load_model` | Load Antimony text (`antimony`), or an Antimony file under the root (`path`). Returns species, reactions and parameter values. SBML files are not read yet; give the model as Antimony. |
| `get_model`, `inspect_model` | Current source with its ids and values. `inspect_model` also returns compartments and the stoichiometry matrix. |
| `simulate` | Time course with `start`, `end`, `points`, `selections`, `values` and `reset`. `stochastic: true` runs Gillespie with `replicates` and `seed`; more than one replicate returns mean and mean ± sd columns. More than 2000 rows are downsampled to 2000 evenly spaced rows, and `note` says so. |
| `steady_state`, `mca` | Steady state, eigenvalues, Jacobian, and scaled control coefficients and elasticities. |
| `parameter_scan` | Vary one id over `values`, or over `start`/`stop`/`steps` (`log` is optional). Runs in steady-state or time-course mode. It reports progress and can be cancelled; a cancelled scan returns the points done. A scan whose result would pass the 4 MB reply limit stops there and returns the points done with `truncated: true` and a note. |
| `import_dataset` | Parse a CSV/TSV/JSON file under the root (or `text`). Adds suggested column mappings. |
| `validate_calibration_problem` | Errors and warnings for a calibration problem. |
| `run_local_fit`, `run_multistart_fit`, `run_global_fit`, `run_hybrid_fit` | `calib.fit` with the matching default method. |
| `get_fit_results` | Any fit from this session, by `fit_id` (default: the latest). |
| `propose_parameter_update` | New Antimony and a diff, with the given values or a fit's estimates. Writes a file only with `write: true`. |
| `<area>_<verb>` | Every other registered handler, mapped by name. For example, `val.runAll` becomes `val_run_all`, `bifurcation.run` becomes `bifurcation_run`, and `export.sbml` becomes `export_sbml`. This covers `bifurcation_*`, `val_*`, `calib_*`, `pathway_*`, `export_*`, `model_info` and `core_ping`. |

The tool list is built from what `registry::build()` registers. A tool whose backing handler is not registered is not listed. A feature crate added to the registry shows up here without further changes. The calibration problem format and every handler payload are the ones in `docs/CONTRACTS.md`.

## Safety

- There is no shell tool and no script tool. Handlers named `script.*` and `ai.*` are never exposed. Hwacha's own assistant is not needed by an outside AI.
- File reads and writes stay inside the root. Paths that resolve outside it are refused, including `..` and symlinks.
- Model edits come back as proposals. `propose_parameter_update` and `pathway_edit` never change the loaded model. A file is written only when the call passes `write: true`, and only under the root.
- Tool failures return `isError: true` with the engine's message. The server never returns a made-up value in place of a failure.

## Not available

These tools from the Python server are not part of `hwacha mcp`:

- The app-bridge tools (`app_*`) that drove the open window: `projects.*`, `model.set`/`undo`, `ui.show`, `sliders.*`, `examples.*`, `biomodels.*`, `calibrate.*`, `validate.run`, `pathway.apply`/`discard`, `scripts.*` and `export`. They needed the WebSocket server, which is gone. They would need an in-app channel to come back.
- `export_calibration_problem`. Use `calib_script` for the reproduction script; the AI client can save the problem JSON itself.
- The Scripts tab tools. Where the AI used to write a Python script to run a simulation, it now calls `simulate`, `steady_state`, `parameter_scan`, `bifurcation_run` or `val_run_all`.

## Protocol notes

- `initialize` answers with `2025-06-18`. If the client asks for `2025-03-26` or `2024-11-05`, it answers with that version.
- The supported methods are `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call` and `notifications/cancelled`.
- Each `tools/call` runs on its own thread, so `ping` and cancellation still work during a long fit or scan. Engine access to the shared model is serialized.
- When the client sends `_meta.progressToken`, long tools send `notifications/progress`. These are fits, scans, validation and bifurcation. The handler's progress object is in `message` as JSON.
- Results come back as JSON text content. With protocol `2025-06-18`, object results also come back as `structuredContent`.
- A result over 4 MB is returned as an error that asks for less data. Clients drop a server that writes a very long line.
- On Windows, the binary is a GUI-subsystem program. Stdio works when the client starts it with pipes, which is what MCP clients do.

Test: `cargo test --manifest-path app/Cargo.toml --test mcp`.
