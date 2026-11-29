# Hwacha MCP server

`server/mcp_server.py` is a Model Context Protocol server. It talks over stdio with newline-delimited JSON-RPC 2.0. It does not need the `mcp` Python package. It runs the same engine and feature handlers as the desktop app (`Session`/`Ctx` from `nitro_server.py`, `features.HANDLERS`). So results match the GUI.

## Add to Claude Code

```sh
claude mcp add hwacha -- /opt/homebrew/bin/python3 /Users/gio/Desktop/SB_Workspace/server/mcp_server.py --root <dir>
```

`<dir>` is the project folder that the server may read and write, for example `~/models/glycolysis`. Add `--scope user` to make it available in every project. Check it with `claude mcp list`, or `/mcp` inside Claude Code.

## Add to Codex

Put this in `~/.codex/config.toml`:

```toml
[mcp_servers.hwacha]
command = "/opt/homebrew/bin/python3"
args = ["/Users/gio/Desktop/SB_Workspace/server/mcp_server.py", "--root", "/path/to/project"]
```

Or run `codex mcp add hwacha -- /opt/homebrew/bin/python3 /Users/gio/Desktop/SB_Workspace/server/mcp_server.py --root /path/to/project`.

## Tools

| Tool | What it does |
|---|---|
| `load_model` | Load Antimony text, or an `.ant` / SBML file under the root. |
| `get_model`, `inspect_model` | Current source, ids and values, compartments, stoichiometry. |
| `simulate` | Time course: `start`, `end`, `points`, `selections`, `values`. |
| `steady_state`, `mca` | Steady state, eigenvalues, Jacobian, scaled control coefficients and elasticities. |
| `parameter_scan` | Vary one id over `values` or `start`/`stop`/`steps` (`log` optional), in steady-state or time-course mode. |
| `import_dataset` | Parse a CSV/TSV/JSON/XLSX file under the root (or text). Adds suggested column mappings. |
| `validate_calibration_problem` | Errors and warnings for a calibration problem. |
| `run_local_fit`, `run_multistart_fit`, `run_global_fit`, `run_hybrid_fit` | `calib.fit` with the matching default method. |
| `get_fit_results` | Any fit from this MCP session, by `fit_id` (default: latest). |
| `export_calibration_problem` | Problem JSON plus a reproduction script. Writes files only with `write: true`. |
| `propose_parameter_update` | New Antimony and a unified diff with given values or fit estimates. Writes files only with `write: true`. |
| `<area>_<verb>` | Every other feature handler, mapped by name: `calib.fit` becomes `calib_fit`, `calib.parseData` becomes `calib_parse_data`, `val.runAll` becomes `val_run_all`. |

The calibration problem format is the one in `docs/CONTRACTS.md`. A calibration tool appears only when its backing handler is registered.

From the calibration spec (section 19), these are not exposed yet: `inspect_dataset`, `map_observables`, `create_calibration_problem`, `configure_*`, `run_multi_experiment_fit`, `get_fit_progress`, `cancel_fit`, `compare_fit_results`, identifiability, profile likelihood, bootstrap, sensitivity, experimental design and `export_results`. They need backing handlers first. To cancel, use the standard MCP `notifications/cancelled`.

## Safety

- No shell tool. `script.*` (runs Python) and `ai.*` (spawns agent CLIs) are not exposed.
- File reads and writes are limited to `--root` (default: the current directory). Paths that resolve outside it are refused, including `..` and symlinks.
- Model edits (`propose_parameter_update`, `pathway_edit`) return proposals. They never change the loaded model. A file is written only when the call passes `write: true`, and only under the root.

## Protocol notes

- `initialize` answers with `2025-06-18`. If the client asks for `2025-03-26` or `2024-11-05`, it answers with that version.
- Methods: `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`, `notifications/cancelled`.
- Each `tools/call` runs in its own thread, so `ping` and cancellation still work during a long fit. Engine access is serialized by the shared model lock.
- When the client sends `_meta.progressToken`, long tools (fits, scans) send `notifications/progress`. The handler's progress object is in `message` as JSON.
- Results come back as JSON text content. With protocol `2025-06-18` they also come back as `structuredContent`. Tool failures return `isError: true` with the message.
- stdout carries only protocol messages. Logs and any stray prints go to stderr.

Test: `python3 tests/test_mcp.py`.
