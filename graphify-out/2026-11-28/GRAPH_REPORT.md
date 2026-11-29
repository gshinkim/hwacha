# Graph Report - SB_Workspace  (2026-11-28)

## Corpus Check
- 68 files · ~49,809 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 4 file(s) not represented in the graph (top: (none) 2, .plist 1, .icns 1)

## Summary
- 763 nodes · 1442 edges · 37 communities (29 shown, 8 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 91 edges (avg confidence: 0.86)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `edc7b920`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- pathway.py
- ai.py
- calibration_data.py
- Calibration engine (`server/features/calibration.py`)
- val_bioreceipt.py
- val_modelmri.py
- annotate.py
- test_ai.py
- val_bioproof.py
- val_biobit.py
- val_structure.py
- c_child
- val_chronocell.py
- validation.py
- time
- bench_engine.py
- test_validation.py
- AppDelegate
- pathlib
- Ctx
- CoreGraphics
- Session
- val_ratelaws.py
- Ctx
- calibration.py
- test_pathway.py
- swap-engine.sh
- Server
- sys
- export.py
- Running Iridium Nitro
- test_calibration.py
- __init__.py
- os
- Ctx
- dev.sh
- package-mac.sh

## God Nodes (most connected - your core abstractions)
1. `Server` - 29 edges
2. `AppDelegate` - 23 edges
3. `Session` - 18 edges
4. `check_invariants()` - 15 edges
5. `c_child()` - 14 edges
6. `Problem` - 13 edges
7. `sig()` - 13 edges
8. `py_child()` - 13 edges
9. `chat_cli()` - 12 edges
10. `bind()` - 12 edges

## Surprising Connections (you probably didn't know these)
- `Tools` --references--> `log()`  [INFERRED]
  docs/MCP.md → server/mcp_server.py
- `AI (`ai.*`, module `server/features/ai.py`)` --references--> `providers()`  [INFERRED]
  docs/CONTRACTS.md → server/features/ai.py
- `AI (`ai.*`, module `server/features/ai.py`)` --references--> `chat()`  [INFERRED]
  docs/CONTRACTS.md → server/features/ai.py
- `Protocol notes` --references--> `ping()`  [INFERRED]
  docs/MCP.md → server/features/core.py
- `Pathway (`pathway.*`, module `server/features/pathway.py`)` --references--> `graph()`  [INFERRED]
  docs/CONTRACTS.md → server/features/pathway.py

## Import Cycles
- None detected.

## Communities (37 total, 8 thin omitted)

### Community 0 - "pathway.py"
Cohesion: 0.08
Nodes (47): Pathway (`pathway.*`, module `server/features/pathway.py`), roadrunner_nitro, _add_reaction(), _add_species(), _all(), _annotate(), _annotations(), apply_ops() (+39 more)

### Community 1 - "ai.py"
Cohesion: 0.11
Nodes (35): AI (`ai.*`, module `server/features/ai.py`), _antimony(), chat(), chat_anthropic(), chat_cli(), emit(), chat_openai(), claude_command() (+27 more)

### Community 2 - "calibration_data.py"
Cohesion: 0.07
Nodes (33): base64, csv, io, libcombine, libsedml, _cell(), _col_index(), map_one() (+25 more)

### Community 3 - "Calibration engine (`server/features/calibration.py`)"
Cohesion: 0.20
Nodes (9): `calib.script`, Calibration engine (`server/features/calibration.py`), Methods, Not done, Objectives, Parameters, Progress and cancel, Simulation (+1 more)

### Community 4 - "val_bioreceipt.py"
Cohesion: 0.19
Nodes (21): scipy_optimize, _add(), _const(), deletion_core(), _div(), extract_model(), feasible(), _lin_ast() (+13 more)

### Community 5 - "val_modelmri.py"
Cohesion: 0.15
Nodes (20): scipy_stats, acf(), _clean(), diagnose(), _f(), ljung_box(), _peak(), ModelMRI adapter: diagnose why a model and a measured time series disagree.… (+12 more)

### Community 6 - "annotate.py"
Cohesion: 0.09
Nodes (24): argparse, functools, http_server, mimetypes, confidence(), fetch(), normalize(), _ols() (+16 more)

### Community 7 - "test_ai.py"
Cohesion: 0.16
Nodes (10): stat, Ctx, ai.* checks with fake CLIs on PATH and a local fake SSE server. No real paid…, test_anthropic_sse_and_openai_local(), test_cancel(), test_claude_edit_becomes_proposal(), test_claude_error(), test_claude_stream() (+2 more)

### Community 8 - "val_bioproof.py"
Cohesion: 0.18
Nodes (16): fractions, _bioproof_cli(), _evaluate(), _frac(), _law_text(), _left_null_space(), _primitive(), BioProof adapter: exact verification of linear conservation laws. Engine: exact… (+8 more)

### Community 9 - "val_biobit.py"
Cohesion: 0.22
Nodes (12): itertools, _from_data(), _gauss_logdet(), _lagged(), BioBit (proposed Davidson tool): which measured species are redundant for…, Normalised RMSE on the test set (RMSE / std of y_test) of a ridge fit with…, Stack (features, target) rows from each trajectory: features = cols at t,…, Calibration-problem experiments -> per-experiment arrays on a uniform grid… (+4 more)

### Community 10 - "val_structure.py"
Cohesion: 0.35
Nodes (11): _f(), flux(), negativity(), Fast structural checks on the editor's model: stoichiometry, reachability,…, Floating species that are only consumed, only produced, or in no reaction., Species that start at 0 and no chain of firable reactions can produce., reachability(), run() (+3 more)

### Community 11 - "c_child"
Cohesion: 0.09
Nodes (29): Calibration (`calib.*`, module `server/features/calibration*.py`), Iridium Nitro — shared contracts, Layout, MCP (`server/mcp_server.py`), Message contracts, Rules for every agent, Scripts (`script.*`, module `server/features/scripts.py`), Token discipline (mandatory, added mid-run) (+21 more)

### Community 12 - "val_chronocell.py"
Cohesion: 0.29
Nodes (9): chronocell_core, chronocell_core_sbml, chronocell_optimization_analysis, _clean(), _error(), ChronoCell adapter: is a composite of staggered measurements a state the model…, NaN/inf are not valid JSON for the browser., _report() (+1 more)

### Community 13 - "validation.py"
Cohesion: 0.25
Nodes (8): pkgutil, _missing_input(), Validation collector: lists every val_* tool and runs a chosen set. Tool…, Inputs a tool requires that the runAll caller did not give: reported as…, _report(), run_all(), tools(), _tools()

### Community 14 - "time"
Cohesion: 0.10
Nodes (16): queue, script.run: run user Python in a separate `python3 -I` process with te, rr,…, run(), Launcher static server: base path, MIME types (.wasm/.mjs), SPA fallback, 404s.…, shutil, subprocess, tempfile, End-to-end check of server/mcp_server.py over stdio. Run: python3… (+8 more)

### Community 15 - "bench_engine.py"
Cohesion: 0.13
Nodes (16): concurrent_futures, ctypes, platform, statistics, close(), A/B: run the libRoadRunner C API calls Iridium makes, on the original engine…, agree(), fmt() (+8 more)

### Community 17 - "AppDelegate"
Cohesion: 0.06
Nodes (33): AppKit, Bool, Data, Error, Int32, Notification, NSApplication, NSApplicationDelegate (+25 more)

### Community 18 - "pathlib"
Cohesion: 0.16
Nodes (8): numpy, pathlib, tellurium_nitro, Every built-in example compiles and simulates 0..20 on Nitro. Run: python3…, BioBit check: an exact duplicate species is flagged redundant. Run: python3…, Ctx, BioReceipt adapter check. Run: python3 tests/test_val_bioreceipt.py, Check val.modelmri.run on synthetic data. Run: python3…

### Community 21 - "Session"
Cohesion: 0.09
Nodes (18): Add to Claude Code, Add to Codex, Iridium Nitro MCP server, Protocol notes, Safety, Tools, ping(), Small shared handlers. ping proves the registry; model.info describes the… (+10 more)

### Community 22 - "val_ratelaws.py"
Cohesion: 0.06
Nodes (72): glob, keyword, _add(), _align_cost(), annotations(), _applies(), behavioural_findings(), bind() (+64 more)

### Community 24 - "calibration.py"
Cohesion: 0.06
Nodes (40): ast, scipy, _arr(), _base_id(), Cancelled, _checked(), eval_expr(), ev() (+32 more)

### Community 25 - "test_pathway.py"
Cohesion: 0.38
Nodes (4): Ctx, edit(), raises(), Checks server/features/pathway.py with a fake ctx. Run: python3…

### Community 27 - "Server"
Cohesion: 0.06
Nodes (26): difflib, re, loop(), log(), main(), obj(), Exception, Iridium Nitro MCP server: MCP over stdio (JSON-RPC 2.0, newline-delimited… (+18 more)

### Community 28 - "sys"
Cohesion: 0.23
Nodes (10): asyncio, json, math, Iridium Nitro engine server. Speaks WebIridium's RoadRunner-server protocol…, sys, main(), End-to-end check of server/nitro_server.py over its WebSocket protocol. Run:…, tc() (+2 more)

### Community 29 - "export.py"
Cohesion: 0.21
Nodes (15): metadata_parse(), _norm(), _object(), omex(), parse_metadata(), python(), Desktop-Iridium export parity: SBML, tellurium_nitro script, SED-ML L1V4,…, time_start and timestart are the same key (spec 3.2); applied to the top level… (+7 more)

### Community 30 - "Running Iridium Nitro"
Cohesion: 0.40
Nodes (4): Checks, Desktop app, Development, Running Iridium Nitro

### Community 31 - "test_calibration.py"
Cohesion: 0.18
Nodes (6): Cancel, Ctx, exp(), fit(), Calibration engine checks with a fake ctx. Run: python3…, synth()

### Community 32 - "__init__.py"
Cohesion: 0.22
Nodes (6): importlib, Feature registry: every module in this package exports HANDLERS = {"area.verb":…, socket, Ctx, Checks server/features/annotate.py. Run: python3 tests/test_annotate.py (live…, RR

### Community 33 - "os"
Cohesion: 0.15
Nodes (6): os, Ctx, python3 tests/test_val_bioproof.py (from server/). Calls val.bioproof.run with…, Ctx, Rate-law checker: python3 tests/test_val_ratelaws.py (plain asserts, fake ctx,…, run()

## Knowledge Gaps
- **28 isolated node(s):** `AppKit`, `WebKit`, `dev.sh script`, `package-mac.sh script`, `swap-engine.sh script` (+23 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 289 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **8 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Session` connect `Session` to `Server`, `sys`?**
  _High betweenness centrality (0.060) - this node is a cross-community bridge._
- **Why does `Server` connect `Server` to `c_child`, `Session`?**
  _High betweenness centrality (0.051) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `Server` (e.g. with `Ctx` and `Session`) actually correct?**
  _`Server` has 2 INFERRED edges - model-reasoned connections that need verification._
- **Are the 2 inferred relationships involving `Session` (e.g. with `Iridium Nitro MCP server` and `Server`) actually correct?**
  _`Session` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `AppKit`, `WebKit`, `dev.sh script` to the rest of the system?**
  _28 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `pathway.py` be split into smaller, more focused modules?**
  _Cohesion score 0.08446455505279035 - nodes in this community are weakly interconnected._
- **Should `ai.py` be split into smaller, more focused modules?**
  _Cohesion score 0.1126984126984127 - nodes in this community are weakly interconnected._