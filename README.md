# Hwacha <img width="150" height="100" alt="Crimson Triangle Sunburst Emblem" src="https://github.com/user-attachments/assets/315b9fe7-a5f5-4c71-9ff5-b3f74c57bc84" />

Hwacha is a Mac app for building and testing mathematical models of biological systems, such as chemical reactions, gene circuits and metabolic pathways. It is for scientists and students who want to write a model, see how it behaves, compare it with lab data and check whether it can be trusted.

If you opened this page from **Help > Help** in the app, this is the app's help page. Start with [Your first five minutes](#your-first-five-minutes).

## What you can do with it

- **Write a model as text.** You describe molecules and the reactions between them in Antimony, a short text language for reaction models. You can also import SBML, the standard file format for sharing such models.
- **Simulate it.** Press **Simulate** to see how the amounts change over time. You can also ask where the system settles if you wait long enough (its steady state).
- **Explore with sliders.** Drag a slider to change a rate or a starting amount and watch the plot update.
- **Fit the model to lab data.** Calibration adjusts the model's unknown numbers until its curves match your measurements as closely as possible.
- **Check the model.** **Validate** runs checks that look for mistakes such as molecules that can never be made or values that contradict each other.
- **See the pathway as a picture.** **Pathway** draws the network and lets you edit it there.
- **Run Python scripts** on the current model.
- **Ask an AI assistant** for help inside the app.
- **Let an outside AI tool drive the app.** Tools such as Claude Code can operate the open window through MCP (Model Context Protocol, a standard way for AI tools to use other programs).

