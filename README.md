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

### AI assistant
The chat under the editor uses **Claude Code** or **Codex** if either is installed on your Mac, and Hwacha finds it automatically. You can also use an Anthropic or OpenAI API key, or a local model (Ollama, LM Studio). Before the first message, Hwacha asks permission to send your model to that service. The assistant can explain, suggest and propose changes. Every proposal shows the change first and waits for **Apply**. It is told never to invent numbers; real numbers come from the simulator.

Move the chat beside the results with the dock button in its header, or hide it with ✕.

### Recording experiments in the model
As in Iridium, **Export → Record experiment** writes the current simulation settings into the model file as a comment (`@simulate`), so the experiment travels with the model.

### Export
SBML, Antimony, a Python/Tellurium script, SED-ML, a COMBINE archive (.omex), CSV, and plots as PNG or SVG.

### Use Hwacha from Claude Code or Codex (MCP)
Hwacha includes an MCP server, so an AI coding assistant can load models, simulate, fit and validate through the same engine. See [docs/MCP.md](docs/MCP.md).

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
