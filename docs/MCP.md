# Hwacha MCP server

`server/mcp_server.py` is a Model Context Protocol server. It talks over stdio with newline-delimited JSON-RPC 2.0. It does not need the `mcp` Python package. It runs the same engine and feature handlers as the desktop app (`Session`/`Ctx` from `nitro_server.py`, `features.HANDLERS`). So results match the GUI.

## Add to Claude Code

```sh
claude mcp add hwacha -- "$HOME/Library/Application Support/Hwacha/python/bin/python3" <path-to-hwacha>/server/mcp_server.py --root <dir>
```

`<dir>` is the project folder that the server may read and write, for example `~/models/glycolysis`. Add `--scope user` to make it available in every project. Check it with `claude mcp list`, or `/mcp` inside Claude Code.

## Add to Codex

Put this in `~/.codex/config.toml`:

```toml
[mcp_servers.hwacha]
command = "/Users/<you>/Library/Application Support/Hwacha/python/bin/python3"
args = ["<path-to-hwacha>/server/mcp_server.py", "--root", "/path/to/project"]
```

Or run `codex mcp add hwacha -- "$HOME/Library/Application Support/Hwacha/python/bin/python3" <path-to-hwacha>/server/mcp_server.py --root /path/to/project`.

## App tools: drive the open Hwacha window

The `app_*` tools work the way a person uses the app. They create and open projects, edit the model, move sliders, simulate, calibrate, validate, run scripts and export. Everything happens in the open window. Projects the AI creates show up in the project list like any other.

Each tool sends one `bridge.call` to the engine at `ws://127.0.0.1:47137` (see "App bridge" in `docs/CONTRACTS.md`). The engine forwards it to the app window and returns the app's answer.

- Every `app_*` tool takes an optional `timeoutSec` (default 120, max 3600). Raise it for `app_calibrate_run` with the Thorough or Ultra preset.
- If the engine is not running, the tool returns an error that tells the user to open Hwacha.app.
- If the engine is running but no window is connected, the error says "The Hwacha app is not open".
- If the window closes or reloads during a call, the call fails with a message that says so.
- The desktop app requests background execution for its web view so MCP calls can be served while the Mac is awake. WebKit and macOS control scheduling. If a call times out while the window is covered, hidden, or minimized, or the screen is locked, unlock the screen if needed and bring Hwacha to the front.
- When the client sends `_meta.progressToken`, the app's progress reports come back as `notifications/progress`.
- Permanent removals need `confirm: true`: `app_projects_delete`, `app_scripts_delete`, and `app_calibrate_data` with `remove: true`. The server refuses them without that, before the call reaches the app. Ask the user first. The app checks the id or name exists and names the valid ones when it does not.
- Reversible changes need no confirm. `app_model_undo` is Cmd+Z in the model editor: it reverses `app_model_set`, `app_pathway_apply` and `app_calibrate_apply`. `app_sliders_reset` undoes `app_sliders_set`. `app_pathway_discard` drops a staged pathway edit. `app_projects_close` closes the project without deleting it.
- `app_scripts_run` runs Python in the user's Scripts tab. The user sees the code and its output in the window.
- MCP `notifications/cancelled` stops the wait. The action may still finish in the app.

`?` marks an optional argument.