Hwacha follows [Iridium](https://github.com/sys-bio/IridiumSimulator) from the Sauro Lab at the University of Washington, and its interface is a fork of WebIridium. It runs on [RoadRunner Nitro](https://github.com/gshinkimchi/libroadrunner_nitro), a simulation engine written in Rust.

## Get it running on a Mac

You need a Mac with Apple Silicon (M1 or later), macOS 13 or newer, and [Homebrew](https://brew.sh), which installs the other tools. Open the **Terminal** app and paste these blocks one at a time.

1. Install Python, Node and Rust (Rust builds the engine), plus Apple's command-line tools:

   ```sh
   brew install python node rust
   xcode-select --install   # skip if already installed
   ```

2. Download Tellurium Nitro and Hwacha side by side, then set up the engine. You only do this once. The simulation engine itself is built (with Rust) from the `libroadrunner_nitro` folder inside Hwacha; the `tellurium-nitro` download supplies only its Python layer.

   ```sh
   git clone https://github.com/gshinkimchi/tellurium-nitro.git
   git clone https://github.com/gshinkimchi/hwacha.git
   cd hwacha
   scripts/setup-engine.sh ../tellurium-nitro   # Hwacha's own Python, Nitro engine only (1-3 min)
   ```

3. Build the app and open it:

   ```sh
   (cd hwacha && npm ci)
   scripts/package-mac.sh
   open build/Hwacha.app
   ```

   The app is `build/Hwacha.app`, with the crimson triangle-and-rays icon. The first time, macOS may say it is from an unidentified developer. Right-click **Hwacha.app**, choose **Open**, then **Open** again.

To update later, run `git pull`, then `scripts/package-mac.sh` again. If the engine source (`libroadrunner_nitro`) or tellurium-nitro changed, run `scripts/setup-engine.sh ../tellurium-nitro` again too.

## Your first five minutes

On first launch, Hwacha creates a project called "Starter Project" with this small model. On later launches, it opens the project you changed most recently.

```
A -> B; k1*A
B -> C; k2*B
k1 = 0.35; k2 = 0.2
B = 0; C = 0
A = 10
```

It says: molecule A turns into B at a speed of `k1` times the amount of A, and B turns into C at a speed of `k2` times the amount of B. We start with 10 units of A and none of B or C.

1. Press **Simulate** on the left (or ⌘↵). The plot on the right shows A falling, B rising then falling, and C rising.
2. Below the editor are sliders for `k1` and `k2`. Drag one and watch the curves move. **Copy to model** writes the slider values into the model text.
3. Choose a bigger model from **Example Models:** at the bottom of the window. Choosing one replaces the open project's model and simulates it; the message that appears has an **Undo** button, and ⌘Z in the editor also brings your model back. You can also type in **Search BioModels** at the top right to find a published model and open it as a new project.
4. Press **Steady State** in the toolbar, then **Compute**, to see where the system settles and which reactions control it.

You do not need to save. Hwacha saves the project about a second after each change, and again when you close or switch projects, reload, hide the window or quit. This covers the model, settings, sliders, calibration data and fits, validation data and reports, the script draft and changes made by an AI through MCP. If a save fails, a message says "Project could not be saved", and a project that cannot be saved stays open instead of closing.

## Where to read more

- [docs/SPEC.md](docs/SPEC.md): the full guide to every feature, in plain language.
- [docs/RUN.md](docs/RUN.md): building, running, logs and launch options.
- [docs/CALIBRATION.md](docs/CALIBRATION.md): fitting models to data.
- [docs/MCP.md](docs/MCP.md): connecting an AI tool such as Claude Code or Codex.
- [docs/CONTRACTS.md](docs/CONTRACTS.md): the messages between the interface and the engine.
- **Help > Antimony Reference** in the app: the model language.

---

## Feature reference

### The window

| Area | What is there |
|---|---|
| Toolbar (top) | New model, import a model file, download Antimony, analysis panels, Scripts, History, AI assistant and the **Search BioModels** box. |
| Left | Settings for the current analysis: time range, number of points, which molecules to plot. |
| Centre | Your project's tabs: the model file, **Pathway**, **Calibrate**, **Validate**, **Scripts**. Sliders and the AI chat sit underneath. |
| Right | Results: **Plotting**, **Text View** (the numbers), **3D**, and **Steady State** tables. |
| Bottom | Example Models, engine status (green dot = Nitro is running), theme selector. |

### Projects

Write Antimony in **Model**, use a built-in example, or choose **File → Import File** for Antimony or SBML. Closing the active project returns you to the project list. Deleting a project asks for confirmation.

New projects are named "Starter Project", "Starter Project 2" and so on; a project an AI tool creates from model text without a name is called "Untitled", "Untitled 2" and so on. Loading an example replaces the open project's model as one undoable edit: press **Undo** in the message that appears, or ⌘Z in the model editor.

A project keeps the model, simulation and plot settings (including the X-axis variable and palette), run history, sliders, plot overlay datasets, calibration data and every fit run, validation reports with the Validation Data box and which checks are ticked, a staged pathway edit, the script draft with its file name and any pending proposal, and the AI chat (its conversations and the Pathway tab's chat). It does not keep which tabs were open or which Calibrate step you were on. A project shows only its own chats. The chat history that all projects shared before this is left in the window's storage and shows only when no project is open. Changes are saved about a second after they happen, and pending edits are saved when you close or switch a project, reload, or hide the window. If a save fails, a message says "Project could not be saved" (or "Project not closed: it could not be saved"), and the project stays open. A normal Mac quit waits for the save, with a timeout if the page is unresponsive. In a live app check, a project rename and model edit made 164 ms before quitting were both present after relaunch.

### Simulate

- **Time course** shows concentrations, fluxes, rates of change or parameter values over a chosen time grid. **Stochastic** uses Gillespie simulation (random individual reaction events) with a seed and optional replicates. Multiple replicates show the mean and standard deviation.
- **Steady state** reports concentrations, eigenvalues, Jacobian, elasticities and metabolic control coefficients. The **3D** tab draws the control coefficients as bars.
- **Parameter scan** varies one model value on a linear or log grid. View time-course families or steady-state responses.
- **Sliders** let you try parameter and initial values before using **Copy to model**. **History** restores the model text and result of a past run.
- **Results** includes 2D plots, tables, 3D trajectories and 3D control-coefficient bars. Adjust axes and the legend or overlay measurements from CSV. Clearing all plot overlays offers **Undo**.

RoadRunner Nitro is the default simulator and runs calibration. View settings also offer the inherited COPASI and libsbmlsim simulators.

### Pathway editor

Open **Pathway** for a network view of species, reactions and their links. Add or remove species and reactions, rename species, edit initial values and rate laws, and look up ChEBI, UniProt or GO annotations. Edits are staged with a diff and checks that include a short simulation. Choose **Apply to model** or **Discard**. The pathway chat can use the selected nodes as context.

### Calibrate (fit the model to lab data)

1. **Data** imports CSV, TSV, TXT, JSON or XLSX, or accepts a pasted table. Map columns to time and observables, set experiment conditions and review confidence on suggested mappings. Data transforms can be undone and the original table is retained.
2. **Parameters** selects values to fit, bounds and a linear or log scale. Suggested bounds are marked as heuristic.
3. **Run** offers Quick, Balanced, Thorough and Ultra presets or direct control over the method and objective. Watch the fit progress or cancel it.
4. **Results** shows fits over the observations, residuals, parameter estimates, local 95% confidence intervals when available, RMSE, AIC and BIC. Review estimates before **Apply to model**, or export JSON, a trajectories CSV or a reproduction script.

See [CALIBRATION.md](docs/CALIBRATION.md) for methods and presets. Measured speeds are under [For developers](#calibration-speed).

### Validate

Run all or selected checks in **Validate**. Each result gives a verdict, findings and limits. Paste a wide CSV or TSV for checks that need data.

| Check | What it checks |
|---|---|
| BioProof | Linear conservation laws of the reaction network using exact rational arithmetic. |
| BioReceipt | Contradictions among values, linear rules and stated assertions. |
| ChronoCell | Whether staggered measurements are compatible with a reachable state under the supported model assumptions. |
| ModelMRI | Patterns in residuals between the current model and observations. |
| BioBit (proposed) | Redundancy of measurements for predicting a target under its forecasting assumptions. |
| Rate law check | Whether reaction formulas match known kinetic forms and pass their checks. |
| Structural checks | Dead species and reactions, unused parameters, negative values and a stiffness heuristic. |

ChronoCell and the BioProof CLI are optional external tools under `HWACHA_DAVIDSON` (default `~/Desktop/davidson`). ChronoCell is loaded only when its check runs, and macOS still asks for permission if that folder is protected.

### Scripts

Open **Scripts** to write, import, save and run Python. The runner supplies `rr` (the current model), `te` (Tellurium Nitro) and `np` (NumPy). Publish a result to the Results pane with `publish(result)`, or stage a model proposal with `apply_model(text)`. The project file list can open scripts, preview outputs and delete files after confirmation. Python runs with your user permissions.

### AI assistant (inside the app)

The chat uses installed Claude Code or Codex, an Anthropic or OpenAI-compatible API, or a detected local model server. It asks for consent on the first send to each provider in the session. What it sends is your message, the earlier messages of the conversation and, unless you untick **Include current model as context**, the model text. The Pathway tab's chat also sends the names of the selected nodes. Calibration data, fit results and validation reports are not sent. ⌘↵ in the message box sends the message and does not start a simulation. Open or hide the chat with the toolbar's robot button or **View > Chat**. Model proposals have a reviewable diff and require **Apply to model**. Use the dock button to move the chat beside Results.

Optional **Max Effort**, off by default, uses multiple provider calls to plan, check evidence and audit a reply. It can draft a script for missing computations. Run the script yourself in **Scripts** to get the results.

Hwacha adapts the SB Modeling Agent's model-scientist definition and three skills: `tellurium`, `pathway-modeling` and `mca`. Chat settings offer two optional skill router providers, described under [Skill router](#skill-router).

### Recording experiments and export

**Export → Record experiment (@sim)** appends the start time, end time and point count as an `@simulate` comment. Use Cmd-Z in the model editor to undo any **Apply to model** or **Copy to model** edit.

Export Antimony, SBML, Python/Tellurium, SED-ML or a COMBINE archive (.omex). Download table results as CSV, 2D plots as PNG, SVG or PDF, and 3D plots as PNG or PDF.

## For AI tools (MCP)

Hwacha's MCP server exposes 39 `app_*` tools for the open window. Use them to manage projects, edit and undo or redo model text, load examples or BioModels entries, simulate, set or reset sliders, fit and validate models, stage or discard pathway edits, run scripts, and export. The tools can also edit or remove calibration experiments, export a fit, delete a script or output, apply or discard a script proposal, and close a project. Project deletion, script or output deletion and calibration experiment removal require `confirm: true`. Changes made this way are saved like changes made by hand.

Headless tools use their own model and engine session for batch simulation, fitting, validation, pathway proposals and exports. Their file operations are limited to the configured root. The visible Scripts workspace can run Python with your user permissions.

One MCP reply is capped at about 4 MB. If a result is too large, ask for fewer selections or fewer points.

On this Apple Silicon Mac running macOS 26, with the screen locked throughout, the live end-to-end MCP test passed 33 of 33 steps, a removal-and-restore check passed 33 of 33, and an undo check passed 11 of 11. Before the Mac shell's WebKit scheduling change, `app_status` timed out every time under screen lock. The macOS 13 fallback, minimised windows, windows hidden with Cmd-H and energy use remain unverified.

See [MCP setup and tool reference](docs/MCP.md) for Claude Code and Codex setup, the headless tools and cancellation, and the [product requirements document](docs/PRD.html) for the complete app-tool catalogue.

## For developers

| Folder | What it is |
|---|---|
| `hwacha/` | The user interface (React + TypeScript), a fork of [WebIridium](https://github.com/sys-bio/WebIridium). |
| `server/` | The Python engine server (WebSocket on `127.0.0.1:47137`) and feature modules in `server/features/`. |
| `server/mcp_server.py` | MCP server. |
| `packaging/macos/` | The native Mac window (Swift + WKWebView). |
| `scripts/` | `setup-engine.sh` makes Hwacha's Python environment, `package-mac.sh` builds the app, `dev.sh` runs it with live reload. |
| `tests/` | 20 Python test files. Run `python3 tests/test_<name>.py` for each module. |
| `docs/` | [RUN.md](docs/RUN.md), [CALIBRATION.md](docs/CALIBRATION.md), [MCP.md](docs/MCP.md), [CONTRACTS.md](docs/CONTRACTS.md), [BENCHMARKS.md](docs/BENCHMARKS.md), [PRD.html](docs/PRD.html). |

`setup-engine.sh [path/to/tellurium-nitro]` (default `~/Desktop/tellurium-nitro`) builds RoadRunner Nitro from this repository's `libroadrunner_nitro/` with cargo and installs only Tellurium Nitro's Python layer from the tellurium-nitro checkout, all in Hwacha's own Python environment and without libroadrunner. The packaged app serves its interface at http://127.0.0.1:47138/hwacha/ and runs the engine on `ws://127.0.0.1:47137`. See [RUN.md](docs/RUN.md) for the macOS 13 build-target check, the log location and launch options.

```sh
scripts/dev.sh                                  # engine + UI with hot reload at http://localhost:5173/hwacha
cd hwacha && npx tsc -b --noEmit && npx vitest run
for t in tests/test_*.py; do python3 "$t"; done
```

The recorded Python run passed all 19 files it covered under `tests/`. The TypeScript check passed, and Vitest passed 217 tests with 9 skipped across 60 passing files and 1 skipped file. The current frontend tree contains 61 Vitest files.

### Engine speed

A server-side fix cut steady state on a 500-species model from 520 ms to 424 ms, and a time course of 1000 points by 501 columns from 25 ms to 7 ms. Engine comparisons with libRoadRunner are in [BENCHMARKS.md](docs/BENCHMARKS.md).

### Calibration speed

Calibration batches candidate simulations in Rust when the model and selections support it. These are recorded wall times from one run per case on the same machine and in the same session, using synthetic, noise-free data and `tests/bench_calibration.py`.

| Model | Differential evolution | Multistart | Ultra |
|---|---:|---:|---:|
| 250 species | 48.0 s → 7.2 s | 4.5 s → 0.61 s | 64.6 s → 14.2 s |
| 500 species | 120.5 s → 17.6 s | 14.7 s → 1.66 s | 159.1 s → 33.8 s |

A single trust-region reflective fit ran at 0.93–0.96× the previous speed, and two-species multistart went from 21 ms to 28 ms. These runs do not establish a general speedup or global optimality.

Across three problems, the old and new calibration code gave identical estimates, costs and evaluation counts for `trf`, `lm`, `lbfgsb`, `nelder`, `dual_annealing` and `multistart`. For `de` and `hybrid`, the relative difference in estimates ranged from 7e-15 to 1.2e-3 because the population is now updated once per generation. `ultra` matched on two problems and reached the same cost with more evaluations on the third.

### Skill router

**Layla** is a local fine-tuned model. Install it separately with `scripts/setup-layla.sh` (about 1.8 GB on disk for the checked installation). **Jev** is hosted, requires a credential and is off by default. When used, Jev receives up to 2,000 characters of the latest message, loaded skill names, recent message roles, whether a model is present, the step number and skill descriptions. Editor model text and earlier message bodies are excluded from the routing request. Text pasted into the latest message is part of that message.

Through Hwacha's router, Layla matched the exact skill set on 20 of 59 labelled cases at a 0.5 threshold. The cases ship with the reference app in `backend/router-eval/cases.jsonl` and were written to evaluate Jev. Overall precision was 0.58 and recall was 0.86. Precision and recall were 0.39 and 1.00 for `mca`, 0.70 and 1.00 for `tellurium`, and 1.00 and 0.47 for `pathway-modeling`. Results were the same on CPU and GPU and regardless of question order, with question text identical to the reference app's. The reference app's README reports 0.971 exact-set accuracy for the same checkpoint on a different 173-case held-out set. That set is absent from the repository, so the reported result could not be reproduced here.

Layla recommended `mca` on 49 of the 59 requests and `tellurium` on 47, including plain requests such as exporting SBML. With routing enabled, extra skill text is added on most turns as hints or, with auto-load enabled, skill indexes. Relevant help is rarely missing, except that `pathway-modeling` is under-recommended. On successful routing calls Hwacha separately forces that recommendation for requests it recognizes as model-building or editing. Median prediction time was 98 ms. The first call took about 2 s.

## Known limitations

- The Mac bundle is ad-hoc signed. A crash or force quit can lose roughly the last second of edits before autosave.
- MCP app tools need a running Hwacha page. On macOS 14 or later the shell sets WebKit's `inactiveSchedulingPolicy` to `.none` so inactive web content can run. On macOS 13 it tries to disable visibility-based process suppression through a private WebKit setter when available. WebKit still manages hidden-page timers and rendering. If a call times out, unlock the Mac if needed and bring Hwacha to the front. Long calls may also need more than the default 120 seconds.
- The ChronoCell start-up hang is fixed in code. The old engine imported the optional package at start-up from a privacy-protected Desktop folder by default. With the ad-hoc signed app, each rebuild could trigger a new permission prompt. The import blocked the engine from listening until someone answered, which required unlocking the screen. The package now loads only when the validation tool runs, when macOS permission to read a protected folder is still required.
- In the [engine benchmarks](docs/BENCHMARKS.md), libRoadRunner timed out during matrix calculations. The large C API steady-state differences are solver- and model-specific. The benchmarked Python turbo path failed on the largest steady states before Hwacha's boundary-species workaround, strict mode reported no steady state on those models, and the 250-species steady states and time courses showed unresolved discrepancies against libroadrunner 2.11. Python model loading was slower with Nitro even though C API loading was faster.

## Credits and licence

- **Iridium** and **WebIridium** by the Sauro Lab, University of Washington. Upstream work was supported by NIH/NIBIB grant P41EB023912. Hwacha is an independent fork and is not endorsed by the upstream authors or funders.
- **RoadRunner Nitro** and **Tellurium Nitro** by [gshinkimchi](https://github.com/gshinkimchi).
- **libRoadRunner**, **Antimony** and **Tellurium** from sys-bio.

**Licence status:** desktop Iridium is MIT. The repository records no published licence for the WebIridium interface. Keep this repository private and obtain a licence or written permission before sharing or publishing Hwacha.
