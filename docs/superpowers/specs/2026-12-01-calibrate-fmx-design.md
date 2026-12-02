# Calibrate rebuilt on the ModelFittingFMX design

Date: 2026-12-01. Status: draft for owner approval.

## Intent

Hwacha's Calibrate workspace is not good enough for real fitting work. The owner wants it replaced by the
design of Prof. Sauro's ModelFittingFMX (github.com/hsauro/ModelFittingFMX, Delphi/FireMonkey), rebuilt in
pure Rust inside Hwacha. FMX's design is the target; its code and its bugs are not. FMX's `specification.md`
(sections 6, 8, 11.1 to 11.2, 13.4, 13.6, 14) is the reference for behaviour wherever this document is silent.

Audience (from FMX's README): people new to systems biology who need to fit a kinetic model to measurements
without learning PEtab.

## Goals

1. Calibrate uses FMX's layout: a persistent plot on the right, and on the left a tabbed upper region
   over a fixed lower region that holds the parameter grid and the optimizer and Run controls.
2. Data entry like FMX: an editable grid with import, paste and clear, inline `value +/- error`, and an
   empty cell meaning a missing value. Time-course and steady-state / dose-response kinds.
3. Multiple datasets and per-dataset conditions, revealed in FMX's levels 0 to 3 (13.4): nothing appears
   until the data needs it.
4. FMX's parameter grid, including the linear / log10 scale column with automatic choice (14.3 to 14.4).
5. FMX's optimizers: Levenberg-Marquardt, Nelder-Mead, Differential Evolution, Particle Swarm, with an
   optional Levenberg-Marquardt polish after a global run. Max iterations and tolerance are exposed.
6. FMX's results: a copyable report (SSR, chi-square, RMSE, R-squared, AIC, AICc, iterations, converged),
   fitted values with standard errors, a correlation matrix grid, covariance and correlation in the report,
   residual stems, profile likelihood and bootstrap.
7. FMX's weighting (13.6): relative weighting by default, per-dataset multipliers, imported error bars
   taking precedence, and each dataset's share of the total error shown after a fit.

## Non-goals

- A model editor inside Calibrate. FMX's Model tab is dropped: Hwacha already has one editor, and a second
  would drift from it.
- Worker processes. FMX needs them because libRoadRunner is not thread-safe. libroadrunner_nitro is
  thread-safe, so any parallelism uses threads.
- FMX level 4 (observables with scaling factors, offsets or fitted noise). FMX defers it too.
- FMX's pre-release `.mfit` files.
- A plot styling editor opened by double-click. In Hwacha, double-click resets the view, and styling lives
  in the existing Graph options pane.

## Anti-goals (failure even if it technically works)

- Level 0 gets harder. One model and one data file must take no more clicks or controls than in FMX.
- Hand-rolled numerics. Every optimizer, profile, bootstrap, scale transform and steady state goes through
  libroadrunner_nitro. `engine/features/calibration/src/opt.rs` currently hand-rolls LM, Nelder-Mead,
  L-BFGS-B and dual annealing. These are replaced by nitro's `fit::lm`, `fit::nm`, `fit::lbfgsb` and
  `fit::global`. Dual annealing has no nitro version and is dropped.
- Breaking the AI assistant or MCP. The `calib.*` handlers (docs/CONTRACTS.md, Calibration) are what the
  in-app AI and `hwacha mcp` drive. They may grow new fields but must keep working, and every new
  capability (profile, bootstrap, weighting) gets a handler the AI can call.
- Carrying FMX's known bugs. Its README lists plot styling lost on redraw. Hwacha keeps styling in
  settings, so it does not apply. Any other FMX bug found while porting is fixed, not copied.

## Constraints

- Pure Rust and egui, using the existing `elegance` widgets. No server, no Python, no browser libraries.
- Numerics only in libroadrunner_nitro, pinned in `engine/Cargo.toml`. If nitro lacks something, the gap
  is reported with the exact API needed. It is not hand-rolled.
- Engine/app split: the engine (`engine/features/calibration`) owns parsing, the problem, fitting and
  statistics. The app (`app/src/workspaces/calibration.rs`) only edits the problem and shows results, as
  it does today.
- Tests: kittest UI tests with snapshots in `app/tests/`, engine tests in `engine/features/calibration/tests/`.

## What exists today (reuse, do not rebuild)

- Engine: CSV/TSV/JSON parsing with wide and long layouts, `sd` and replicate columns, mapping guesses,
  experiments with conditions, parameter suggestions with bounds and log flags, validation, nitro fitting
  (trf, lbfgsb, de, pso, shade, multistart, hybrid), RMSE and AIC, PEtab import, and a Python script export.
- App: four steps (Data, Parameters, Run, Results), presets (Quick, Balanced, Thorough, Ultra), a progress
  trace, fit, trace and residual plots, and the shared `plot_y`, `reset_view_button` and `series_color`.
- nitro (`src/fit/`): `lm`, `nm`, `trf`, `lbfgsb`, `global` (de, pso, shade), `profile`, `bootstrap`
  (parametric and nonparametric), `Scale` (lin, log, log10), weighted `Data`, and conditions with
  steady-state measurements (time `inf`) and pre-equilibration.

## Approaches considered

- **A. FMX layout inside the Calibrate tab (chosen by the owner).** Calibrate takes over the workspace area
  with FMX's arrangement and drops FMX's Model tab, because Hwacha's editor is the model. It is faithful to
  the design and reuses the model, sliders and AI. The cost is that Calibrate does not follow Hwacha's
  "settings left, model middle, output right" rule, and the model editor is hidden while calibrating.
- B. FMX pieces in Hwacha's three columns. This keeps consistency, but the plot and the data grid would
  share one cramped column, and it reads less like FMX.
- C. A separate fitting window with its own Model tab. This is the most faithful, but it gives two model
  editors and two apps glued together.

## Design

### Layout

```
+-- Calibrate ----------------------------------------------------------------+
| [ Data ][ Results ]               |  Fit plot: data points + error bars,    |
|  <active tab>                     |  model curves in the same colour        |
|                                   |  [Reset view] [Residuals...]            |
|-----------------------------------|-----------------------------------------|
| Parameters                        |  Residuals: stems to a zero line        |
|  fit | id | initial | lower |     |  (or the profile / bootstrap view       |
|  upper | scale | fitted | +/-     |   when one is open)                     |
| Optimizer [LM v] max iter [ ] tol |                                         |
| [Run] [Cancel]  iter 41  chi2 0.12|                                         |
+-----------------------------------+-----------------------------------------+
```

- There is a vertical splitter between left and right, a horizontal splitter between the tabs and the
  parameter panel, and another between the fit and residual plots. Splitter positions are stored in
  Settings.
- The fixed lower-left panel stays visible on both tabs, because it is what the user drives during fitting.
- The model is the current Hwacha model. A line at the top of the Data tab names it, with an "Edit model"
  link that switches to the model view. A model change marks the last fit as stale.
- The four-step bar and the presets are removed. The FMX layout replaces them.

### Data tab (FMX 6.2 and 13.4)

- **Level 0:**
  - Controls: [Import CSV] [Paste] [Clear], a summary line ("14 rows, 4 mapped"), and Kind (Time course or
    Dose response).
  - The grid is editable. The first column is the independent variable. A cell is a number, `value +/-
    error`, or empty (missing).
  - A row of mapping dropdowns sits above the columns, filled from the engine's mapping guess. Weighting
    sits on the same row as Kind.
- **Dose response:** the independent column is a swept boundary species or parameter, chosen in a dropdown.
  It becomes one nitro condition per row with steady-state measurements (time `inf`).
- **Level 1 (two or more datasets):** a dataset list appears at the left of the tab with a tick box and a
  short summary per row, plus [+] and [-]. Below the grid sits one line: "Conditions: same as the model
  [Change...]".
- **Level 2:** Change... opens a two-column quantity/value list for the selected dataset. The dataset list
  shows each dataset's differences ("glucose 10.0").
- **Level 3:** a value can be ticked "unknown, estimate it". This adds a row to the parameter grid, named
  and ticked for fitting.
- **Problem summary line:** for example, "5 data sets · 110 measurements · 9 species · 1 condition · 12
  parameters to fit".
- **Error share:** after a fit, each dataset row shows its share of the total error as a percentage.

### Weighting (FMX 13.6)

- Per dataset: Uniform, Relative (mean), Relative (mean square), Relative (SD), and a per-dataset
  multiplier. Imported `+/- error` values take precedence where present.
- The default is Relative (mean), because FMX makes relative the default. With one dataset, Uniform and
  Relative give the same fit up to scale, so level 0 sees no difference.
- Weights reach nitro through its weighted `Data`, or the per-measurement noise, whichever its API takes.
- **Noise scale (my call, following FMX 11.2a).**
  - Relative and Uniform weights are relative only. After the fit, the engine estimates the residual
    variance (reduced chi-square) and rescales the weights before calling nitro's `fisher`, `profile` and
    `bootstrap`. Standard errors, profile thresholds and the parametric bootstrap then match FMX
    (`best x (1 + chi2/dof)`).
  - Imported `+/- error` values are true measurement SDs and are not rescaled, following the COPASI and
    PEtab convention.
  - The rescale is one scalar multiply, as `nitro.rs` already does for `sse`. It is not hand-rolled numerics.
- **The existing `objective` field (my call).**
  - Weighting replaces it in the UI. `sse` maps to Uniform, and `wlsq` maps to imported errors.
  - `gauss_nll` (one fitted noise SD per observable) stays available as a weighting choice, "Estimate noise
    per observable", under More methods, so nothing regresses.
  - Old AI and MCP payloads that send `objective` keep working through this mapping.

### Parameter grid (FMX 6.3 and 14)

- Columns: fit, id, initial, lower, upper, scale (linear or log10), fitted, +/- error. Values are always
  typed and shown in model units.
- Scale defaults to log10 when both bounds are positive and span 100x or more. If the lower bound is 0 or
  below, it reverts to linear and the status line says once: "lower bound must be above zero for log10,
  scale set to linear".
- Log10 standard errors are shown in model units with the delta method (`value * ln(10) * sigma_log10`).
  The report notes that the interval is really multiplicative.
- [Reset parameters] restores pre-fit values. [Apply to model] writes the fitted values into the model
  (this exists today).

### Optimizer and run (FMX 6.4 and 11.1)

- Methods: Levenberg-Marquardt, Nelder-Mead, Differential Evolution, Particle Swarm. Global methods have a
  "Polish with Levenberg-Marquardt" tick box, on by default.
- Hwacha's other nitro methods (trf, lbfgsb, shade, multistart) sit behind a "More methods" disclosure.
  They work today, and dropping them would be a regression.
- Fields: max iterations and tolerance. Global methods also get population size and seed.
- The fit runs off the UI thread. The progress line shows iteration and current chi-square. Cancel stops it.
  If nitro's optimizers cannot be cancelled mid-run, report the API gap; do not fake it.

### Results tab (FMX 6.5 and 11.2)

- A copyable report with SSR, chi-square, RMSE, R-squared, AIC, AICc, iterations and converged. AIC uses
  `N ln(SSR/N) + 2K`, with K = fitted parameters + 1, and AICc adds the small-sample term. Both are hidden
  when undefined. The report also holds the covariance and correlation matrices as monospaced blocks.
- **Which residuals (my call).**
  - SSR, chi-square and the FMX AIC/AICc use weighted residuals. RMSE and R-squared use raw residuals, per
    observable and overall.
  - The contract's existing likelihood-based `aic`, `aicc` and `bic` keep their meaning. The FMX values are
    added as `ssr_aic` and `ssr_aicc`, so the AI never compares numbers on different bases.
- A fitted values table: parameter, initial, fitted, +/- error.
- A correlation matrix grid, shown when a Jacobian at the optimum is available. Otherwise it reads "not
  available for this method; use bootstrap".
- [Profile likelihood...] profiles the ticked parameters with nitro's `profile`. The curves appear in the
  lower-right plot with the threshold line. Each parameter gets a verdict: identifiable, or open on the
  lower or upper side. Results arrive per parameter as they finish.
- [Bootstrap...] runs N replicates with nitro's `bootstrap` (nonparametric by default). It shows a
  histogram per parameter in the lower-right plot and percentile intervals in the report.
- Everything on this tab can be selected and copied, like the steady-state tables.

### Plots (FMX FR-16 to FR-18a)

- Fit plot: data points with Y error bars from `+/- error`, included in autoscale. Model curves use the
  same colour as their data.
- Clicking a legend entry hides a series. Hidden series stay listed, dimmed, and do not affect autoscale.
- Residual plot: one stem per point to a zero line. "Residuals..." picks which columns to show, and the
  choice persists.
- Both plots use `plot_y` and the shared Reset view, so the y-axis lock, grid and refit rules from earlier
  work apply.

### Saving

- The calibration state lives in the Hwacha project: datasets with the cell text as typed, mapping,
  weights, conditions, parameter rows, optimizer settings, the last result with AIC/AICc and the
  correlation matrix, and splitter positions. It is saved and dirty-tracked with the rest of the project.

### Engine and AI surface

- Extend `calib.*`. The problem gets the dataset kind, swept quantity, weighting mode and multiplier, and
  per-parameter scale. The result gets R-squared, AICc, the covariance and correlation matrices, per-dataset
  error share and standard errors. New handlers: `calib.profile` and `calib.bootstrap`, both with progress.
- Remove `opt.rs`, rerouting LM and Nelder-Mead to nitro and dropping dual annealing.
- Keep the PEtab import (an Import menu item on the Data tab) and the Python script export.
  **(my call)** The script refuses, with a clear reason, any problem it cannot express: dose response,
  relative weighting, or per-dataset conditions. It already refuses pso and shade the same way.

## Left to the builder

- Widget composition, splitter mechanics, the exact grid widget (egui has none built in, so build the
  smallest editable table that does the job), and handler payload field names, documented in CONTRACTS.md.
- How weighting maps onto nitro's `Data` weights versus noise sigma.
- Test breakdown. At minimum: a level 0 end-to-end fit test, a dose-response fit test, a log10 scale
  fallback test, a profile test, a bootstrap test, and snapshots of both tabs in light and dark.
- Migration of any saved Calibrate state from the old layout. The old fields can be dropped if migration
  costs more than a few lines.
