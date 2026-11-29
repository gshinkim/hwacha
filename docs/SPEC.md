# Hwacha: specification and user guide

This document describes what Hwacha is, what every part of it does, and how to carry out each task step by step. It is written for someone who has never used the program and may not know the field. Read it from top to bottom once, then use the contents list to come back to a section.

## Contents

1. [What Hwacha is](#1-what-hwacha-is)
2. [What you need, and starting the app](#2-what-you-need-and-starting-the-app)
3. [A first session](#3-a-first-session)
4. [The window](#4-the-window)
5. [Projects](#5-projects)
6. [Writing a model](#6-writing-a-model)
7. [Simulating](#7-simulating)
8. [Reading the results](#8-reading-the-results)
9. [Sliders](#9-sliders)
10. [History](#10-history)
11. [The Pathway tab](#11-the-pathway-tab)
12. [The Calibrate tab: fitting a model to data](#12-the-calibrate-tab-fitting-a-model-to-data)
13. [The Validate tab: checking whether a model can be trusted](#13-the-validate-tab-checking-whether-a-model-can-be-trusted)
14. [The Scripts tab](#14-the-scripts-tab)
15. [The AI assistant](#15-the-ai-assistant)
16. [Using Hwacha from an outside AI tool (MCP)](#16-using-hwacha-from-an-outside-ai-tool-mcp)
17. [Exporting](#17-exporting)
18. [Settings and appearance](#18-settings-and-appearance)
19. [Troubleshooting](#19-troubleshooting)
20. [Glossary](#20-glossary)
21. [How it is built, credits and licence](#21-how-it-is-built-credits-and-licence)

---

## 1. What Hwacha is

Hwacha is a Mac application for building and testing mathematical models of biological systems: chemical reactions inside a cell, gene circuits, metabolic pathways and similar things. It is meant for scientists, students and collaborators who want to ask "what does this system do over time?" and "does my model agree with my measurements?" without writing a simulation program from scratch.

A few words first, because the rest of the document uses them constantly.

A **model** is a written description of a system: which substances exist, which reactions turn one into another, and how fast each reaction runs. A **simulation** is a calculation that uses a model to predict how the amounts of those substances change as time passes. The substances in a model are called **species** (a species can be a small molecule, a protein, or anything else whose amount you want to follow). A **parameter** is a number in the model, such as a reaction speed constant, that you set or estimate.

You write a model as plain text in a small language called **Antimony**. A model in Antimony is easy for a person to read and edit. Hwacha can also read and write **SBML**, a standard file format that most systems-biology software understands, so you can exchange models with other tools. Section 6 teaches enough Antimony to get started.

Hwacha follows a program called Iridium, made by the Sauro Lab at the University of Washington, and keeps its layout: a model editor in the middle, simulation settings on the left, plots on the right. It adds tools that Iridium does not have:

- **Calibrate** fits a model's parameters to your own measurements (section 12).
- **Validate** runs a set of checks that look for problems in a model (section 13).
- **Pathway** shows the model as a diagram you can edit (section 11).
- **Scripts** runs Python programs against the open model (section 14).
- An **AI assistant** can read the model, answer questions and propose changes (section 15).
- An **MCP server** lets an outside AI tool operate Hwacha the way a person would (section 16).

Everything runs on your own Mac. Simulations are computed by a local program called the **engine** (named RoadRunner Nitro, written in Rust, a programming language). The AI features are the only parts that can send information elsewhere, and only when you choose a provider and send a message.

Hwacha is an early version (0.1.0 in the About dialog). Where something is limited or rough, this document says so.

## 2. What you need, and starting the app

You need a Mac with Apple Silicon (M1 or later) and macOS 13 or newer. Building the app also needs the free tool Homebrew, which installs Python, Node and Rust, and Apple's command-line developer tools.

You do not download a ready-made installer. You build the app once from its source folder. First download two folders side by side: Tellurium Nitro (`git clone https://github.com/gshinkimchi/tellurium-nitro.git`) and Hwacha itself (`git clone https://github.com/gshinkimchi/hwacha.git`). Then, inside the Hwacha folder:

1. Run `scripts/setup-engine.sh ../tellurium-nitro` once. It creates Hwacha's own Python environment at `~/Library/Application Support/Hwacha/python` and installs the engine into it. The simulation engine itself is built, with Rust, from the `libroadrunner_nitro` folder inside Hwacha; the `tellurium-nitro` folder you name supplies only the Python layer on top of it. If you leave out the path, the script looks for `~/Desktop/tellurium-nitro`.
2. Run `scripts/package-mac.sh`. It builds the interface and bundles everything into `build/Hwacha.app`.
3. Open `build/Hwacha.app`. The first time, macOS may say the app comes from an unidentified developer, because the app is not signed by a registered developer. Right-click the app, choose **Open**, then **Open** again.

After the first build, `git pull` followed by `scripts/package-mac.sh` updates the app. If the engine source or Tellurium Nitro changed, run `scripts/setup-engine.sh ../tellurium-nitro` again too. The exact commands, the macOS 13 build check and the launch options are in `docs/RUN.md`; the step-by-step install is in the project's `README.md`.

When the app starts, it launches its engine in the background. Quitting the app stops the engine. Use **Hwacha > Quit Hwacha** (⌘Q) to quit.

## 3. A first session

This walk-through takes about five minutes and touches the main ideas.

1. **Open the app.** Hwacha opens the project you used most recently. On the very first launch it creates a project called "Starter Project" holding a tiny model:

   ```
   A -> B; k1*A
   B -> C; k2*B
   k1 = 0.35; k2 = 0.2
   A = 10
   ```

   It says: substance A turns into B at a speed of `k1` times the amount of A, and B turns into C at a speed of `k2` times the amount of B. There are 10 units of A at the start, and none of B or C.

2. **Run a simulation.** On the left you see the **Time Course Simulation** panel. Press **Simulate**, or press ⌘↵ (Command and Return). The right side shows a plot: A falls, B rises and then falls, C rises.

3. **Read the plot.** The horizontal axis is time, the vertical axis is amount. Each curve is one species; the legend names them. Under the plot, **Autoscale X** and **Autoscale Y** keep the axes fitted to the curves.

4. **Move a slider.** Under the editor, the **Sliders** panel lists `k1` and `k2` (parameters get a slider automatically; see section 9). Drag the `k1` slider. The plot re-runs the simulation each time, so you see the curves move.

5. **Change the model.** Click in the editor and change `k2 = 0.2` to `k2 = 1`. The status bar at the bottom left briefly says "Model Loading" and then "Model Loaded". Press **Simulate** again to see the new curves.

6. **Try a bigger model.** At the bottom of the window, open the **Example Models:** menu and choose an example such as "Jana Wolf Glycolytic Model". It replaces the model in the open project and simulates it at once. A message appears with an **Undo** button that brings your previous model back (section 5.3).

7. **Find where the system settles.** In the toolbar press **Steady state and control analysis** (hover over the icons to read their names). In the left panel press **Compute**. The right side switches to a **Steady State** tab with tables that show the amounts at which nothing changes any more (section 7.2).

Everything you did was saved automatically about a second after each change (section 5).

## 4. The window

The window has five regions.

**The menu bar** at the top of the window has five menus: **File**, **View**, **Run**, **Export** and **Help**. Separately, the macOS menu bar at the top of the screen has **Hwacha** (About, Hide, Quit), **Edit** (Undo, Redo, Cut, Copy, Paste, Select All), **View** (Reload ⌘R, Actual Size ⌘0, Zoom In ⌘=, Zoom Out ⌘-, Enter Full Screen) and **Window**. This document always means the in-window menus unless it says "macOS menu".

The **project name** is shown in the middle of the menu bar; click it to rename the project. At the right end is a **Close Project** button.

**The toolbar** is a row of icon buttons below the menu bar. Hover over any icon to see its name. From left to right:

| Button | What it does |
|---|---|
| New model | Creates a new project from the starter model and simulates it. |
| Open model file (Antimony or SBML) | Imports a model file as a new project. |
| Save model as Antimony | Downloads the model text as a `.ant` file. |
| Time course simulation | Shows or hides the Time Course Simulation panel. |
| Steady state and control analysis | Shows or hides the Steady State panel. |
| Parameter scan | Shows or hides the Parameter Scan panel. |
| Python scripts | Switches the middle area to the Scripts tab (and back). |
| Run history | Shows or hides the History panel. |
| Show AI assistant | Shows or hides the chat panel. |
| Search BioModels | A search box at the far right (section 5.4). |

**The left panel** holds the settings for one analysis at a time. Its title is one of Time Course Simulation, Steady State, Parameter Scan, History or Examples. Choose which one from the toolbar or from the **View** menu, which lists the same panels as radio items (Time Course, Steady State, Parameter Scan, History and Examples). Choosing the same toolbar button again hides the panel.

**The middle area** is the project. It has five tabs along the top: **Model** (the text editor), **Pathway**, **Calibrate**, **Validate** and **Scripts**. Below it, the **Sliders** panel and the AI chat can be shown. With no project open the middle area shows the start screen (section 5.1).

**The right area** shows the results of simulations in tabs (section 8). Beside it, **Edit Graph** and **Load Experimental Data** open extra panels.

**The bottom bar** has the **Example Models:** menu on the left, and on the right: the model status, a "Saving…" message while saving, the engine indicator and the theme button (section 18).

Many panels show or hide through the **View** menu. Its **Sliders**, **Results** and **Chat** items are check boxes (**Chat** shows or hides the AI chat wherever it is docked, like the toolbar's **Show AI assistant** button); **Settings…** opens the settings dialog (section 18).

### Keyboard shortcuts

| Keys | Action |
|---|---|
| ⌘↵ | Run whatever the left panel shows: a time course, a steady state, or a parameter scan. |
| ⌘Z, ⇧⌘Z | Undo and redo in the model editor. |
| ⌘R | Reload the window. |
| ⌘= , ⌘- , ⌘0 | Zoom in, zoom out, actual size. |
| ⌘Q | Quit. |
| Esc | In the Pathway tab, cancels adding a species or reaction. |

The ⌘↵ shortcut is window-wide, with one exception: in the AI message box, ⌘↵ sends your message ("⌘↵ to send") and does not start a simulation.

## 5. Projects

A **project** holds one model together with everything you did with it: the plots, the runs, the sliders, your measurements, fit results, validation reports and so on. You can keep as many projects as you like.

### 5.1 The start screen

If no project is open (for example after you close one), the middle area shows the start screen. It has two sections.

**My Projects** lists your saved projects, newest first. Each row shows the project's name, when it was created and when it was last updated. Two buttons sit above the list: **Import File** and **New Project**. Click a row to open that project.

**BioModels** is a search box ("Model Name or Number") with results below it. See section 5.4.

### 5.2 Creating, importing, renaming, closing and deleting

- **New project.** Choose **File > New Project** (or **New Project** on the start screen). A project named "Starter Project" is created with the starter model. If that name is taken, the next free one is used: "Starter Project 2", "Starter Project 3" and so on. A project that an outside AI tool creates from model text without giving a name (section 16) is called "Untitled", "Untitled 2" and so on. The toolbar button **New model** does the same and also runs a simulation.
- **Import a file.** Choose **File > Import File…**, or press **Import File** on the start screen, or use the toolbar button **Open model file (Antimony or SBML)**. Pick one file ending in `.ant`, `.txt`, `.xml` or `.sbml`. A new project is created, named after the file (the part before the first dot). Files ending in `.xml` or `.sbml` are treated as SBML and converted to Antimony. If the conversion fails, the text is used as it is, which usually shows a model error.
- **Rename.** Click the project name in the middle of the menu bar (the pencil icon appears; the tooltip says "Rename project"). Type a new name, then press Enter or click the check mark. Esc or the cross cancels.
- **Close.** Choose **File > Close Project**, which closes at once. The **Close Project** icon at the top right is more careful: the first click changes the button to "Confirm close project" for five seconds, and a second click closes. Closing saves first and returns to the start screen. Nothing is deleted.
- **Delete.** On the start screen, click the three dots ("More") on a project row and choose **Delete…**. The row asks "Delete “name”? This cannot be undone." Press **Delete** to confirm, or **Cancel**. You cannot delete the project that is open; close it first. Deleting a project also deletes its Scripts folder (section 14).
- **Open.** Click the project's row. If the same project is already open in another window, Hwacha refuses and shows "Project open in another tab." (section 19).

### 5.3 Examples

Hwacha ships with about thirty example models, from a two-step reaction chain and a Lorenz attractor to published models from BioModels. There are two ways to pick one.

- The **Example Models:** menu at the bottom of the window. Open it and choose a name.
- **View > Examples**, which shows a list of buttons in the left panel. Click one.

Both do the same thing: they **replace the model in the open project**, set a suitable time range, and run a time course. The replacement is a single edit in the model editor, so you can take it back. When it replaced a model of yours, a message says "Loaded *example name*. It replaced this project's model." with an **Undo** button; press it, or press ⌘Z in the Model tab, to bring your model back. Undo restores the model text only; the time range the example set stays. If you want to keep both, create a new project first. The Examples panel in the View menu is available only when a project is open. An outside AI tool that loads an example (`app_examples_load`, section 16) makes the same undoable edit, and `app_model_undo` brings the previous model back.

### 5.4 BioModels search

**BioModels** is a public collection of published biological models, curated by the European Bioinformatics Institute. Each model has an identifier such as BIOMD0000000012 and a short description. Hwacha has a built-in index of the models, so searching works without a network connection.

To search, type in the **Search BioModels** box in the toolbar, or in the **BioModels** box on the start screen. A search matches author names, title, summary, date and journal. If you type only digits, Hwacha treats them as a model number. Click a result to open it: Hwacha downloads the model file from a public mirror on the internet, converts it to Antimony, creates a new project named after the model, and runs a time course. Downloading needs an internet connection; if it fails, a message "Failed to create project" appears.

### 5.5 Autosave and what is saved

You never save manually. Each kind of information is written about one second after it last changed. It is also written when you close or switch projects, when the window is hidden or reloaded, and when you quit (the app waits for the write to finish). The status bar shows "Saving…" while a write is in progress.

If a write fails, a message says "Project could not be saved" with the reason. If the write before closing or switching fails, the message says "Project not closed: it could not be saved", and the project stays open so that nothing is lost.

A project keeps:

- the model text and the project's name and dates;
- the simulation settings, the choice of plotted variables, the X-axis variable, the colour palette and the graph settings;
- the run history (section 10);
- the sliders (section 9);
- experimental data you loaded onto the plot (section 8.4);
- the Calibrate data, parameter table and every fit run, with the run you selected (section 12);
- the Validate reports, the **Data** box and which tools are ticked (section 13);
- a pending Pathway edit that you have not yet applied or discarded (section 11);
- the Scripts draft, its file name and any pending model proposal (section 14);
- the AI chat: every conversation in **Chat History**, the one that was open, and the Pathway tab's chat (section 15).

Not kept: which tabs and panels were open, and which Calibrate step you were on. The files that scripts write are not part of this list either; they live in a folder on disk (section 14).

Projects are stored inside the app's own browser storage, not as ordinary files you can see in Finder. To move a model to another computer or to keep a backup, export it (section 17). A crash or force quit can lose roughly the last second of edits.

## 6. Writing a model

The **Model** tab holds the model as text. This is the editor where you spend most of your time.

### 6.1 The editor

The editor shows Antimony text with colour highlighting. It also gives you:

- **Error marks.** If something is wrong, the text is underlined in red; hover over it to read the message.
- **Hover help.** Hover over a name to see what it is: its kind (species, parameter, compartment and so on), its initial value, the compartment it lives in, its unit and any annotations attached to it.
- **Undo and redo.** ⌘Z and ⇧⌘Z. The editor keeps its undo history while you visit other tabs. Edits made by other parts of Hwacha (Apply to model, Copy Slider Values to Model, restoring a History entry) can be undone the same way.
- **Parameter sets.** A comment block created by **Copy Slider Values to Model** (section 9) shows a **Load Parameter Set** link above it. Clicking it moves the sliders to those values and simulates.
- **Font size.** Set in **View > Settings…** (section 18).

The editor reloads the model about a moment after you stop typing. The **model status** at the bottom left tells you the result:

| Status | Meaning |
|---|---|
| Model Loading | The text is being checked and loaded. |
| Model Loaded | The model is valid and ready. |
| Simulating | A simulation is running. |
| Model Error: … | The model could not be loaded. The message says why; hover over it for the full text. |

A second message, "Missing data for variables configured to display. Please resimulate.", appears when you have ticked variables for the plot that the last simulation did not include. Press **Simulate** again.

### 6.2 A short introduction to Antimony

Antimony reads like a list of statements, one per line or separated by semicolons. Names are made of letters, digits and underscores and start with a letter. Comments start with `//` or `#`, or sit between `/*` and `*/`.

**Reactions.** A reaction lists the species that go in, an arrow `->`, the species that come out, a semicolon, and the rate law: a formula for how fast the reaction runs.

```
A -> B; k1*A
```

You can put a name in front (`J1: A -> B; k1*A`), use several species on a side (`A + B -> C; k*A*B`), and use stoichiometry numbers (`2 A -> B; k*A^2`). 

**Parameters.** A parameter gets its value with an equals sign. You can put several statements on one line.

```
k1 = 0.35; k2 = 0.2
```

**Initial amounts.** A species is given its starting amount the same way:

```
A = 10
```

A species with no value starts at zero, and the editor warns "has not been initialized, using default value".

**Compartments.** A compartment is a region with a volume, such as a cell or a nucleus. Species can be placed in one with `in`:

```
compartment cell = 1
species S in cell, P in cell
```

**Fixed species.** Putting `$` in front of a species name makes it a boundary species: something whose amount is held constant, such as a nutrient supply. `$S -> P; k*S` consumes nothing from S.

**Rules.** A rule defines a quantity by a formula instead of by reactions. An assignment rule with `:=` keeps a quantity equal to a formula at all times; a rate rule with a prime says how fast a quantity changes.

```
total := S + P      // always equals S + P
h' = (Q - k*h)/A    // the rate of change of h
```

**Events.** An event changes values when a condition becomes true:

```
at (time > 5): k1 = 0.1
```

**Functions, models, units and annotations.** The editor and the engine also understand user-defined functions, `model … end` blocks (modules), unit declarations, and annotations that link a name to a database entry. You do not need them to begin.

**A worked example.** An enzyme that turns a substrate S into a product P, with a Michaelis-Menten rate law (a standard formula in which the speed levels off at high substrate):

```
compartment cell = 1
species S in cell, P in cell
S = 10; P = 0
J1: S -> P; Vmax*S/(Km + S)
Vmax = 2; Km = 3
```

Paste this into the editor, press **Simulate**, and S falls while P rises.

The Antimony language is defined by a separate project. The link **Help > Antimony Reference** opens its documentation. The editor's own error checker is separate from the engine that loads the model, so the two can occasionally disagree; the **status bar** is the final word on whether the model loaded.

### 6.3 Common problems

- **"Model Error" and nothing simulates.** Read the message. Typical causes are a typo in a species name, a reaction with no rate law, or a parameter that has no value ("Parameter 'k' missing value assignment").
- **A species stays at zero.** It has no initial value and nothing produces it.
- **The editor says "Variable changed while slider active".** You edited a value that has a slider. The slider value takes precedence over the model value until you reset the slider (section 9).

## 7. Simulating

Hwacha has three kinds of analysis. The **Run** menu starts them: **Simulate Time Course**, **Compute Steady State**, **Run Parameter Scan** and **Cancel Simulation**. ⌘↵ runs the analysis that the left panel currently shows. All three need an open project, and they run one at a time. While one is running, its button turns into a cancel button.

### 7.1 Time course

A **time course** simulation follows the model forward in time and records the amounts at regular moments. Use it to watch how a system behaves.

1. Open the left panel **Time Course Simulation** (toolbar button **Time course simulation**).
2. Under **Simulation Parameters**, set **Start Time**, **End Time** and **Number of Points**. The defaults are 0, 20 and 200. The start and end must be between 0 and 10,000,000, the end must be later than the start, and the number of points must be a whole number from 2 to 10,000,000.
3. Under **X Axis**, choose what runs along the horizontal axis. This is normally time; you can pick a species instead to draw one species against another (a phase plot).
4. Under **Y Axis**, tick the variables to plot (see below).
5. Press **Simulate** (or ⌘↵).

If you type a number that is not allowed, the box goes back to the previous value and a short message beside it says why and what is allowed, for example "Must be a whole number; kept 200", "Must be at least 2; kept 200" or "Must be below End Time (20); kept 0". Text that is not a number gives "Not a number (digits only, e.g. 1000 or 1e3)". The other number boxes in the app (parameter scan, seed and replicates, plot axis limits, slider ranges) explain a rejected value the same way.

The option **Always reset initial conditions** is ticked by default. Each run then starts from the model's own starting values. If you untick it, a run starts from where the previous run ended, which lets you continue a simulation.

The option **Stochastic (Gillespie)** switches to a different kind of simulation. A normal simulation treats amounts as smooth quantities. A **stochastic** simulation treats them as counts of individual molecules and reproduces the random jitter of small systems, using the Gillespie method. It then offers **Seed** (a number that fixes the random sequence so a run can be repeated) and **Replicates (mean ± sd)** (how many random runs to make, from 1 to 1000). With more than one replicate the plot shows the mean, and the table also has columns such as "A + sd" and "A - sd" for the spread. The stochastic option is available only with the RoadRunner Nitro simulator (the default; chosen in Settings, section 18) and needs **Always reset initial conditions** to stay ticked.

**The Y Axis list.** It contains every quantity the model has, in groups: **Floating Species** (species whose amounts change), **Boundary Species**, **Rate of Changes** (how fast each species changes), **Parameters**, **ODEs** (quantities defined by rate rules), **Reaction Rates**. The **Show** menu limits the list to one group. **Select All** and **Unselect All** act on what is listed, a search box ("Variable Name") filters by name, and each group has a check box that ticks all its members. Each variable also has settings for its colour, line width and line style.

### 7.2 Steady state

A system is at **steady state** when every amount has stopped changing because production and consumption balance. Many biological questions are about the steady state: what level does this substance settle at, and what controls it?

1. Open the left panel **Steady State** (toolbar button **Steady state and control analysis**).
2. Press **Compute** (or ⌘↵).

Hwacha finds the steady state from the model's starting values and then calculates the tables below. The right area switches to the **Steady State** tab. At the top is **Decimal Places** (a slider that sets how many digits tables show) and a line **Residual: …**. The **residual** is the size of the leftover rates of change at the point that was found. A value near 0 means a true steady state was reached. A large value means the solver stopped somewhere that is not steady; do not trust the tables then. Hover over the line for a reminder.

The tables, each with a download icon that saves it as CSV:

| Table | What it shows |
|---|---|
| Concentrations | The amount of each species at the steady state (**Symbol**, **Value**). |
| Eigenvalues | Numbers (**Real** and **Imaginary** parts) that describe how the system reacts to a small push away from the steady state. If every real part is negative, the steady state is stable: the system returns after a disturbance. A positive real part means it is unstable. |
| Jacobian | How fast each species' rate of change responds to a small change in each other species. |
| Flux Control | **Scaled flux control coefficients**: how much a 1% change in the speed of one reaction changes the steady rate (flux) through each reaction. |
| Concentration Control | The same idea for the steady amount of each species. |
| Elasticities | How sensitive each reaction's own rate is to each species, taken on its own. |

Flux and concentration control coefficients come from **metabolic control analysis**, a framework for finding which steps of a pathway have the most influence. A large value means a step has a lot of control.

The **3D** tab draws these as bars. Buttons across the top choose the table: **Concentration CC**, **Flux CC**, **Elasticities** or **Jacobian**. Below the chart are **Color Scheme** and **Autoscale Z** (with **Z Minimum** and **Z Maximum** when autoscale is off). Drag to rotate and scroll to zoom. If the model has no reaction or no floating species, the chart says so. The **Download** button saves a PNG or PDF.

The **Steady State** panel is hidden when the **libsbmlsim** simulator is chosen, because that simulator cannot compute it (section 18).

### 7.3 Parameter scan

A **parameter scan** repeats a simulation many times, changing one number each time. Use it to see how a result depends on a parameter, for instance how the final amount of C changes as `k1` goes from 0.1 to 1.

1. Open the left panel **Parameter Scan** (toolbar button **Parameter scan**).
2. Under **Simulation**, choose **Time Course** (one full curve per value) or **Steady State** (the steady state for each value). In Time Course mode, set **Start Time**, **End Time** and **Number of Points** as in section 7.1.
3. Under **Varying Parameter**, choose the **Parameter** to vary. You can choose any value you could set: a parameter, a boundary species or an initial amount.
4. Set **Min**, **Max** and **Number of Values**. Min must be less than Max, and Number of Values must be a whole number from 2 to 1000. Tick **Use logarithmic distribution** to space the values evenly on a log scale; then Min must be greater than 0. A rejected value is explained beside the box: "Min must be below Max (…)", "Max must be above Min (…)", "Min must be above 0 on a log scale" or "Use a whole number, 2 to 1000 values".
5. Alternatively tick **Use number list** and type the exact values in **Numbers (separate by spaces)**.
6. Under **Y Axis**, tick the variables to show. Press **Run**.

The plot shows a family of curves, one per value (or the steady-state values against the parameter). The **3D** tab draws the same data as a surface of lines. While a scan result is shown, the slider of the parameter being scanned is disabled.

## 8. Reading the results

The right area shows the result of the latest analysis in tabs.

| Tab | When it appears | What it shows |
|---|---|---|
| Plotting | After a time course or a scan | A 2D line plot, with controls underneath. |
| Text View | After a time course or a scan | The numbers as a table. A download icon saves it as CSV. |
| 3D | After a time course or a scan | One line per variable laid out in 3D (time on one axis, variable on another, amount on the third). Drag to rotate, scroll to zoom. A download icon saves PNG or PDF. |
| Steady State | After a steady state computation | The tables of section 7.2. |
| 3D | After a steady state computation | The bar chart of section 7.2. |

Before anything has been run the tabs say "No plot yet. Press Simulate (⌘↵)…". A steady-state run lands on its own **Steady State** tab. A time course keeps the tab you were on if it exists for the new result, otherwise it shows **Plotting**.

### 8.1 Plot quick actions

Under the plot there are controls for the axes and the legend:

- **Autoscale X** and **Autoscale Y**: when ticked, the axis range follows the curves. Untick one to freeze it where it is, then type **X Minimum**, **X Maximum**, **Y Minimum**, **Y Maximum** (these boxes are only editable when autoscale is off).
- **Show Legend**: shows or hides the key that names each curve.
- **Movable legend**: lets you drag the legend anywhere on the plot so it does not cover a curve. Exported images keep a boxed legend instead.

A row of buttons sits beside them:

- **Edit Graph** opens the graph settings panel (section 8.2). The button becomes **Close Settings**.
- **Load Experimental Data** opens the overlay panel (section 8.4). The button becomes **Close Overlay Data**.
- **Show Raw Data** switches to the **Text View** tab.
- **Export PNG / SVG / PDF** opens a menu with **Download as PNG**, **Download as SVG** and **Download as PDF**. Downloads go to your Downloads folder.
- **Clear Experimental Data** removes all overlay data from the plot (it is greyed out when there is none). A message with an **Undo** button lets you take it back.

### 8.2 Edit Graph and presets

**Edit Graph** opens a **Graph Settings** panel on the far right. At the top is a **Preset** menu. A preset is a saved set of plot styling: colours, fonts, grid, legend. The menu has three groups: **Custom** (this project's own settings), **Builtin (Shared)** (Dark, Winter, Beach) and **User (Shared)** (presets you created, shared across all your projects). The **New preset** (+) button saves the current look as a new user preset. The **Preset options** (three dots) menu offers **Rename**, **Reset to Default** and **Delete**; Rename and Delete only work on presets you made, and names may have at most 20 characters.

Below the preset menu, collapsible sections control: **Bounds** (axis limits), **Graph** (background, drawing-area colour, title, border), **Series** (a **Palette** that colours the curves, **Global Width** for line thickness, and when the palette is "Custom" the per-variable list), **Axes**, **Grids** (major and minor) and **Legend**. Close the panel with the cross at the top.

The plot's default colours follow the app theme (section 18).

### 8.3 The 3D view

The **3D** tab for time courses and scans draws each plotted variable as a line in a 3D box: the independent variable (usually time) on one axis, the variable on another, and the amount on the third. If there are many variables the axis labels hide and appear on hover.

### 8.4 Putting experimental data on the plot

You can overlay your own measurements on a simulation to compare them by eye. (To fit the model to data automatically, use Calibrate instead, section 12.)

1. Prepare a CSV file. The first row holds column titles. The first column is the independent variable (normally time) and the other columns are measurements. All values must be numbers. Every row must have the same number of columns, the titles must be unique, and there must be at least two columns and one data row. Quoted fields with commas inside are not supported.
2. Click **Load Experimental Data**, then **Import CSV** and choose the file. If the file is wrong, a message such as "Failed to import series" explains why.
3. The dataset appears as a section in the **Overlays** panel. Each has **Enabled**, **Independent Variable**, a marker **Size**, and for every column a visibility check box, a colour and a marker style. The points are drawn over the simulation.

Overlay datasets are saved with the project. They are separate from Calibrate's data.

### 8.5 Problems with plots

- **A curve is missing.** Check that its box is ticked in the Y Axis list and re-run the simulation.
- **The plot looks flat.** Untick autoscale and set the limits, or check that the End Time is long enough for anything to happen.
- **An exported image looks different from the screen.** Exports use a fixed 800 by 800 pixel size and a boxed legend.

## 9. Sliders

A **slider** is a control that changes one value in your model and immediately re-runs the simulation. Sliders let you explore "what happens if this number were bigger?" without editing text.

Open the **Sliders** panel with **View > Sliders**, or with the sliders icon at the top of the left panel. It sits under the editor. It is hidden on the start screen but stays as you left it: if it was open when you closed a project, it is open again when you open the next one. It has two parts.

The **list on the left** has a search box ("Filter parameters…") and check boxes for every value that can be changed: **Parameters**, **Boundary Species**, **ODEs** and **Floating Species**. Parameters and boundary species already have a slider. For the others, tick the box to add one. The eye button (**Which names to list**) offers **Show names without a slider** and **Only names with a display name**.

**The sliders on the right.** Each one has a value box, a minimum box and a maximum box, and the track between them. The track starts at one tenth to ten times the model value (0 to 1 when the value is 0). Drag the handle, or type a value. Each change re-runs the simulation. If you drag the value to the end of the track, the track re-centres around the new value. Edit the minimum and maximum to change the range. Two buttons per slider: the cross **Remove … slider** and the reset button **Reset … to model value**.

Two buttons sit below the list:

- **Copy Slider Values to Model** writes the sliders that have moved into the model as a comment block headed `// Parameter Set: Unnamed`. You can rename the set by editing that text. A **Load Parameter Set** link above the block later sets the sliders back to those values. If nothing has moved, a message says "Sliders unchanged". The edit can be undone with ⌘Z. It records the values in a comment only; it does not change the numbers in the model itself. To make a value permanent, edit the model text.
- **Reset every slider to its model value** (the circular arrow) returns all sliders to the numbers in the model text and re-simulates.

While a slider is active, its value overrides the number in the model text. If you edit that number in the editor, a warning says "Variable changed while slider active".

## 10. History

The **History** panel keeps a short list of your recent runs so that you can go back to one.

1. Open it with the toolbar button **Run history** or **View > History**. It is available when a project is open.
2. Each entry shows the model name, the kind of run (Time Course, Steady State, Time Course Parameter Scan, Steady State Parameter Scan) and how long ago it happened.
3. Click an entry. The result returns to the right area and the model text is restored to what it was at that run. The restore is an editor edit, so ⌘Z undoes it.

Hwacha keeps at most about 25 entries and drops the oldest. To avoid filling the list while you drag a slider, a new entry is added only if the kind of run changed or at least 7.5 seconds passed since the last one. History is saved with the project.

## 11. The Pathway tab

The **Pathway** tab shows the model as an editable diagram. If an SBML file or a model from BioModels has a drawing, the tab uses its first SBML Layout for positions, sizes, reaction curves, and labels. SBML Render supplies colors, shapes, fonts, and line styles. Hwacha arranges models without a drawing automatically, using circles for species, dashed outlines for boundary species, and small squares for reactions.

Edits in this tab never change the model right away. They go to a **pending edit** that you review and then apply or discard.

### 11.1 Looking and selecting

- Drag the empty board to pan; scroll to zoom. **Fit** fits the whole pathway in view, and the percentage button resets zoom to 100%.
- Click a node to select it; Shift- or Command-click to select several. The **Inspector** on the right shows the selected node. When several are selected it shows the last one and lists the others.
- Drag a node to move it. The move follows the usual Apply and Discard workflow. Hwacha stores imported drawing data and position edits in Antimony comments when you save the model.
- **Download as SBML** saves the applied diagram as SBML Layout and Render. Reopen that SBML to recover the drawing, including the positions you edited.

### 11.2 Editing

- The **Species** button (with a plus sign): click it, then click the board where the species should go. Esc cancels. The new species is named S1, S2 and so on, with initial amount 0.
- The **Reaction** button (with a plus sign): click a reactant species, then a product species. A mass-action reaction `k·[reactant]` is created with a new parameter set to 0.1. Edit the rate law afterwards in the inspector.
- In the **Inspector**, for a species you can change the **Id** (rename), the **Initial** value, and see its **Compartment** and which reactions use it ("Used by"). For a reaction you can read the **Equation** and edit the **Rate law**. Press Enter or click away to commit; Esc reverts.
- **Delete species** or **Delete reaction** asks first. Deleting a species also removes the reactions that use it.

### 11.3 Annotations

An **annotation** links a species to an entry in a public database, so that others know exactly what the name means. The inspector lists existing annotations (each with a link and a remove button). To add one, type search terms, choose a database (**ChEBI** for small molecules, **UniProt** for proteins, **GO** for biological processes), press **Search**, choose a **Qualifier** that states the relationship (for example "is"), and press **Add** beside a result. Searching needs an internet connection; offline, a note says results may be incomplete.

### 11.4 Reviewing and applying an edit

When an edit is pending, a bar appears at the bottom. It says how many lines changed, shows a verdict from a short check of the edited model (including a brief test simulation), and lists any findings. **Show diff** and **Hide diff** toggle a line-by-line comparison (lines starting with + are added, lines starting with − are removed). Press **Apply to model** to write the new text to the editor (undo with ⌘Z in the Model tab) or **Discard** to throw the edit away. A pending edit is saved with the project, so you can leave and come back.

### 11.5 The pathway chat

The right side of the tab holds a compact chat with the AI assistant. It knows which nodes you selected. Proposals from this chat do not go straight to the editor; they become a pending edit with a diff, like your own edits. See section 15 for the assistant itself. The chat panel under the editor is hidden while the Pathway tab is open, so you do not see two chats.

The **Run scripts** button at the top switches to the Scripts tab; it asks first if you have an unapplied edit.

## 12. The Calibrate tab: fitting a model to data

**Calibration** (also called fitting or parameter estimation) adjusts the numbers in a model until its predictions match measurements from an experiment. If your model says A falls at a speed `k1*A` and you have measured A over time, calibration finds the `k1` for which the simulated curve passes closest to your points. It is the main way to move from "a model that looks plausible" to "a model tied to data".

The **Calibrate** tab works in four steps, shown as numbered tabs: **Data**, **Parameters**, **Run**, **Results**. A check mark appears on a step once it has something in it. You can move between steps at any time.

A small example runs through this section. Imagine you measured A and B at five times, and the numbers happen to be exactly what the starter model of section 3 produces with `k1 = 0.35` and `k2 = 0.2` (rounded to two decimals):

```
time,A,B
0,10,0
1,7.05,2.66
2,4.97,4.05
4,2.47,4.73
8,0.61,3.29
```

You want Hwacha to find `k1` and `k2`. Start from other values (for example `k1 = 1`, `k2 = 1`); a good fit should come back close to 0.35 and 0.2. Real measurements carry noise, so a real fit never matches this exactly.

### 12.1 Step 1: Data

An **experiment** here means one table of measurements, possibly with its own starting conditions.

1. Press **Import files…** and pick one or more files (CSV, TSV, TAB, TXT, JSON or XLSX; each file becomes one experiment), or press **Paste…**, paste a table copied from a spreadsheet, and press **Add as experiment**.
2. The new experiment appears in a list on the left. Click it to see its details.

Hwacha reads the table and makes guesses:

- **Layout.** A "wide" table has one column per measured quantity, as in the example. A "long" table has one row per measurement, with a column naming the quantity. Both are accepted, and the layout is shown.
- **Time column.** A column named time, t, hours, min, sec and similar is taken as time. If there is none and the first column rises steadily, it is used.
- **Uncertainty columns.** A column named like `A_sd`, `sd(A)` or `A sem` is taken as the measurement's standard deviation or standard error. It is used by the weighted objective (section 12.3).
- **Units.** A header such as `A (uM)` or `A [uM]` is split into the name `A` and the unit `uM`. Hwacha reads the unit but does not convert units. Your data must already be in the same units as the model.
- **Missing or text cells.** Empty cells, and cells that are not numbers, become missing values. A note lists, for each column, how many text cells were treated as missing, with an example. Missing values are skipped in the fit.
- **Decimal commas** such as `1,5` are read as decimal points, and header lines starting with `#` are skipped.

The **Mapping** table then says which model quantity each column measures. Each row has the **Column** name, a **Model id** menu (species, boundary species, parameters or reaction rates from your model; "— unmapped —" leaves the column out), an **Expression**, a **Confidence** badge and a **Missing** count. The badge (high, medium or low, with a percentage) shows how sure Hwacha is of its guess; check anything below high. The **Expression** box lets you define an **observable**, a quantity computed from model values, such as `scale*A + bg`. This is for data in arbitrary units (such as fluorescence), where the reading is proportional to a concentration rather than equal to it. Any new name in an expression, such as `scale`, must exist as a parameter in the model. If you change the model, press **Re-read model names** to refresh the menus.

Other controls on this step:

- **Experiment id**: a short name (letters, digits and underscores) used in results.
- **Conditions**: **Add override** sets a starting amount or parameter value for this experiment only, for example if this experiment began with 5 units of A. Overrides can be changed or removed.
- **Transforms**: choose what happens to missing values: **keep as gap** (skipped) or **drop row** (the whole row is removed). Untick **Use** beside a row in the **Preview** to leave that row out. **Undo** reverses the last transform. The preview always shows the original values; excluded rows are struck out.
- **Remove experiment** asks "Remove … and its imported data?" with **Keep** and **Remove** buttons. It cannot be undone.

### 12.2 Step 2: Parameters

This step chooses which numbers the fit may change. A table lists the model's global parameters that are set by a plain value (parameters defined by a rule are left out). The columns are:

| Column | Meaning |
|---|---|
| (check box) | Tick to let the fit change this parameter. Unticked parameters stay at their value. |
| Parameter | The name. |
| Start value | Where the search begins. |
| Lower, Upper | The bounds: the fit may only choose values between them. |
| Scale | **lin** searches evenly; **log10** searches by orders of magnitude, which suits values that could differ by factors of ten. Log scale needs Lower greater than 0. |
| Bounds | **heuristic** means Hwacha suggested the bounds from the model value (from one hundredth to a hundred times it, on a log scale), not from data. Parameters whose model value is zero or negative are suggested with the fit box unticked. **user** means you set them. Check that heuristic bounds are plausible. |

Rows with a problem show a short message, such as "lower must be below upper" or "start value is outside the bounds". A line under the table says "Problem is valid." or lists errors and warnings. **Reset to suggested** replaces the table with fresh suggestions and discards your edits. In the example, tick `k1` and `k2` only.

### 12.3 Step 3: Run

1. Choose a **Preset**. A preset is a ready-made choice of search method; it trades time against how hard Hwacha looks for the best answer. A line under the buttons describes the active preset.

   | Preset | What it does | Trade-off |
   |---|---|---|
   | Quick | One local fit from your start values. | Seconds. Finds only the nearest good answer; can miss a better one elsewhere. |
   | Balanced | Recommended. 20 local fits from starting points spread through the bounds. | Good for most models; takes longer than Quick. |
   | Thorough | A global search (differential evolution) followed by a local fit from its best point. | Slower; useful when Balanced gives different answers on different runs. |
   | Ultra | Every global method plus 128 starts, with the five best candidates refined. | Slowest. For hard problems where fits disagree. |

   A **local** search improves a starting guess until it cannot improve further, so it ends in the nearest valley. A **global** search explores widely first. Hwacha never claims to have found the single best answer.

2. Optionally press **Advanced** to see every setting: **Method**, **Objective**, **Starts**, **Sampler**, **Seed**, **Max iterations**. The **objective** is the rule that scores how far the model is from the data:
   - *Sum of squared errors* treats every point equally and ignores standard deviations in the data.
   - *Weighted least squares* divides each error by that point's standard deviation, so precise points count more. It needs the standard deviations.
   - *Gaussian negative log-likelihood* assumes normally distributed noise and gives a true likelihood score, so AIC and BIC compare likelihoods.
   
   Changing the settings away from a preset shows "custom settings".

3. Press **Run fit**. The button is disabled with a reason if there is no data ("Import data on the Data step first") or no parameter selected. If you skipped the Parameters step, Hwacha fills in suggested parameters itself when you reach Run.

4. Watch the progress. A line shows the elapsed time, the iteration, the number of model evaluations and the best score so far, and a chart plots the best score against evaluations. Press **Cancel** to stop; the best result found so far is kept and marked "Cancelled: partial result". When the fit finishes, the **Results** step opens.

Fits on large models with the Thorough or Ultra presets can take minutes. Local fits on small models take seconds.

### 12.4 Step 4: Results

Each run is listed on the left as **Runs**: a number, the method, a status and the final score ("cost"). Click one to examine it. A banner shows the status: *Converged* (the search's own tests were met, which is not a proof that this is the best possible answer), *Stopped: iteration/evaluation limit reached*, *Failed*, or *Cancelled*.

**Metrics.** Hover for descriptions.

| Metric | Meaning |
|---|---|
| Cost | The final score, in the units of the chosen objective. Lower is better. |
| RMSE | Root mean squared error: the typical gap between model and data, in the data's own units. |
| AIC, BIC | Scores that reward a good fit and penalise extra fitted parameters. Compare them only between runs on the same data and objective. Lower is better. |
| Evaluations, Failures, Runtime | How many model runs were needed, how many failed, and how long it took. |
| Condition no. | A measure of whether the data can separate the parameters. A very large number means some parameters cannot be told apart. |

**The parameter table** shows each parameter's **Initial** value, **Estimate**, **95% CI** (a 95% confidence interval: a range of values consistent with the data), **Bounds**, **Scale** and **Notes**. "at bound" in Notes means the estimate sits on a bound, so the true best value may lie outside the allowed range; widen the bound and fit again. The interval says "not available" when the fit is ill-conditioned (some parameters cannot be told apart), when there are no more data points than parameters, or when simulations failed. These intervals are approximate; they are not the full profile analysis.

**Plots.** For each experiment, **Fitted trajectories vs data** shows lines for the fit, points for the data and bars of one standard deviation. **Residuals** shows the differences between model and data; a good fit scatters evenly around zero, and a visible pattern means the model misses something. **Multistart waterfall** shows the final score of each start sorted from best to worst; many starts at the same low score is reassuring, and a spread means the problem has several valleys. It says "Single start: no waterfall" for a one-start run. When there are several runs, **Compare runs** puts estimates side by side and says whether runs used the same data.

**Using the result.**

- **Apply to model…** opens a table of the assignments that would change (**Name**, **Current**, **Fitted**). Press **Apply** to write them into the editor; nothing changes before. It warns if the run did not converge. Undo with ⌘Z in the Model tab. Applying is never automatic.
- **Export JSON** downloads the problem, result and engine information. **Export CSV** downloads the fitted trajectories and data in long format. **Export Python script** downloads a standalone script that repeats the fit with `tellurium_nitro` and `scipy`.

Everything is saved with the project, including all runs.

### 12.5 When a fit does not work

- **It will not converge or ends at "maxiter".** Try Balanced or Thorough, widen the bounds, give better start values, or raise **Max iterations** under Advanced.
- **Estimates sit "at bound".** Widen that bound.
- **Confidence intervals are "not available".** The data cannot pin down the parameters: collect more points, fit fewer parameters at once, or fix some at known values.
- **Many failures.** Some parameter combinations make the simulation fail. Tighten the bounds toward plausible values.
- **The fit is good for one experiment but not another.** Check each experiment's conditions and mapping.

## 13. The Validate tab: checking whether a model can be trusted

A model can load without errors and still be wrong, inconsistent, or unfit for its purpose. The **Validate** tab runs a set of independent checks and reports what each found. It never changes the model.

### 13.1 Running checks

1. Open the **Validate** tab. The **Tools** list on the left shows every check, each with a check box (all are ticked at first), a status badge, a one-line question and what it needs ("needs: model" or "needs: model, data").
2. If a tool needs data, fill the **Data** box. Either paste a table or, when the box is empty and Calibrate holds data, press **Use Calibrate data**. With one Calibrate experiment the button names it; with several, a menu beside the button chooses which experiment to use. The format is wide CSV or TSV: a time column, one column per species, and optional `X_sd` columns for standard deviations. Empty cells are missing values. A line under the box confirms how many series and times were read, or says what is wrong.
3. Press the **Run** button at the top. Its label says what will run, for example "Run all 7 tools" or "Run 3 of 7 tools". While running, a progress line shows and **Cancel** stops after the current tool.

The results appear on the right, one row per tool, with a line above them that totals the verdicts, such as "1 fail · 1 inconclusive · 5 pass".

### 13.2 Reading a result row

Each row shows a **verdict**, the tool's name, a one-sentence summary, counts of findings and the run time. Click the row to expand it (rows that did not pass start open).

| Verdict | Meaning |
|---|---|
| pass | The check ran and found nothing wrong. This is not proof that the model is right, only that this particular check did not catch a problem. |
| fail | The check found a definite problem. The findings say what and where. |
| inconclusive | The check could not decide: an input was missing, there was too little data, or the question did not apply. Open the row to see what it needs. This is a legitimate answer, not an error. |
| error | The tool itself could not run (for example, an add-on is missing). |

Expanded, a row lists **findings**, each with a severity (error, warning or info), a message, and sometimes a **where** button that selects the named item in the Model editor. **Evidence** expands to the raw details. Below the findings are the tool's **limitations**: what it cannot tell you. Read them; they are as important as the verdict.

### 13.3 The checks

Each check is labelled with its maturity. **port** means an existing tool re-implemented here; **prototype** means a working early version; **proposed** means a minimal version of a published idea with no reference implementation.

| Check | In plain words |
|---|---|
| BioProof conservation proofs (port) | Finds quantities that a reaction network can never change, for example "A + B stays constant". It checks them with exact fractions, not rounded decimals. A law that fails the exact check gives a fail with the offending reaction as evidence. Needs the model only. |
| BioReceipt (port) | Looks for contradictions among the model's own numbers: parameter values, starting amounts, compartment sizes and linear rules. If they cannot all be true together, it reports a smallest set that clash, without saying which one is wrong. Linear relations only; it ignores dynamics. Needs the model only. |
| ChronoCell (prototype) | Asks whether measurements taken at different, staggered times could all describe one state that the model can actually reach. Needs data with a standard deviation for every value. It handles simple, non-stochastic models without events or delays. It depends on a separate tool installed outside Hwacha (see `docs/RUN.md`); without it, the row shows an error that says so. |
| ModelMRI residual diagnostics (port) | Simulates the model as written and tests whether the leftover differences from your data look like random noise. Patterns in the leftovers point to something the model misses. It needs at least 12 points per series. A fail means this set of parameters does not explain the data, not necessarily that the model structure is wrong. Needs model and data. |
| BioBit (proposed) | Asks which measured species are redundant for predicting a chosen target species. A **BioBit target** menu appears under the Data box once data is loaded and BioBit is ticked; choose the species to predict there. If a linear forecaster cannot predict the target well, the verdict is inconclusive. Needs model and data. |
| Check rate laws (port) | For each reaction, asks whether its formula is a correctly written instance of a known rate law (for example Michaelis-Menten) and points out likely slips. If no reaction matches a known law, the verdict is inconclusive, so "nothing was checked" never looks like "nothing was wrong". Needs the model only. |
| Structural checks (prototype) | Fast screens for species that are only produced or only consumed, reactions that never carry flux, unused parameters, negative values and stiffness (a model with very fast and very slow parts, which is hard to simulate). All are heuristics. Needs the model only. |

### 13.4 Common problems

- **Several rows say "inconclusive: Needs experimental data".** Paste data, or press **Use Calibrate data**.
- **ChronoCell is "inconclusive: Needs a measurement sd".** Add `_sd` columns.
- **BioBit is "inconclusive: Needs a target".** Load data first so the target menu appears.
- **Reports are per project.** A run still going when you switch projects is not stored.

Reports and the Data box are saved with the project.

## 14. The Scripts tab

A **script** is a short Python program. Python is a general-purpose programming language that scientists widely use for analysis. The Scripts tab lets you run your own code against the open model when the buttons of Hwacha do not do what you need, for example looping over many conditions or computing a custom summary.

### 14.1 The workspace

The tab has an editor, a console, and a **Files** list on the left. Across the top:

- **Examples…** replaces the editor text with a ready-made script: "Simulate and plot", "Parameter scan loop" or "Steady state + MCA". Unsaved edits are saved under their file name first, so nothing is lost.
- **Import…** loads a `.py` file from your computer into the editor.
- A **file name** box (the name is made to end in `.py`).
- **Save** writes the script to the project's folder; it shows "Save •" when there are unsaved changes. **Download** saves a copy to your Downloads folder.
- **Run** runs the script against the model in the editor. While it runs, the button becomes **Stop**.

In the Files list, the plus button (**New script**) starts a new script, the circular arrow (**Refresh file list**) rescans the folder, and clicking a name opens a script or previews an output file (text or an image). Each file has a **Delete** button that asks first (**Keep** or **Delete**). The folder is `~/Library/Application Support/Hwacha/projects/<project id>`, and the Files list shows its path. Deleting a project deletes this folder as well.

### 14.2 What a script can use

A script runs in a separate local `python3 -I` process. A notice at the top of the tab lists what is ready in it:

- `rr`: the model open in the editor, as a RoadRunner object. `rr.simulate(0, 50, 201)` runs a time course.
- `te`: the Tellurium Nitro library, and `np`: NumPy, for numerical work.
- `publish(table, columns=None)`: sends a table to the Results area. The first column becomes the horizontal axis. After a run, **Show in Results** appears above the console.
- `apply_model(antimony=None)`: proposes a model. When a script calls it, a bar appears: "Script proposed a model (N lines)." with **Apply** and **Discard**. Nothing changes until you press **Apply**; with no argument, it proposes the current model state (the Steady state example uses this to offer the steady-state values).

A run has a 600-second time limit. Output goes to the console, which keeps the latest 5000 lines.

**Warning.** A script runs with your user permissions. It can read and write your files and use the network. Run only code you trust. This includes code that an AI assistant wrote.

Example script, which simulates the model and publishes the result:

```python
res = rr.simulate(0, 50, 201)
print("final state:", dict(zip(res.colnames, res[-1])))
publish(res)
```

The script editor, file name and any pending proposal are saved with the project. The script files themselves stay in the folder.

## 15. The AI assistant

Hwacha has a chat panel where you can ask questions about the model, ask for explanations, or ask for a change. It is a text assistant. It reads the model and answers. It does not press Hwacha's buttons; for that, see section 16.

Open it with the toolbar button **Show AI assistant** or with **View > Chat**. It appears under the editor. The panel's buttons are **Chat History** (this project's earlier conversations; they are saved with the project, so a project shows only its own chats, and they are still there after you close the project or quit. A reply that was still arriving is kept as far as it got and marked "Stopped." With no project open, the panel shows the history that all projects shared before chat was saved per project; it is left in the window's storage and never shown inside a project), **Chat Settings** (API keys), **New Chat**, **Move chat beside the results** (docks it on the right; the button then reads **Move chat under the editor**) and **Hide chat**.

### 15.1 Choosing a provider

A **provider** is the service that does the thinking. The panel's **AI provider** menu lists the ones that are available on this Mac:

| Provider | What you need |
|---|---|
| Claude Code | The `claude` command-line program, installed and signed in. No key needed in Hwacha. |
| Codex | The `codex` command-line program, installed and signed in. |
| Anthropic API | An Anthropic API key. Enter it in the panel's key box or in **Chat Settings**. |
| OpenAI-compatible API | An OpenAI (or compatible) API key. |
| Local server | A model server running on this Mac: Ollama (port 11434), LM Studio (1234), llama-server (8080) or vLLM (8000). Detected automatically. |

A **Model** menu appears for the key-based and local providers. The command-line providers use whichever model they are configured for. **Rescan AI providers** looks again, for example after you start a local server. If a provider is unavailable, the message beside it says why. Keys are kept only in the window's memory, so you enter them again after the window reloads or the app restarts. They are sent only to the engine on your Mac, which passes them to the provider in memory; they are not written to disk.

### 15.2 Asking, and what is sent

1. Type in the message box and press the **Send message** button, or press ⌘↵ (this sends the message and does not run a simulation).
2. The first time you send to a provider in a session, Hwacha asks for consent, because your message and (if ticked) the model text leave your Mac for that provider. Allow it for the session or cancel.
3. The reply streams in. **Stop** interrupts it.

The check box **Include current model as context** is ticked by default and sends the model text with your question. Untick it to send only your words. The assistant also sees the earlier messages of the conversation. That is all it receives: Calibrate data and fit results, Validate reports and simulation results are not sent, so paste any numbers you want it to see into your message. The pathway chat (section 11.5) also sends the names of the nodes you selected.

### 15.3 Changes arrive as a proposal

When the assistant wants to change the model, it does not touch the editor. Its reply contains a **Proposed model** card showing how many lines were added and removed. **Show diff** displays a line-by-line comparison. **Apply to model** replaces the editor text with the proposal; it is greyed out when the proposal equals the current model. After applying, ⌘Z in the Model tab undoes it. If you never press Apply, nothing changes.

The assistant is told never to invent numbers: simulation, fit and validation results count only when Hwacha computed them. If it needs a number, it should say which tool produces it.

### 15.4 Skills, the router and Max Effort

The assistant has access to three **Skills**: bundles of reference notes on metabolic control analysis (`mca`), on building and editing pathway models (`pathway-modeling`), and on the Tellurium Python library and Antimony (`tellurium`). They come from the SB Modeling Agent project. The command-line providers read the files directly. With the other providers a Skill's index is added to the message only if the router loads it.

Press **Assistant settings** in the chat to open the options:

- **Recommend Skills** turns on the optional **Skill router**, a small helper that guesses which Skills a question needs. Choose the router: **Layla** is a small model that runs on your Mac. It must be installed once with `scripts/setup-layla.sh` (about 1.8 GB); the settings say "Layla needs setup" and list missing files until you do. **Jev** is a hosted service that needs a key. When you use it, it receives up to 2,000 characters of your latest message, the names of loaded Skills, recent message roles, whether a model is present, the step number and the Skill descriptions. The model text and earlier messages are not sent, but anything pasted into your latest message is. Jev is off by default. **Test** checks the router.
- **Auto-load confident Skills** loads the recommended Skill indexes automatically.
- **Max Effort** makes several provider calls per question: it plans, checks the evidence and audits its own reply. It is slower and uses more of your provider's quota. It may draft a script for a computation it could not do; run that script yourself in the Scripts tab.

The routers are aids, not authorities. In the project's own tests, Layla often recommended extra Skills, so expect some unneeded hints.

### 15.5 Problems

- **"The AI providers could not be listed: the Nitro engine is not reachable."** The engine is not running (section 19).
- **No provider is available.** Install Claude Code or Codex, enter an API key, or start a local model server, then press **Rescan AI providers**.
- **"Enter an API key above."** The chosen provider needs a key.

## 16. Using Hwacha from an outside AI tool (MCP)

**MCP** (Model Context Protocol) is a standard that lets an AI tool, such as Claude Code or Codex, call functions offered by another program. Hwacha includes an MCP server, so you can tell such a tool "load this model, fit it to my data and tell me what you find" and have it do the work.

The tools come in two kinds.

**App tools** (names starting `app_`) operate the open Hwacha window the way a person would. They create and open projects, edit the model, move sliders, simulate, calibrate, validate, run scripts and export. You can watch it all happen in the window, and projects they create show up in the project list. There are 39 of them. Hwacha must be running with a project window open; if it is not, the call fails with "The Hwacha app is not open".

**Headless tools** (no `app_` prefix) run in the MCP server's own copy of the engine, without the window. Use them when Hwacha is closed, or for batch work you do not need to watch. They include `load_model`, `get_model`, `inspect_model`, `simulate`, `steady_state`, `mca`, `parameter_scan`, `import_dataset`, `validate_calibration_problem`, `run_local_fit`, `run_multistart_fit`, `run_global_fit`, `run_hybrid_fit`, `get_fit_results`, `export_calibration_problem` and `propose_parameter_update`, plus one tool for every other feature, named by turning the feature's name into underscores (for example `val_run_all`).

### 16.1 Connecting

For Claude Code, run in Terminal, replacing the two paths with your own:

```sh
claude mcp add hwacha -- "$HOME/Library/Application Support/Hwacha/python/bin/python3" <path-to-hwacha>/server/mcp_server.py --root <dir>
```

`<dir>` is the one folder the server may read and write, for example `~/models/glycolysis`. Add `--scope user` to make it available in every project. Check with `claude mcp list` or `/mcp` inside Claude Code.

For Codex, use `codex mcp add hwacha -- …` with the same program and arguments, or put the same command in `~/.codex/config.toml` under `[mcp_servers.hwacha]`. See `docs/MCP.md` for the exact lines.

Start every session with `app_status`. It tells the tool what the window shows and confirms the app is open.

### 16.2 The app tools

| Group | Tools |
|---|---|
| Window | `app_status`, `app_ui_show` (switch tabs, panels, sliders, chat or theme) |
| Projects | `app_projects_list`, `app_projects_create`, `app_projects_open`, `app_projects_rename`, `app_projects_close`, `app_projects_delete` |
| Model | `app_model_get`, `app_model_set`, `app_model_undo` (undo or redo, like ⌘Z) |
| Examples and BioModels | `app_examples_list`, `app_examples_load`, `app_biomodels_search`, `app_biomodels_open` |
| Simulation | `app_sim_time_course`, `app_sim_steady_state`, `app_sim_scan` |
| Sliders | `app_sliders_set`, `app_sliders_reset`, `app_sliders_copy_to_model` |
| Calibration | `app_calibrate_import`, `app_calibrate_data`, `app_calibrate_parameters`, `app_calibrate_run`, `app_calibrate_apply`, `app_calibrate_export` |
| Validation | `app_validate_run` |
| Pathway | `app_pathway_graph`, `app_pathway_edit`, `app_pathway_apply`, `app_pathway_discard` |
| Scripts | `app_scripts_list`, `app_scripts_save`, `app_scripts_run`, `app_scripts_read`, `app_scripts_proposal`, `app_scripts_delete` |
| Export | `app_export` (SBML, Antimony, Python, SED-ML, OMEX or CSV) |

### 16.3 Safety and limits

- **Permanent actions need confirmation.** `app_projects_delete`, `app_scripts_delete` and removing a Calibrate experiment (`app_calibrate_data` with `remove: true`) are refused unless the call passes `confirm: true`. A well-behaved tool asks you first.
- **Changes are reversible where possible.** `app_model_undo` reverses model sets, Pathway and Calibrate applies and slider copies. `app_sliders_reset` undoes slider moves. `app_pathway_discard` drops a staged edit.
- **Edits are staged.** Pathway edits and script-proposed models wait for an apply call, exactly as in the app.
- **The tool can run Python.** `app_scripts_run` runs code with your user permissions in the Scripts tab, where you can see it. There is no general shell tool, and the server refuses all `script.*` and `ai.*` features (the assistant is only reachable through the chat panel).
- **File access is limited** to the folder named by `--root`, including through `..` or links.
- **Time.** Each app tool waits up to 120 seconds by default. Pass `timeoutSec` (up to 3600) for long calls such as `app_calibrate_run` with Thorough or Ultra.
- **Size.** One reply is capped at about 4 MB of text (the limit that MCP clients tolerate). A larger result fails with a message that says "Ask for less: fewer selections, points or replicates." Ask for fewer variables, fewer points or fewer replicates. `app_sim_time_course` also returns at most 2000 rows and says when it has thinned them.
- **Screen locks and hidden windows.** The window must stay awake for app tools to run. If a call times out while the Mac is locked or the window is hidden or minimised, unlock it and bring Hwacha to the front.
- **Cancelling.** The MCP cancel message stops the wait, but the action may still finish in the app.

The server needs no Python packages beyond Hwacha's own environment. It talks to the engine at `ws://127.0.0.1:47137`. `docs/MCP.md` has the complete tool reference.

## 17. Exporting

Everything Hwacha can save to a file, and what each file is for:

| Output | Where | What it is for |
|---|---|---|
| Antimony (`.ant`) | **File > Download as Antimony**, or the toolbar button **Save model as Antimony** | The model as readable text. Best for backups and for sharing with Hwacha or Iridium users. |
| SBML (`.xml`) | **File > Download as SBML** or **Export > SBML** | The standard exchange format, accepted by most modelling software and by journals. |
| Python script | **Export > Python script (Tellurium Nitro)** | A script that repeats your model and the current time-course settings in Python. |
| SED-ML | **Export > SED-ML** | A standard description of a simulation experiment: which model, which time range, which output. For reproducibility. |
| COMBINE archive (`.omex`) | **Export > COMBINE archive (.omex)** | A single zip-like package that holds the SBML model and its SED-ML description together. |
| Time-course or scan table | The download icon on the **Text View** tab | The numbers in a CSV file. |
| Steady-state table | The download icon beside each table | One table as CSV. |
| 2D plot | **Export PNG / SVG / PDF** under the plot | A picture for papers and slides. SVG stays sharp at any size. |
| 3D plot | The download icon on the **3D** tab | PNG or PDF. |
| Calibration problem and result | **Export JSON** on the Results step | The data, parameters, settings and result in one file. |
| Fitted trajectories | **Export CSV** on the Results step | Fit and data side by side in long format. |
| Calibration script | **Export Python script** on the Results step | A standalone program that repeats the fit. |

Downloads go to your Downloads folder. If a file with that name exists, a number is added.

**Export > Record experiment (@sim)** is different: it does not create a file. It appends a comment to the model that records the current start time, end time and number of points, labelled `@simulate exp1` (or the next unused number). It lets a model carry its own simulation settings. Undo with ⌘Z.

The Export menu uses the model and time-course settings that are open now.

## 18. Settings and appearance

**View > Settings…** opens the Settings dialog, which has two groups.

- **Appearance.** **Theme** offers **System**, **Light**, **Dark**, **Very Dark**, **Monokai** and **Catpuccin**. System follows the macOS setting and switches between Light and Dark by itself. **Editor Font Size** goes from 8 to 32 and applies to the Model editor and the script editor.
- **Simulation.** **Simulator** offers **RoadRunner Nitro** (the default), **COPASI** and **libsbmlsim**. RoadRunner Nitro is the local engine that every other feature also uses. COPASI and libsbmlsim are alternative calculators that run inside the window; they are provided because Iridium offered them. libsbmlsim cannot compute steady states, so the Steady State panel disappears while it is selected. The stochastic option is only offered on Nitro. This setting is not saved per project, and changing it reloads the model. Calibrate, Validate and the MCP tools always use Nitro.

The **status bar** at the bottom shows:

- The model status and the "Saving…" message (section 6.1).
- The **engine indicator**, a coloured dot with a label: **Nitro** (connected), **Nitro: reconnecting** or **Nitro: offline**. Hover for the address and response time, or click it to check again. While the engine is offline, a red banner in the Results area says "Nitro engine offline… Simulations are disabled until it reconnects." with a **Retry** button.
- The **theme button**, which shows the current theme and cycles through System, Light, Dark, Very Dark, Monokai and Catpuccin when clicked.

The **Help** menu has **Help** (opens the project's README on GitHub, at github.com/gshinkimchi/hwacha), **Antimony Reference** (online language documentation), **GitHub** (the project page, github.com/gshinkimchi/hwacha) and **About**. The **About** dialog shows the version, the engine, the versions of the in-window libraries (Antimony, libSBML, COPASI and libsbmlsim) and the licence note.

## 19. Troubleshooting

**The engine indicator says "Nitro: offline" or simulations are disabled.** The engine, which the app starts for you, is not answering. Click the indicator or **Retry**. If it does not recover, quit and reopen the app. If the app cannot start its engine, the window shows the end of the log below. If you are running from source, start the engine with `scripts/dev.sh`.

**Where the log is.** `~/Library/Logs/IridiumNitro.log`. Open it with the Console app or `tail` in Terminal. It records the engine's start-up and errors. Include its last lines when you report a problem.

**"Model Error: …" in the status bar.** The message names the problem. See section 6.3.

**"Project open in another tab."** A project can be open in only one window at a time. Close the other window that has it open. If you see no other window, a previous session may not have released it; quit Hwacha completely (⌘Q) and reopen it. The message "Tabs out of sync. Please refresh all tabs." means two windows disagree about the stored data; close all but one, then reload with ⌘R.

**An example replaced my model.** Examples replace the open project's model as one undoable edit (section 5.3). Press **Undo** in the message, or ⌘Z in the Model tab. If you have edited since, press ⌘Z repeatedly, or use **History** (section 10) to restore an earlier run's text.

**A fit will not converge, or the intervals are missing.** See section 12.5.

**A Validate tool says "error".** Open the row. ChronoCell needs an external tool that is not part of Hwacha. Other errors show the message from the failing tool; the other tools still run.

**The AI assistant cannot find a provider.** Section 15.5.

**An MCP call times out.** Unlock the Mac, bring Hwacha to the front, and pass a larger `timeoutSec` for long operations (section 16.3).

**The window seems stuck while saving.** Hwacha waits for a pending write before quitting, with a timeout. A crash or force quit loses at most about the last second of edits.

**A BioModels model will not open.** Opening needs internet access to download the file. Searching alone works offline.

**macOS refuses to open the app.** The app is not signed by a registered developer. Right-click it, choose **Open**, then **Open** again.

**Reporting a bug.** If the window shows "Unexpected Error Occurred", it displays a text box with details and a **Create GitHub Issue** link, which opens the issue page of github.com/gshinkimchi/hwacha. Copy the text into the issue.

## 20. Glossary

**Annotation.** A link from a name in the model (such as a species) to an entry in a public database, which says exactly what the name means.

**Antimony.** The text language in which Hwacha models are written (section 6).

**AIC, BIC.** Scores for comparing fits that reward a good match and penalise extra parameters. Lower is better; compare only between fits to the same data.

**Assignment rule.** A statement `x := formula` that keeps a quantity equal to a formula at all times.

**Bounds.** The lowest and highest values a fit may choose for a parameter.

**BioModels.** A public collection of published biological models (section 5.4).

**Boundary species.** A species whose amount is held fixed (written with `$`).

**Calibration, fitting.** Adjusting model parameters so that simulated results match measurements (section 12).

**Compartment.** A region with a volume, such as a cell, in which species sit.

**Concentration control coefficient.** How much a 1% change in one reaction's speed changes a species' steady amount.

**Condition number.** A number that is large when the data cannot separate the parameters from each other.

**Confidence interval (95% CI).** A range of parameter values consistent with the data.

**Control coefficient.** A number from metabolic control analysis that measures how much influence one step has.

**COMBINE archive (OMEX).** A package that bundles a model and a description of how to simulate it.

**Cost.** The score a fit tries to make small; lower means closer to the data.

**Differential evolution.** A global search method that keeps a population of candidate answers.

**Eigenvalue.** A number describing how a system responds to a small push from its steady state; negative real parts mean it recovers.

**Elasticity.** How strongly one reaction's rate responds to one species.

**Engine.** The local program that carries out simulations (RoadRunner Nitro).

**Event.** A rule that changes values when a condition becomes true.

**Experiment.** In Calibrate, one table of measurements with its own starting conditions.

**Flux.** The rate at which material flows through a reaction or pathway.

**Flux control coefficient.** How much a 1% change in one reaction's speed changes the flux through another.

**Gillespie method.** A way of simulating random individual reaction events (a stochastic simulation).

**Global search, local search.** A local search improves a starting guess to the nearest best value. A global search explores widely first.

**History.** The list of your recent runs (section 10).

**Initial conditions.** The amounts and parameter values at the start of a simulation.

**Jacobian.** A table of how fast each species' rate of change responds to each other species.

**MCP.** Model Context Protocol, a standard that lets AI tools call functions in other programs (section 16).

**Metabolic control analysis.** A framework that measures how much control each step has over a pathway.

**Model.** A written description of a system that can be simulated.

**Multistart.** Running a local search from many different starting points.

**Nitro.** Short for RoadRunner Nitro, Hwacha's simulation engine.

**Objective.** The rule that scores how far a model is from data.

**Observable.** A quantity computed from model values that is compared to a measurement.

**Overlay.** Experimental data drawn on top of a simulation plot.

**Parameter.** A number in a model, such as a speed constant.

**Parameter scan.** Repeating a simulation while one number is varied.

**Pending edit.** A change waiting for you to apply or discard it (Pathway, Scripts, AI).

**Preset.** A saved collection of choices: a fit preset (Quick to Ultra) or a graph preset (Dark, Winter, Beach, your own).

**Project.** A model together with everything done with it.

**Proposal.** A suggested model change from the AI assistant or a script. It changes nothing until you apply it.

**Rate law.** The formula that says how fast a reaction runs.

**Rate rule.** A statement `x' = formula` that sets how fast a quantity changes.

**Reaction.** A process that turns some species into others.

**Residual.** In a fit, the difference between model and data. In steady state, the size of the leftover rates of change. Near zero is good in both senses.

**RMSE.** The typical size of the residuals, in the data's units.

**SBML.** A standard file format for exchanging models between programs.

**SED-ML.** A standard format that describes a simulation experiment.

**Skill.** A bundle of reference notes that the AI assistant can read (section 15.4).

**Slider.** A control that changes one value and re-simulates (section 9).

**Species.** A substance in a model whose amount is followed.

**Steady state.** A condition in which no amount changes any more (section 7.2).

**Stochastic.** Involving randomness; a stochastic simulation follows individual molecules.

**Stiffness.** A model with very fast and very slow parts together, which is hard to simulate.

**Time course.** A simulation of amounts changing over time.

**Verdict.** The overall result of a Validate check: pass, fail, inconclusive or error.

## 21. How it is built, credits and licence

**The window.** Hwacha is a native Mac program (written in Swift) that opens a single window containing a web view. It starts the engine server when it launches and stops it when it quits, and it waits for pending saves before quitting.

**The interface.** Everything inside the window is a web page built with React and TypeScript. It is a fork of WebIridium, with the Monaco editor for text and ECharts for plots. The page is served under the address `/hwacha` on a local port.

**The engine server.** A Python program listens on `ws://127.0.0.1:47137` (a WebSocket, a kind of local connection) and answers requests from the interface: simulate, fit, validate, edit a pathway, run a script, talk to an AI provider, export. Features live in separate Python modules. A launcher also serves the interface files on `http://127.0.0.1:47138/hwacha/`. The MCP server is a separate Python program that talks to the same engine.

**The Rust engine.** The calculations themselves are done by RoadRunner Nitro, a simulation engine written in Rust and reached through the Tellurium Nitro Python package. `scripts/setup-engine.sh` builds the engine from the `libroadrunner_nitro` folder in this repository (with Rust's `cargo`) and installs only Tellurium Nitro's Python layer from a separate tellurium-nitro checkout. The older libRoadRunner library is deliberately not installed.

**Where things are stored.** Projects live in the window's browser storage. Script files live in `~/Library/Application Support/Hwacha/projects/`. Hwacha's Python environment is `~/Library/Application Support/Hwacha/python`. The log is `~/Library/Logs/IridiumNitro.log`. User-made graph presets and assistant settings are kept in the window's storage as well, and so is the older chat history that all projects shared (shown only when no project is open); each project's own chat is saved with the project. API keys are kept only in memory.

**Credits.**

- **Iridium** and **WebIridium** are by the Sauro Lab at the University of Washington. Upstream work was supported by NIH/NIBIB grant P41EB023912. Hwacha is an independent fork and is not endorsed by the upstream authors or funders.
- **RoadRunner Nitro** and **Tellurium Nitro** are by gshinkim.
- **libRoadRunner**, **Antimony** and **Tellurium** come from the sys-bio group.
- The assistant's definition and its Skills (`tellurium`, `pathway-modeling`, `mca`) are adapted from the SB Modeling Agent.

**Licence status.** Desktop Iridium is MIT licensed. The repository records no published licence for the WebIridium interface. Keep this repository private and obtain a licence or written permission before sharing or publishing Hwacha.

**More detail.** `docs/RUN.md` (building and running), `docs/MCP.md` (the full MCP tool reference), `docs/CALIBRATION.md` (how the fitting engine works), `docs/CONTRACTS.md` (the messages between interface and engine) and `docs/BENCHMARKS.md` (engine timing).
