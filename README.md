# Hwacha

Hwacha is a Mac app for building and testing models of biological systems: chemical reactions, gene circuits, metabolic pathways. You write the model in a few lines of text, press **Simulate**, and see how every molecule changes over time. Drag a slider and the plot answers immediately.

It is a new version of [Iridium](https://github.com/sys-bio/IridiumSimulator) from the Sauro Lab at the University of Washington, running on [RoadRunner Nitro](https://github.com/gshinkim/libroadrunner_nitro), a faster simulation engine. It keeps Iridium's layout and adds tools for fitting models to lab data, checking that a model is trustworthy, editing the pathway as a picture, running Python, and asking an AI assistant for help.

The name comes from the hwacha (화차), a Joseon-era cart that fired a hundred rocket-arrows at once. Hwacha does the same with simulations: fitting a model to data means running it hundreds of times, and Nitro is built to do that quickly.

## What you need

- A Mac with Apple Silicon (M1 or later) and macOS 13 or newer.
- [Homebrew](https://brew.sh), which installs the other tools.
- About 15 minutes for the first setup.

## Install

Open the **Terminal** app and paste these lines one block at a time.

1. Install Python, Node and Rust (Rust builds the Nitro engine):

   ```sh
   brew install python node rust
   xcode-select --install   # Apple's command-line tools; skip if already installed
   ```

2. Install the Nitro engine and Tellurium Nitro for Python:

   ```sh
   python3 -m pip install --break-system-packages git+https://github.com/gshinkim/libroadrunner_nitro.git
   git clone https://github.com/gshinkim/tellurium-nitro.git
   cd tellurium-nitro && python3 -m pip install --break-system-packages . && cd ..
   python3 -m pip install --break-system-packages numpy scipy pandas websockets
   ```

3. Download Hwacha and build the app:

   ```sh
   git clone https://github.com/gshinkim/hwacha.git
   cd hwacha
   (cd hwacha && npm ci)
   scripts/package-mac.sh
   open build/Hwacha.app
   ```

   The first time, macOS may say the app is from an unidentified developer. Right-click **Hwacha.app**, choose **Open**, then **Open** again.

To update later: `git pull`, then run `scripts/package-mac.sh` again.

## A five-minute tour

Hwacha opens with a small model already in the editor:

```
A -> B; k1*A
B -> C; k2*B
k1 = 0.35; k2 = 0.2
A = 10
```

This says: molecule A turns into B at a speed of `k1` times the amount of A, and B turns into C at a speed of `k2` times the amount of B. We start with 10 units of A.

1. Press **Simulate** on the left (or ⌘↵). The plot on the right shows A falling, B rising then falling, and C rising.
2. Below the editor are **sliders** for `k1` and `k2`. Drag one and watch the curves move.
3. Pick something bigger from **Example Models** at the bottom of the window, or type a name like `glycolysis` into **Search BioModels** at the top right to download a published model.
4. Press the **Steady State** button in the toolbar, then **Compute**, to see where the system settles and which reactions control it. The **3D** tab draws those control coefficients as bars.

Hover over any button to see what it does.

## The window

| Area | What is there |
|---|---|
| Toolbar (top) | New, Open, Save. Time course, Steady state, Parameter scan, Run. Pathway, Calibrate, Validate, Scripts. Sliders, History, AI assistant. BioModels search. |
| Left | Settings for the current analysis: time range, number of points, which molecules to plot. |
| Centre | Your project's tabs: the model file, **Pathway**, **Calibrate**, **Validate**, **Scripts**. Sliders and the AI chat sit underneath. |
| Right | Results: **Plotting**, **Text View** (the numbers), **3D**, and **Steady State** tables. |
| Bottom | Example Models, engine status (green dot = Nitro is running), theme (light, dark or follow the system). |

## Features

### Simulate
- **Time course**: how every species changes over time. Choose any mix of species, reaction rates, rates of change and parameters to plot.
- **Stochastic (Gillespie)**: random, molecule-by-molecule simulation for small copy numbers. Turn it on in the Time Course panel.
- **Steady state**: where the system settles, with eigenvalues (is it stable?), the Jacobian, and metabolic control analysis (which reaction controls which flux and concentration).
- **Parameter scan**: sweep one value over a range and see how the result changes, as a fan of curves or a dose-response curve.
- **Sliders**: every parameter gets one. The range adjusts itself around the current value.
- **3D plots**: time courses as 3D lines, control coefficients as 3D bars.
- **Plot controls**: autoscale, axis limits, legend, overlay your own CSV data, export as PNG or SVG.

### Pathway editor
Draws the model as a network: circles are molecules, small squares are reactions. Click a node to rename it, change its starting amount or rate law, or attach a database identifier (ChEBI, UniProt, GO; Hwacha searches the databases for you). Add or delete species and reactions. Every edit is checked first (does it still compile and simulate?) and shown as a list of changes; nothing touches your model until you press **Apply**. The pathway has its own AI chat that knows which nodes you selected.

### Calibrate (fit the model to lab data)
1. **Data**: load a CSV, TSV, Excel or JSON file, or paste a table. Hwacha guesses which column is time and which columns match which molecules, and shows how sure it is. Original data is never changed; any clean-up step is listed and can be undone.
2. **Parameters**: choose which values to fit and their allowed ranges. Suggested ranges are marked as guesses.
3. **Run**: Quick, Balanced or Thorough, or choose the method yourself (local, multistart, global, hybrid). A live chart shows progress; **Cancel** stops it.
4. **Results**: fitted curves over your data, residuals, parameter estimates with 95% confidence intervals (only when the data actually pins them down), and fit statistics (RMSE, AIC, BIC). **Apply to model** shows the changes before writing them. Export the whole fit as JSON, CSV or a Python script that reproduces it.

Hwacha never claims it found the best possible fit; it reports what it found and how sure it can be.

### Validate (is the model trustworthy?)
Each check answers one question and says **pass**, **fail** or **inconclusive**, along with its limits.

| Check | Question it answers |
|---|---|
| BioProof | Which totals (like A + B + C) can never change? Proven exactly, not just observed. |
| BioReceipt | Do any of the model's numbers and rules contradict each other? Which ones? |
| ChronoCell | Can measurements taken at different times describe one real state of the system? |
| ModelMRI | When the model and data disagree, is it noise or a pattern? |
| BioBit (experimental) | Which measurements are redundant for predicting another one? |
| Rate law check | Is each reaction's formula a correctly written known rate law (Michaelis-Menten, Hill, ...)? |
| Structural checks | Dead species, unused parameters, negative values, stiffness. |

ChronoCell, BioProof, BioReceipt, ModelMRI and BioBit come from separate research projects. Read each check's listed limitations before relying on it.

### Scripts
Write Python that runs against the current model. `rr` is the model, `te` is Tellurium Nitro, `np` is NumPy. `publish(result)` plots a result in the Results pane and `apply_model(text)` proposes a new model. Scripts run on your computer with your permissions, so only run code you trust.

### AI assistant (inside the app)
The chat under the editor uses **Claude Code** or **Codex** if either is installed on your Mac, and Hwacha finds it automatically. You can also use an Anthropic or OpenAI API key, or a local model (Ollama, LM Studio). Before the first message, Hwacha asks permission to send your model to that service. The assistant can explain, suggest and propose changes. Every proposal shows the change first and waits for **Apply**. It is told never to invent numbers; real numbers come from the simulator.

Move the chat beside the results with the dock button in its header, or hide it with ✕.

### Recording experiments in the model
As in Iridium, **Export → Record experiment** writes the current simulation settings into the model file as a comment (`@simulate`), so the experiment travels with the model.

### Export
SBML, Antimony, a Python/Tellurium script, SED-ML, a COMBINE archive (.omex), CSV, and plots as PNG or SVG.

## Let an AI use Hwacha for you (MCP)

MCP (Model Context Protocol) is a standard way for an AI assistant to use an app's tools. Hwacha comes with an MCP server, so Claude Code or Codex can work inside Hwacha the way you would: create a project, type a model, press Simulate, move sliders, fit data, and run the checks. Everything happens in your open Hwacha window, so you can watch it work and take over at any time.

### Set it up

On the Mac where Hwacha was built, this is already done. On another Mac, after installing Hwacha, run once in Terminal (replace `<path-to-hwacha>` with where you cloned it):

```sh
claude mcp add --scope user hwacha -- /opt/homebrew/bin/python3 <path-to-hwacha>/server/mcp_server.py --root "$HOME/Library/Application Support/Hwacha/projects"
codex mcp add hwacha -- /opt/homebrew/bin/python3 <path-to-hwacha>/server/mcp_server.py --root "$HOME/Library/Application Support/Hwacha/projects"
```

Check it with `claude mcp list` (it should say **Connected**) or `codex mcp list`. Then open **Hwacha.app** and ask the assistant in plain words.

### What the AI can do

Tools whose names start with `app_` work in the open Hwacha window: the results appear on screen, exactly as if you had clicked. Example requests are things you could type to Claude or Codex.

**Projects**
| Tool | What it does | You could ask |
|---|---|---|
| `app_status` | Says which project, tab and panel are open. | "What's open in Hwacha right now?" |
| `app_projects_list` | Lists your saved projects. | "Show me my Hwacha projects." |
| `app_projects_create` | Makes a new project (blank, from your model text, an example or a BioModels id) and opens it. | "Make a new project called Glycolysis test with a three-step pathway." |
| `app_projects_open` | Opens a project by name or id. | "Open my Lac operon project." |
| `app_projects_rename` | Renames the open project. | "Rename this project to Draft 2." |
| `app_projects_delete` | Deletes a project. Refuses unless the request confirms it. | "Delete the E2E test project, yes I'm sure." |

**Model, examples and BioModels**
| Tool | What it does | You could ask |
|---|---|---|
| `app_model_get` | Reads the model text in the editor. | "Explain what this model does." |
| `app_model_set` | Replaces the model text, as if you typed it. You can undo it in the editor. | "Add a degradation reaction for B with rate 0.1." |
| `app_examples_list`, `app_examples_load` | Lists or loads the built-in example models. | "Load the Lorenz attractor example." |
| `app_biomodels_search`, `app_biomodels_open` | Searches BioModels and opens a model as a new project. | "Find a published glycolysis model and open it." |

**Simulate and explore**
| Tool | What it does | You could ask |
|---|---|---|
| `app_sim_time_course` | Runs a time course and plots it (optionally stochastic, with replicates). | "Simulate 0 to 50 with 500 points." |
| `app_sim_steady_state` | Finds the steady state with eigenvalues, Jacobian and control coefficients, shown in the Steady State tab. | "Is this system stable, and which reaction controls the flux?" |
| `app_sim_scan` | Sweeps one parameter and plots the result. | "Scan k1 from 0.01 to 10 on a log scale and plot the peak of B." |
| `app_sliders_set` | Moves sliders and re-simulates. | "Set k2 to 0.5 and show me the plot." |
| `app_sliders_copy_to_model` | Writes the slider values into the model. | "Keep these slider values in the model." |

**Calibrate, validate, pathway, scripts**
| Tool | What it does | You could ask |
|---|---|---|
| `app_calibrate_import` | Loads a data table into Calibrate and maps columns to the model. | "Use the data in ~/Downloads/run3.csv." |
| `app_calibrate_parameters` | Chooses which parameters to fit and their ranges. | "Fit only k1 and k2, between 0.001 and 10." |
| `app_calibrate_run` | Runs a fit (Quick, Balanced, Thorough or Ultra) and shows the results with confidence intervals. | "Fit the model with Ultra and tell me how sure we can be." |
| `app_calibrate_apply` | Writes the fitted values into the model, the same as pressing Apply. | "Apply that fit." |
| `app_validate_run` | Runs the checks (BioProof, BioReceipt, ChronoCell, ModelMRI, BioBit, rate laws, structure). | "Check this model for contradictions and dead reactions." |
| `app_pathway_graph`, `app_pathway_edit`, `app_pathway_apply` | Reads the network, proposes edits shown as a reviewable change in the Pathway tab, and applies them. | "Add an inhibitor of J1 and show me the change before applying it." |
| `app_scripts_list`, `app_scripts_save`, `app_scripts_run`, `app_scripts_read` | Manages and runs Python scripts in the project's folder. | "Write a script that scans k1 and saves a CSV, then run it." |
| `app_export` | Exports SBML, Antimony, Python, SED-ML, a COMBINE archive or CSV. | "Export this as SBML." |
| `app_ui_show` | Switches tabs and panels, shows or hides sliders and chat, changes the theme. | "Show me the 3D view in dark mode." |

**Without the app open**
The tools without the `app_` prefix (`load_model`, `simulate`, `steady_state`, `mca`, `parameter_scan`, `import_dataset`, `run_local_fit`, `run_multistart_fit`, `run_global_fit`, `run_hybrid_fit`, `get_fit_results`, `validate_calibration_problem`, `export_calibration_problem`, `propose_parameter_update`, plus every engine feature by name such as `val_run_all` or `calib_fit`) run the same engine in the background. Use them for batch work. Their results do not appear in the window. See [docs/MCP.md](docs/MCP.md).

### Limits and safety
- The `app_` tools need Hwacha.app to be open. If it is closed, the assistant is told to ask you to open it.
- The assistant can read and write files only inside `~/Library/Application Support/Hwacha/projects`. It has no tool to run shell commands.
- Deleting a project needs an explicit confirmation in the request.
- Every number comes from the simulation engine. Fits never claim to have found the best possible answer.
- Your model text goes to the AI provider you use (Anthropic for Claude, OpenAI for Codex), like any message to them.

## For developers

| Folder | What it is |
|---|---|
| `hwacha/` | The user interface (React + TypeScript), a fork of [WebIridium](https://github.com/sys-bio/WebIridium). |
| `server/` | The Python engine server (WebSocket on `127.0.0.1:47137`) and feature modules in `server/features/`. |
| `server/mcp_server.py` | MCP server. |
| `packaging/macos/` | The native Mac window (Swift + WKWebView). |
| `scripts/` | `package-mac.sh` builds the app, `dev.sh` runs it with live reload. |
| `tests/` | `python3 tests/test_<name>.py` for each module. |
| `docs/` | [RUN.md](docs/RUN.md), [CALIBRATION.md](docs/CALIBRATION.md), [MCP.md](docs/MCP.md), [CONTRACTS.md](docs/CONTRACTS.md) (how the UI and server talk). |

```sh
scripts/dev.sh                                  # engine + UI with hot reload at http://localhost:5173
cd hwacha && npx tsc -b --noEmit && npx vitest run
for t in tests/test_*.py; do python3 "$t"; done
```

## Credits and licence

- **Iridium** and **WebIridium** by the Sauro Lab, University of Washington. Upstream work was supported by NIH/NIBIB grant P41EB023912. Hwacha is an independent fork and is not endorsed by the upstream authors or funders.
- **RoadRunner Nitro** and **Tellurium Nitro** engine.
- **libRoadRunner**, **Antimony** and **Tellurium** from sys-bio.

**Licence status:** desktop Iridium is MIT. WebIridium, which the `hwacha/` interface is built on, has **no licence file** upstream, so its code is all rights reserved by its authors until they add one. Keep this repository private, and ask the Sauro Lab for a licence (or written permission) before sharing or publishing Hwacha. The new code in `server/`, `packaging/`, `scripts/`, `tests/` and `hwacha/src/nitro/` is the author's own.
