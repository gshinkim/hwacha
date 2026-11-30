# Hwacha: the window and its tabs

What each part of the app does. For downloads and building see [README.md](../README.md) and [RUN.md](RUN.md).

## The window

- **Menu bar.** File (New Project, Import File, Open from BioModels, Examples, Download as Antimony or SBML, Close Project), View (Sliders, Light Theme), Run (Simulate Time Course, Compute Steady State, Run Parameter Scan, Run Current Panel, Cancel Simulation), Export (Antimony, SBML, SED-ML, COMBINE archive, Python script) and Help (Antimony Reference, About).
- **Left panel.** The current task and its settings: Time Course, Steady State, Parameter Scan or History.
- **Centre.** The **Model** tab with the Antimony editor, and the tabs Pathway, Calibrate, Validate, Bifurcation and Assistant.
- **Right.** Results: **Plotting**, **Text View**, **3D** and **Steady State**. The 3D view draws a time course or scan as lines; drag to rotate, scroll to zoom.

Shortcuts (⌘ is Ctrl on Windows and Linux): ⌘↵ runs the current panel, ⌘. cancels, ⌘N new project, ⌘O import a file, ⌘S download as Antimony. In the editor, ⌘Z undoes and ⌘⇧Z or ⌘Y redoes.

## Projects

With no project open, **My Projects** lists your projects to open, rename or delete. A project is saved about once a second after a change. It keeps the model text, time course and scan settings, the plotted variables and X axis, the sliders and the run history. The Pathway, Calibrate, Validate, Bifurcation and Assistant tabs are not saved with it.

**Import File** reads Antimony or SBML. SBML is converted to Antimony; a Layout and Render drawing in it is kept for the Pathway tab. **Open from BioModels** searches BioModels by name, author or number and opens the model as a new project. It needs an internet connection.

## Simulating

- **Time Course.** Start, end and number of points. Tick **Stochastic (Gillespie)** for a stochastic run with a seed. **Always reset initial conditions** starts each run from the model's values.
- **Steady State.** Concentrations, eigenvalues, the Jacobian, scaled elasticities, and flux and concentration control coefficients. The 3D tab draws a control or Jacobian matrix as bars.
- **Parameter Scan.** One parameter over a range (linear or log) or a list of numbers, as time courses or steady states.
- **Sliders.** Add a slider for a parameter or initial value. Moving it re-runs the simulation. **Copy Slider Values to Model** writes the values into the model text.
- **History.** Earlier runs. Choosing one restores its model text and result.

Results can be saved as CSV (**Export CSV**) and the plot as PNG (**Export PNG**).

## Pathway

PathwayDesigner runs inside the tab and shows the model as a diagram. Edits stay in the diagram until **Apply to model**, which shows them as a diff to accept. **Reload diagram** redraws it from the model text.

## Calibrate

Four steps:

1. **Data.** Import CSV, TSV or JSON files, paste a table, or import a PEtab problem. Map columns to model ids and set conditions per experiment. Spreadsheet files are not read; save them as CSV first.
2. **Parameters.** Choose which values to fit, with bounds and a linear or log scale. **Reset to suggested** restores the suggested bounds, which are a heuristic.
3. **Run.** A preset (Quick, Balanced, Thorough, Ultra) or a method and objective by hand. **Stop** keeps the best parameters found so far.
4. **Results.** Fitted curves over the data, estimates with 95% intervals when available, cost, RMSE, AIC, AICc and BIC. **Apply to model** proposes the estimates as a diff. **Export JSON**, **Export CSV** and **Export Python script** save the result.

Methods and their limits are in [CALIBRATION.md](CALIBRATION.md).

## Validate

Pick checks and press **Run**. Checks that need data use the file you choose with **Choose data file**. Each report has a verdict (pass, fail, inconclusive or error), findings with evidence, and limitations. **Export JSON** saves every report.

| Check | What it looks at |
|---|---|
| BioProof | Linear conservation laws, in exact rational arithmetic. |
| BioReceipt | Contradictions among values, rules and assertions. |
| ModelMRI | Patterns in residuals between model and data. |
| BioBit | Whether measurements are redundant for predicting a target. Proposed method. |
| Check rate laws | Whether rate laws match known kinetic forms. |
| Structural checks | Dead species and reactions, unused parameters, negative values, stiffness. |

## Bifurcation

Choose a parameter and a range, then **Run bifurcation**. The run starts at the model's steady state and follows equilibria both ways or one way. The diagram marks stable and unstable branches and special points: folds, branch points, Hopf points and neutral saddles. **Switch at branch points** follows the crossing branch. **Export CSV** and **Export JSON** save the run. The contract is in [CONTRACTS.md](CONTRACTS.md).

## Assistant

Built only with the default `assistant` feature. Choose a provider: Claude Code, Codex, an Anthropic or OpenAI-compatible API key, or a local server on 127.0.0.1. Hwacha asks before the first message to each provider in a session. A message sends the conversation and, if **Include current model** is ticked, the model text. API keys stay in memory.

A changed model comes back as a proposal with a diff and **Apply to model**. Nothing is applied by itself. **Max Effort** plans, checks and audits an answer in several provider calls.

The **Skill router** recommends skills for each message. Layla runs on your computer after a one-time download of about 840 MB. Jev is hosted and needs a key. The router is off by default.

## Outside AI tools

`hwacha mcp` serves the engine to an outside AI client over stdio. It does not drive the open window. See [MCP.md](MCP.md).
