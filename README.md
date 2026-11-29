# Hwacha <img width="150" height="100" alt="Crimson Triangle Sunburst Emblem" src="https://github.com/user-attachments/assets/315b9fe7-a5f5-4c71-9ff5-b3f74c57bc84" />


Hwacha is a Mac app for building and testing models of biological systems: chemical reactions, gene circuits, metabolic pathways. You write the model in a few lines of text, press **Simulate**, and see how every molecule changes over time. Drag a slider and the plot answers immediately.

It is a new version of [Iridium](https://github.com/sys-bio/IridiumSimulator) from the Sauro Lab at the University of Washington, running on [RoadRunner Nitro](https://github.com/gshinkimchi/libroadrunner_nitro), a faster simulation engine. It keeps Iridium's layout and adds tools for fitting models to lab data, checking that a model is trustworthy, editing the pathway as a picture, running Python, and asking an AI assistant for help.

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

2. Download Tellurium Nitro (it includes the source of the Nitro engine):

   ```sh
   git clone https://github.com/gshinkimchi/tellurium-nitro.git
   ```

3. Download Hwacha and build the app:

   ```sh
   git clone https://github.com/gshinkimchi/hwacha.git
   cd hwacha
   scripts/setup-engine.sh ../tellurium-nitro   # Hwacha's own Python: Nitro engine only, no libroadrunner (1-3 min)
   (cd hwacha && npm ci)
   scripts/package-mac.sh
   open build/Hwacha.app
   ```

   The first time, macOS may say the app is from an unidentified developer. Right-click **Hwacha.app**, choose **Open**, then **Open** again.

To update later: `git pull`, then run `scripts/package-mac.sh` again. After updating tellurium-nitro, run `scripts/setup-engine.sh` again too.

Hwacha runs every simulation on RoadRunner Nitro. `setup-engine.sh` puts its Python in `~/Library/Application Support/Hwacha/python` and leaves libroadrunner out on purpose, so nothing can quietly fall back to it.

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

MCP (Model Context Protocol) is a standard way for an AI assistant to use an app's tools. Hwacha comes with an MCP server, so Claude Code or Codex can work inside Hwacha the way you would: create a project, type a model, press Simulate, move sliders, fit data, and run the checks.

You ask in plain words. The assistant picks the tools. When Hwacha.app is open, everything happens in its window, so you can watch it work and take over at any time.

### Set it up

On the Mac where Hwacha was built, this is already done: both Claude Code and Codex have a server called `hwacha`.

On another Mac, install Hwacha first. Then run these two lines once in Terminal. Replace `<path-to-hwacha>` with the folder you cloned Hwacha into.

```sh
claude mcp add --scope user hwacha -- "$HOME/Library/Application Support/Hwacha/python/bin/python3" <path-to-hwacha>/server/mcp_server.py --root "$HOME/Library/Application Support/Hwacha/projects"
codex mcp add hwacha -- "$HOME/Library/Application Support/Hwacha/python/bin/python3" <path-to-hwacha>/server/mcp_server.py --root "$HOME/Library/Application Support/Hwacha/projects"
```

You only need the line for the assistant you use. Check it with `claude mcp list` (it should say **Connected**) or `codex mcp list`. Then open **Hwacha.app** and start a new Claude Code or Codex session.

### What the AI can do

Tools whose names start with `app_` work in the open Hwacha window. The results appear on screen, exactly as if you had clicked. The requests in the right-hand column are examples of what you could type to Claude or Codex. You do not need to name the tool.

**Projects**
| Tool | What it does | You could ask |
|---|---|---|
| `app_status` | Says which project, tab and panel are open. | "What's open in Hwacha right now?" |
| `app_projects_list` | Lists your saved projects. | "Show me my Hwacha projects." |
| `app_projects_create` | Makes a new project and opens it, like File > New. It can start blank, from model text, from an example or from a BioModels id. | "Make a new project called Glycolysis test with a three-step pathway." |
| `app_projects_open` | Opens a project by name or id. | "Open my Lac operon project." |
| `app_projects_rename` | Renames the open project. | "Rename this project to Draft 2." |
| `app_projects_delete` | Deletes a project for good. It is refused unless the request confirms it. | "Delete the E2E test project, yes I'm sure." |

**Model**
| Tool | What it does | You could ask |
|---|---|---|
| `app_model_get` | Reads the model text in the editor. | "Explain what this model does." |
| `app_model_set` | Replaces the model text, as if you typed it, and reports any errors. You can undo it in the editor. | "Add a degradation reaction for B with rate 0.1." |

**Examples and BioModels**
| Tool | What it does | You could ask |
|---|---|---|
| `app_examples_list` | Lists the built-in example models. | "Which example models does Hwacha have?" |
| `app_examples_load` | Loads an example into the editor, like Examples > name. | "Load the Lorenz attractor example." |
| `app_biomodels_search` | Searches the BioModels database. | "Find published glycolysis models on BioModels." |
| `app_biomodels_open` | Downloads a BioModels model and opens it as a new project. | "Open BIOMD0000000012 as a new project." |

**Simulate**
| Tool | What it does | You could ask |
|---|---|---|
| `app_sim_time_course` | Runs a time course and plots it. It can also run stochastic simulations with replicates. | "Simulate from 0 to 50 with 500 points." |

**Sliders**
| Tool | What it does | You could ask |
|---|---|---|
| `app_sliders_set` | Moves sliders and re-simulates, like dragging them. | "Set k2 to 0.5 and show me the plot." |
| `app_sliders_copy_to_model` | Writes the current slider values into the model text. | "Keep these slider values in the model." |

**Steady state and control**
| Tool | What it does | You could ask |
|---|---|---|
| `app_sim_steady_state` | Finds the steady state and shows it in the Steady State tab, with eigenvalues, Jacobian, elasticities and control coefficients. | "Is this system stable, and which reaction controls the flux?" |

**Parameter scan**
| Tool | What it does | You could ask |
|---|---|---|
| `app_sim_scan` | Sweeps one parameter in the Parameter Scan panel and plots the result, as time courses or steady states. | "Scan k1 from 0.01 to 10 on a log scale and plot the steady state of B." |

**Calibrate (fit the model to data)**
| Tool | What it does | You could ask |
|---|---|---|
| `app_calibrate_import` | Loads a data table into Calibrate > Data and suggests which column matches which species. The assistant passes the table as text, so it reads the file first. | "Use the data in run3.csv for calibration." |
| `app_calibrate_parameters` | Shows or changes which parameters are fitted, with their ranges and scale. | "Fit only k1 and k2, between 0.001 and 10." |
| `app_calibrate_run` | Runs a fit (Quick, Balanced, Thorough or Ultra, or a named method) and shows estimates, confidence intervals, cost and AIC/BIC in Calibrate > Results. | "Fit the model with Balanced and tell me how sure we can be." |
| `app_calibrate_apply` | Writes the fitted values into the model, the same as pressing Apply. | "Apply that fit to the model." |

**Validate**
| Tool | What it does | You could ask |
|---|---|---|
| `app_validate_run` | Runs the checks in the Validate tab (BioProof, BioReceipt, ChronoCell, ModelMRI, BioBit, rate laws, structure), or only the ones you name. | "Check this model for contradictions and dead reactions." |

**Pathway**
| Tool | What it does | You could ask |
|---|---|---|
| `app_pathway_graph` | Reads the network shown in the Pathway tab: species, reactions and links. | "Which species have no reaction producing them?" |
| `app_pathway_edit` | Stages edits as a reviewable change in the Pathway tab. Nothing changes yet. | "Add an inhibitor of J1 and show me the change." |
| `app_pathway_apply` | Applies the staged change to the model, like pressing Apply. | "Looks good, apply it." |

**Scripts**
| Tool | What it does | You could ask |
|---|---|---|
| `app_scripts_list` | Lists the project's Python scripts and the files they made. | "What scripts does this project have?" |
| `app_scripts_save` | Saves a Python script in the Scripts tab. | "Write a script that scans k1 and saves a CSV." |
| `app_scripts_run` | Runs a saved script, or new code, in the Scripts tab. You see the code and its output. | "Run that script." |
| `app_scripts_read` | Reads a script, or an image a script produced. | "Show me the plot the script saved." |

**Export**
| Tool | What it does | You could ask |
|---|---|---|
| `app_export` | Exports the open project as SBML, Antimony, a Python script, SED-ML, a COMBINE archive (.omex) or CSV results. | "Export this model as SBML." |

**Window**
| Tool | What it does | You could ask |
|---|---|---|
| `app_ui_show` | Switches project tabs, results tabs and left panels, shows or hides the sliders and the chat, and changes the theme. | "Show me the 3D view in dark mode." |

**Without the app open (headless tools)**

These tools run the same engine in the background. They work when Hwacha.app is closed, and their results do not appear in the window. They hold their own model, separate from the window. Use them for batch work, or when you only want numbers. Files they read or write must be in the projects folder.

| Tool | What it does | You could ask |
|---|---|---|
| `load_model`, `get_model` | Loads a model from text or from an Antimony or SBML file in the projects folder, or reads back the loaded one. | "Without opening Hwacha, load model.xml from my projects folder." |
| `inspect_model`, `model_info` | Lists species, reactions, parameters and the stoichiometry matrix. | "How many reactions does this model have?" |
| `simulate` | Runs a time course and returns the numbers. | "Simulate it to t=100 and tell me the peak of B." |
| `steady_state`, `mca` | Finds the steady state, or only the control coefficients and elasticities. | "Give me the flux control coefficients." |
| `parameter_scan` | Sweeps one parameter, as steady states or time courses. | "How does steady-state C change as k2 goes from 0.1 to 1?" |
| `import_dataset`, `calib_parse_data`, `calib_suggest_mapping` | Reads a CSV, TSV, JSON or Excel file and suggests how its columns match the model. | "Read data.xlsx and tell me which columns match the model." |
| `calib_suggest_parameters` | Suggests which parameters to fit and starting ranges. | "Which parameters should I fit?" |
| `validate_calibration_problem`, `calib_validate` | Checks a fitting setup for mistakes before running it. | "Is this fit set up correctly?" |
| `run_local_fit`, `run_multistart_fit`, `run_global_fit`, `run_hybrid_fit`, `calib_fit` | Fits parameters with a local, multistart, global or hybrid method. | "Run a multistart fit with 20 starts in the background." |
| `get_fit_results` | Returns the results of an earlier fit from the same session. | "Show the results of the last fit." |
| `propose_parameter_update` | Writes the model text with new parameter values and shows the difference. It saves a file only when asked. | "Show me the model with the fitted values, but don't save it." |
| `export_calibration_problem`, `calib_script` | Saves the fitting setup as JSON, or as a Python script that reproduces the fit. | "Save this fit as a script I can rerun." |
| `val_tools`, `val_run_all` | Lists the validation checks, or runs them all. | "Run every validation check." |
| `val_bioproof_run`, `val_bioreceipt_run`, `val_chronocell_run`, `val_modelmri_run`, `val_biobit_run`, `val_ratelaws_run`, `val_structure_run` | Runs one validation check. | "Only check the rate laws." |
| `pathway_graph`, `pathway_edit`, `pathway_validate_edit` | Reads the network, or proposes and checks an edit. The edit comes back as a proposal and is never applied. | "Propose adding a feedback loop from C to J1." |
| `pathway_search_annotation`, `pathway_suggest_annotations` | Looks up ChEBI, UniProt or GO terms for species. | "Suggest ChEBI annotations for my species." |
| `export_sbml`, `export_python`, `export_sedml`, `export_omex`, `export_metadata_parse` | Exports SBML, Python, SED-ML or a COMBINE archive, or reads export metadata. | "Make a COMBINE archive of this model." |
| `core_ping` | Checks that the engine answers. | "Is the Hwacha engine working?" |

[docs/MCP.md](docs/MCP.md) lists every tool with its inputs.

### Limits and safety
- The `app_` tools need Hwacha.app to be open. If it is closed, the assistant is told to ask you to open it. The headless tools work without it.
- If Hwacha is open in more than one window (for example the app and a browser tab from `scripts/dev.sh`), the assistant works in the window you clicked into last.
- The assistant can read and write files only inside `~/Library/Application Support/Hwacha/projects`. It has no tool to run shell commands. It can run Python through the Scripts tab (`app_scripts_run`), and that Python runs with your user permissions, the same as a script you run yourself. You see the code and its output in the Scripts tab. If you don't want the assistant running code, don't ask it to run scripts, or turn off `app_scripts_run` in your MCP client's tool settings.
- Deleting a project needs an explicit confirmation in the request. Without it, the server refuses before the app is reached.
- Every number the tools return comes from the simulation engine. If the assistant quotes a number, ask which tool produced it.
- A fit that converges has met the optimizer's criteria. That does not prove it found the best possible answer (the global optimum), and Hwacha never claims it did.
- Long fits can run past the default two-minute wait. Ask for a longer wait with Thorough or Ultra.
- Your model text goes to the AI provider you use (Anthropic for Claude, OpenAI for Codex), like any message to them.
- To check the whole path for real, open Hwacha.app, click into its window, and run `python3 tests/e2e_mcp_app.py`. It creates two test projects, uses every feature like a person would, and deletes them again.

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