| Tool | Arguments | What it does |
|---|---|---|
| `app_status` | none | Report what the open Hwacha window shows: active project {id,name} or null, project tab, results tab, left panel, theme. Call this first to check the app is open. |
| `app_projects_list` | none | List the projects saved in the Hwacha app (id, name, last updated). |
| `app_projects_create` | `name?`, `antimony?`, `sbml?`, `example?`, `biomodelsId?`, `simulate?` | Creates a project in the open Hwacha app and opens it, like File > New (or File > Import File for `sbml`). Give at most one of antimony, sbml, example or biomodelsId. Returns {id,name}. |
| `app_projects_open` | `id?`, `name?` | Open an existing project by id or name, like picking it in the project list. |
| `app_projects_rename` | `name` | Rename the active project. |
| `app_projects_delete` | `id`, `confirm` | Permanently delete a project. Destructive: only call after the user said yes, and pass confirm:true. |
| `app_projects_close` | none | Close the active project, like File > Close Project. It is saved first; nothing is deleted. |
| `app_model_get` | none | Return the Antimony text in the app's model editor. |
| `app_model_set` | `antimony` | Replace the model editor text (undoable in the editor). Returns {ok, errors?} with compile errors if any. |
| `app_model_undo` | `redo?` | Undo (or redo) the last change in the model editor, like Cmd+Z: model_set, pathway and calibration apply, sliders copy to model, script proposal apply, typing. Returns the new Antimony and {ok, errors?}, or an error when there is nothing to undo. |
| `app_examples_list` | none | List the built-in example models. |
| `app_examples_load` | `name` | Load a built-in example model into the editor, like Examples > <name>. |
| `app_biomodels_search` | `query` | Search BioModels from the app. Returns [{id,name}]. |
| `app_biomodels_open` | `id` | Download a BioModels model and open it as a new project. |
| `app_ui_show` | `projectTab?`, `resultsTab?`, `leftPanel?`, `sliders?`, `chat?`, `theme?` | Switch tabs, panels or theme in the window, like clicking them. Returns app status. |
| `app_sim_time_course` | `start?`, `end?`, `points?`, `selections?`, `stochastic?`, `seed?`, `replicates?` | Run a time course in the app and plot it. Returns columns and rows (at most 2000 rows; says so when downsampled). |
| `app_sim_steady_state` | none | Compute the steady state in the app (Steady State tab): concentrations, eigenvalues, control coefficients, elasticities, Jacobian. |
| `app_sim_scan` | `parameter`, `start`, `end`, `points`, `log?`, `mode`, `measure?` | Run a parameter scan in the app's Parameter Scan panel and plot it. Returns columns and rows. |
| `app_sliders_set` | `values` | Move sliders to values and re-simulate, like dragging them. |
| `app_sliders_reset` | `ids?` | Put sliders (default: all) back to their model values and re-simulate, like a slider's reset or Reset every slider. |
| `app_sliders_copy_to_model` | none | Write the current slider values into the model text, like Copy to model (undoable). Returns the Antimony and {ok, errors?}. |
| `app_calibrate_import` | `csv`, `name?` | Import experimental data into Calibrate > Data. Returns the experiment and suggested mapping. |
| `app_calibrate_data` | `id?`, `mapping?`, `conditions?`, `exclude?`, `missing?`, `undo?`, `rename?`, `remove?`, `confirm?` | No arguments: list the experiments in Calibrate > Data with their column mapping, conditions and transforms. `id` + `mapping` ({column: target or null}), `conditions` ({"init([S1])": 5}, null removes one), `exclude` (row numbers), `missing` (`keepGaps` / `dropMissingRows`), `undo: true` (last transform) or `rename`: edit it, all or nothing. `id` + `remove: true` + `confirm: true`: remove the experiment, like Remove experiment. |
| `app_calibrate_parameters` | `parameters?`, `reset?` | Read or change which parameters are fitted and their value/bounds/scale in Calibrate. `reset: true` is Reset to suggested. |
| `app_calibrate_run` | `preset?`, `method?`, `objective?` | Run a calibration in the app (shown in Calibrate > Results). Long: raise timeoutSec for Thorough/Ultra. Returns the fit result (estimates, CIs, cost, AIC/BIC). |
| `app_calibrate_apply` | `run?` | Write fitted estimates into the model, like Apply to model. Only when the user asked for it. |
| `app_calibrate_export` | `kind`, `run?` | Export a calibration run like the Results step's buttons: `json`, `trajectories` (CSV) or `script` (Python). Returns {filename, text}. |
| `app_validate_run` | `tools?`, `csv?` | Run model validation tools in the Validate tab, with its progress line and Cancel button. Returns one report per tool; nothing is stored if the project is switched meanwhile. |
| `app_pathway_graph` | none | Return the pathway graph (species, reactions, edges) shown in the Pathway tab. |
| `app_pathway_edit` | `ops` | Stage model edits in the Pathway tab; returns the diff and validation. Nothing changes until app_pathway_apply. Ops: addSpecies, removeSpecies (`cascade: true` also removes its reactions), renameSpecies, addReaction, removeReaction, setRateLaw, setValue, annotate, unannotate, setLayout (fields in the tool schema). |
| `app_pathway_apply` | none | Apply the pending Pathway edit to the model, like pressing Apply. Undo with app_model_undo. |
| `app_pathway_discard` | none | Drop the pending Pathway edit, like Discard. |
| `app_scripts_list` | none | List the project's Python scripts. |
| `app_scripts_save` | `name`, `code` | Save a Python script in the Scripts tab. |
| `app_scripts_delete` | `name`, `confirm` | Permanently delete a file (script or output) from the project folder, like the file list's Delete. |
| `app_scripts_proposal` | `decision` | Apply or discard the model a script proposed (`apply_model()`), like the Scripts tab's Apply / Discard. Apply only when the user asked. |
| `app_scripts_run` | `name?`, `code?` | Run a saved script (name) or code in the Scripts tab; the user sees the output. Returns exitCode and output (at most 20k chars). A model the script proposes comes back as `proposedAntimony`; it waits for the user's Apply or Discard (or `app_scripts_proposal`). The Scripts tab's Stop button stops an AI run too. |
| `app_scripts_read` | `name` | Read a script file or an image it produced. |
| `app_export` | `kind` | Export the active project's model or results. Returns filename plus text or base64. |

## Headless tools (fallback when the app is closed)

These tools run in the MCP server's own engine. They do not show in the app window. Use them when Hwacha.app is not open, or for batch work that the user does not need to watch.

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

- No shell tool. MCP excludes `script.*` and the entire `ai.*` prefix. Use the app's Chat panel for assistant turns, Skill routing, runtime inspection, router tests, and Max Effort.
- File reads and writes are limited to `--root` (default: the current directory). Paths that resolve outside it are refused, including `..` and symlinks.
- Model edits (`propose_parameter_update`, `pathway_edit`) return proposals. They never change the loaded model. A file is written only when the call passes `write: true`, and only under the root.

## Protocol notes

- `initialize` answers with `2025-06-18`. If the client asks for `2025-03-26` or `2024-11-05`, it answers with that version.
- App tools connect to `ws://127.0.0.1:$HWACHA_PORT` (default 47137). The engine reads the same variable.
- Methods: `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`, `notifications/cancelled`.
- Each `tools/call` runs in its own thread, so `ping` and cancellation still work during a long fit. Engine access is serialized by the shared model lock.
- When the client sends `_meta.progressToken`, long tools (fits, scans) send `notifications/progress`. The handler's progress object is in `message` as JSON.
- Results come back as JSON text content. With protocol `2025-06-18` they also come back as `structuredContent`. Tool failures return `isError: true` with the message.
- stdout carries only protocol messages. Logs and any stray prints go to stderr.

Tests: `python3 tests/test_mcp.py` (headless tools) and `python3 tests/test_bridge.py` (app tools against a fake app window).
