# Hwacha — shared contracts

Every agent reads this first. These are fixed; do not redesign them. If one is insufficient, extend it additively
(new optional fields, new handler names in YOUR module) and say so in your report.

## Layout
- `hwacha/` — fork of sys-bio/WebIridium (React 19, TS, Vite, jotai, echarts + echarts-gl, radix-ui, CSS modules,
  theme CSS vars in `src/themes/*.css`). Typecheck `npx tsc -b --noEmit`, tests `npx vitest run`, both from `hwacha/`.
- `server/nitro_server.py` — WebSocket ws://127.0.0.1:47137, engine = `tellurium_nitro` (`te.loada(antimony)` → libroadrunner-compatible RoadRunner API on the Rust Nitro engine; libroadrunner is not installed). Python: `~/Library/Application Support/Hwacha/python` (3.14, `scripts/setup-engine.sh`). Available: numpy, scipy, pandas, openai, openpyxl, websockets. NOT available: libroadrunner, mcp, sympy, z3, sklearn, anthropic, pywebview. Do not pip install; implement with what exists or degrade honestly.
- `server/features/<module>.py` — each exports `HANDLERS = {"area.verb": fn(ctx, payload) -> JSON-able}`; auto-registered by `server/features/__init__.py`. Handler names must be unique across modules (registry asserts).
- `ctx` (see `Ctx` in nitro_server.py): `ctx.model()` shared RoadRunner of the editor's model (hold briefly), `ctx.fresh_model()` private copy for long jobs, `ctx.source` current Antimony text, `ctx.progress(dict)` streams progress, `ctx.cancelled` becomes True on cancel (stop, return partial results with `"cancelled": true`).
- Frontend calls: `import { nitroCall } from "@/nitro/engine"`; `nitroCall<T>("area.verb", payload, { model: antimonyText, onProgress, signal })`. Editor text: `editorContentAtom` in `src/globals/model.ts`; to change the model text use `updateEditorContentAtom` (see `src/app/sliders/CopyToModelButton.tsx`).
- Wide workspaces: `src/nitro/workspaces/registry.tsx` (already lists Calibrate to data / Validate model / Pathway editor / Python scripts). Each is a component `({ onClose }) => JSX` in its own folder.

## Token discipline (mandatory, added mid-run)
- Invoke the `ponytail:ponytail` skill with args `ultra` (Skill tool) before writing code: YAGNI, reuse, smallest working diff, short reports.
- For codebase questions run `graphify query "<question>"` / `graphify explain "<concept>"` before raw grep/reading many files. Two graphs: run from <path-to-hwacha> for server/, tests/, scripts/; run from <path-to-hwacha>/hwacha for the TypeScript app. Use `--budget 1500` to keep output small. After changing code run `graphify update .` in the folder you changed.
- Every sub-agent you spawn must be told these two rules too.

## Rules for every agent
1. Edit ONLY the files/folders your task names. Many agents run at once on this tree. Shared files are owned by exactly one task (listed in its prompt).
2. Do NOT `git commit`, `git add`, `git stash`, `git checkout`, or reset anything. The coordinator commits.
3. No placeholder or dead controls. Anything not done is absent, or disabled with a tooltip saying why.
4. Every button shows its name on hover: icon-only buttons use `IconButton` (prop `label`) or `Tooltip` from `src/components`; text buttons are covered automatically by `src/nitro/hoverNames.ts` but give a `title` when the text is ambiguous.
5. Must look native in all 5 themes (Light, Dark, Very Dark, Monokai, Catpuccin): use the existing CSS variables (grep `src/themes/light.css`), existing components (`src/components/*`), and existing echarts setup (`src/echartsSetup.ts`, `src/app/results/PlotPanel.tsx`). Compact, information-dense, scientific-IDE feel like desktop Iridium; no gradient cards, no oversized headings, no decorative animation.
6. Science honesty: never fabricate numbers; report failures; label heuristics as heuristics; "inconclusive" is a valid answer.
7. Leave ONE runnable check per non-trivial module: `tests/test_<module>.py` (plain asserts, `python3 tests/test_<module>.py`, call handlers with a fake ctx; see `tests/test_server.py` for the live-socket pattern) and/or a vitest next to TS logic.
8. You may dispatch your own sub-agents (Agent tool) for independent sub-parts of YOUR task, giving them the same file restrictions.
9. Final report: files changed, what works (with test output), what's deferred, anything a shared file needs.

## Message contracts

### Calibration (`calib.*`, module `server/features/calibration*.py`)
Problem (sent by UI, also the JSON export format):
```json
{"experiments":[{"id":"exp1","conditions":{"init([S1])":5},"time":[0,1,2],
   "observables":{"S1":{"expr":"S1","values":[..],"sd":[..]|null}}}],
 "parameters":[{"id":"k1","value":0.3,"lower":1e-3,"upper":10,"scale":"log10"|"lin","fit":true,"boundSource":"heuristic"|"user"}],
 "objective":"sse"|"wlsq"|"gauss_nll","method":"trf"|"lm"|"lbfgsb"|"nelder"|"de"|"dual_annealing"|"multistart"|"hybrid"|"ultra",
 "options":{"starts":20,"sampler":"lhs"|"sobol"|"random","seed":0,"maxiter":null,"local":"trf"}}
```
- `calib.parseData` {text, filename?, format?:"csv"|"tsv"|"json"} → {columns, rows, layout:"wide"|"long", timeColumn, notes[]}
- `calib.suggestMapping` {columns} → {mappings:[{column, target|null, confidence:0..1, reason}]}
- `calib.suggestParameters` {} → {parameters:[...as above with boundSource]}
- `calib.validate` {problem} → {ok, errors[], warnings[]}
- `calib.fit` {problem} → progress {iter, best, evals, start?} → result:
  `{status:"converged"|"maxiter"|"failed"|"cancelled", message, parameters:[{id,estimate,ci95:[lo,hi]|null,atBound}],
    cost, rmse, aic, bic, nEvals, nFailures, runtimeSec, conditionNumber, starts:[{cost,status}],
    trajectories:{expId:{time:[...], obsId:[...]}}, residuals:{expId:{obsId:[...]}}, antimony:"<model with estimates>"}`
- `calib.script` {problem} → {python:"..."} (standalone tellurium_nitro + scipy reproduction)

### Validation (`val.*`, modules `server/features/val_<tool>.py`, collector `server/features/validation.py`)
Each tool module exports `TOOL = {"id","name","question","inputs":["model"|"data"],"status":"prototype"|"proposed"|"port"}` and handler `val.<id>.run`.
Every `run` returns a Report:
```json
{"tool":"chronocell","verdict":"pass"|"fail"|"inconclusive"|"error","summary":"one sentence",
 "findings":[{"severity":"error"|"warning"|"info","message":"...","where":"reaction J1"|null,"evidence":{}}],
 "limitations":["..."],"runtimeSec":0.1}
```
`val.tools` {} → {tools:[TOOL...]} (collector). `val.runAll` {tools?:[ids], data?} → {reports:[Report]}.

### Pathway (`pathway.*`, module `server/features/pathway.py`)
- `pathway.graph` {} → {nodes:[{id,kind:"species"|"boundary"|"reaction",label,compartment,annotations:[{qualifier,uri}],x,y}], edges:[{source,target,role:"reactant"|"product"|"modifier",stoich}], drawing:{nodes,edges,labels,compartments,gradients,markers,background}}
  Node coordinates are centers in layout units. The drawing's node map uses model IDs, and its edge array follows the graph's edge order. Geometry can include a bounding box `{x,y,width,height}`, a curve of line or cubic segments `{start,end,basePoint1?,basePoint2?}`, Render styles, and shapes. Labels and compartments carry their own boxes.
- SBML import stores the original drawing packages in a base64 XML `/* @sbml-layout … */` comment after conversion to Antimony. The first layout is active. Existing `/* @layout … */` comments override node centers, and missing glyphs are placed automatically.
- `pathway.edit` {ops:[{op:"addSpecies"|"removeSpecies"|"renameSpecies"|"addReaction"|"removeReaction"|"setRateLaw"|"setValue"|"annotate"|"unannotate"|"setLayout", ...}]} → {antimony, diff:[...], validation:Report}
  Never applies to the editor itself; UI shows the diff and the user presses Apply.
- `pathway.validateEdit` {antimony} → Report (compiles, simulates briefly, checks dangling species, mass balance where annotated, runs fast val.* tools).
- `pathway.searchAnnotation` {query, db?:"chebi"|"uniprot"|"go"} → {results:[{uri,label,db}], offline:bool}
  `export.sbml` returns `{sbml}` with the current model's Layout and Render. COMBINE exports include the same drawing in `model.xml`.

### AI (`ai.*`, module `server/features/ai.py`)
- `ai.providers` {} → {providers:[{id:"claude-code"|"codex"|"anthropic-key"|"openai-key"|"local",name,available,path?,detail}], default:id}
  Default = installed Claude Code CLI, else Codex CLI, else an API key provider if a key was given, else none.
- `ai.skills` {} → {skills:[{name,description}], agent, layla:{ready,home,missing,install,script}}.
  The agent text has its frontmatter removed. To install the optional local router, run `scripts/setup-layla.sh` manually. The engine never downloads weights.
- `ai.router_test` {router:{provider:"layla"|"jev",key?}} → {ok:true,provider,ms,p:{[skill]:probability}} or {ok:false,provider?,error}.
  Uses the fixed request “simulate this model for 100 seconds.” Jev has a 10 s timeout for this test.
- `ai.chat` {provider, messages:[{role,content}], context:{antimony?,selection?,calibration?,validation?,pathway?}, apiKey?,model?,baseUrl?,conversationId?,session?,allowEdits?,router?:{enabled,provider:"layla"|"jev",key?,auto},maxEffort?,loadedSkills?:[name]}
  → progress {router:{auto:[[name,probability]],hint:[[name,probability]],ms,error?}}, {phase:title}, {delta:text}
  → {text,proposals:[{kind:"antimony",content,source?}],provider,skills:{auto,hint,ms,error?},session?,cancelled?}.

The system prompt combines the model-scientist definition, Hwacha's modeling instructions, and Skill access instructions. Claude Code and Codex run in a temporary project directory with `model.ant` and `CONTEXT.md` and can read the bundled Skills. Anthropic and OpenAI-compatible HTTP providers receive the model and Hwacha context in their system prompt and can use only the Skill text supplied in the prompt. Hints and selected indexes are appended to the latest user prompt. A loaded index points to references and does not count as reading them.

Routing defaults to off. Auto-load includes up to three indexes at probability 0.85 or higher. Other recommendations at 0.5 or higher are hints. Only a resumed CLI session uses `loadedSkills` to skip indexes already in that session. An unavailable or failing router leaves the provider prompt unchanged. Layla uses a warm worker with a 20 s deadline and restarts after a crash or timeout. Jev uses a 2 s timeout for normal routing.

Jev receives the latest message (up to 2,000 characters), loaded Skill names, recent message roles, whether a model is present, the step number, and Skill descriptions as questions at `https://api.typesafe.ai/v1/systemone`. The editor model and earlier message bodies are excluded from the routing request. The Jev key stays in memory in the app and travels in `router.key` to the engine, then only in the Jev POST authorization header.

Max Effort defaults to off. When enabled, fresh provider calls frame and plan the request, then check for precomputed results if numbers are needed. Validation failures can trigger diagnosis and up to two repairs. Interpretation and audit precede a final answer based on the workflow JSON. If the needed evidence is absent, the workflow can draft a script for the Scripts tab. The workflow itself runs no user code. Only the final answer streams reply text. Stop releases the turn even during routing or while waiting for the provider and skips any remaining stages. A router request already in flight can finish in the background.

AI output never applies itself. The UI shows proposals with a diff and an Apply button.

### Scripts (`script.*`, module `server/features/scripts.py`)
- `script.run` {code} → progress {stream:"stdout"|"stderr", text} → {exitCode, cancelled, publish?:{columns,rows}, model?:"antimony"}
  Runs `python3 -I` subprocess with `rr` (tellurium_nitro RoadRunner of the current model) and `te` preloaded; cancel kills it.

### MCP (`server/mcp_server.py`)
stdio JSON-RPC MCP server exposing selected `features.HANDLERS` + simulation as tools with JSON schemas. No shell tool. Model edits return proposals, never write files outside a chosen project dir.

## App bridge (AI drives the open Hwacha window like a person)

The MCP server (or any local client) asks the **running app** to do things through the engine server. Everything the
AI does is visible in the window and uses the same atoms/actions as clicks, so projects it creates appear in the app.

Wire protocol (all on ws://127.0.0.1:47137, same envelope as CONTRACTS above):
1. App registers: on every socket open, `src/nitro/bridge/` sends `{"type":"bridge.hello","id":n,"payload":{"client":"hwacha-app","version":1}}`. Server answers `{"ok":true}` and remembers that socket as *the app* (latest hello wins; drop it on close).
2. Caller → server: `{"type":"bridge.call","id":n,"payload":{"action":"<name>","args":{...},"timeoutSec":120}}`.
3. Server → app (push, not a reply): `{"bridge":<callId>,"action":"<name>","args":{...}}` where callId is a server-unique int.
4. App → server: `{"type":"bridge.reply","id":m,"payload":{"call":<callId>,"ok":true,"result":{...}}}` or `{"call":<callId>,"ok":false,"error":"..."}`. Server answers the reply itself with `{"ok":true}` and resolves step 2 with `data=result` or `errorMessage=error`.
5. No app registered → step 2 fails immediately with errorMessage `"The Hwacha app is not open. Open Hwacha.app (or run scripts/dev.sh and open the page) and try again."`. Timeout → errorMessage naming the action.
Optional progress: app may send `{"type":"bridge.progress","id":m,"payload":{"call":<callId>,"progress":{...}}}`; server forwards as progress on the step-2 request.
Cancel: caller sends `{"type":"cancel","id":n}` with its step-2 request id (the MCP server does on `notifications/cancelled`); server pushes `{"bridge":<callId>,"cancel":true}` to the app, which aborts that action (calibrate/validate/scripts/simulations stop; others finish) and still replies.

Actions (args → result). Every action returns JSON; numbers come from the engine; anything not done says so.
| action | args | result |
|---|---|---|
| app.status | {} | {project:{id,name}\|null, projectTab, resultsTab, leftPanel, theme, engine:"connected"} |
| projects.list | {} | {projects:[{id,name,updated}]} |
| projects.create | {name?, antimony?, sbml?, example?, biomodelsId?, simulate?:true} | {id,name} — opens it, like File > New (sbml: like Import File) |
| projects.open | {id? , name?} | {id,name} |
| projects.rename | {name} | {id,name} (active project) |
| projects.delete | {id, confirm:true} | {deleted:id} — refuses without confirm:true |
| projects.close | {} | {closed:{id,name}} — File > Close Project (saves first, deletes nothing) |
| model.get | {} | {antimony} |
| model.set | {antimony} | {ok, errors?} — replaces editor text (undoable in editor) |
| model.undo | {redo?} | {antimony, ok, errors?} — Cmd+Z / Cmd+Shift+Z in the editor; error when nothing to undo. Every apply and Copy to model is undoable the same way |
| examples.list / examples.load | {} / {name} | {examples:[names]} / {name} |
| biomodels.search / biomodels.open | {query} / {id} | {results:[{id,name}]} / {id,name} (opens as new project) |
| ui.show | {projectTab?:"Model"\|"Pathway"\|"Calibrate"\|"Validate"\|"Scripts", resultsTab?:"Plotting"\|"Text View"\|"3D"\|"Steady State", leftPanel?:"Time Course"\|"Steady State"\|"Parameter Scan"\|"History", sliders?:bool, chat?:bool, theme?:string} | app.status |
| sim.timeCourse | {start?,end?,points?,selections?,stochastic?,seed?,replicates?} | {columns:[...], rows:[[...]] (≤ 2000 rows, downsampled and says so), plotted:true} |
| sim.steadyState | {} | {concentrations, eigenValues, fluxControl, concentrationControl, elasticities, jacobian} |
| sim.scan | {parameter, start, end, points, log?, mode:"timeCourse"\|"steadyState", measure?} | {columns, rows} |
| sliders.set | {values:{id:number}} | {values, plotted:true} — moves sliders, re-simulates |
| sliders.reset | {ids?:[id]} | {values, plotted:true} — ids (default all) back to model values, re-simulates |
| sliders.copyToModel | {} | {antimony, ok, errors?} — the Copy to model button; undoable |
| calibrate.import | {csv, name?} | {experiment, mapping:[...]} — appears in Calibrate > Data |
| calibrate.data | {} / {id, mapping?:{column:target\|null}, conditions?:{key:number\|null}, exclude?:[row], missing?:"keepGaps"\|"dropMissingRows", undo?:true, rename?} / {id, remove:true, confirm:true} | {experiments:[{id,filename,timePoints,mapping,conditions,transforms}], removed?} — list / edit (all or nothing) / remove (Remove experiment; refuses without confirm:true) |
| calibrate.parameters | {parameters?:[{id,fit?,value?,lower?,upper?,scale?}], reset?:bool} | {parameters} — reset = Reset to suggested |
| calibrate.run | {preset?:"Quick"\|"Balanced"\|"Thorough"\|"Ultra", method?, objective?} | FitResult (contract above, minus trajectories) — shown in Calibrate > Results |
| calibrate.apply | {run?} | {antimony} — same as Apply to model (AI was asked by the user) |
| calibrate.export | {kind:"json"\|"trajectories"\|"script", run?} | {filename, text} — the Results step's Export JSON / trajectories CSV / Python script |
| validate.run | {tools?:[ids], csv?} | {reports:[Report]} — shown in Validate tab |
| pathway.graph / pathway.edit / pathway.apply / pathway.discard | {} / {ops} / {} / {} | graph / {diff, validation} pending in Pathway tab / {antimony} / {discarded:true} |
| scripts.list / scripts.save / scripts.run / scripts.read | {} / {name,code} / {name?,code?} / {name} | files / saved / {exitCode, output (≤ 20k chars), published?, proposedAntimony?} / {text\|image} |
| scripts.delete | {name, confirm:true} | {deleted:name} — the file list's Delete; refuses without confirm:true or for a name not in the folder |
| scripts.proposal | {decision:"apply"\|"discard"} | {antimony} / {discarded:true} — the Scripts tab's Apply / Discard; error when no proposal |
| export | {kind:"sbml"\|"antimony"\|"python"\|"sedml"\|"omex"\|"csv"} | {filename, text\|base64} |
