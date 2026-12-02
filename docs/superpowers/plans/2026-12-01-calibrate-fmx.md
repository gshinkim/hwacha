# Calibrate on the ModelFittingFMX design: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace Hwacha's four-step Calibrate workspace with ModelFittingFMX's layout and features, in pure Rust, on libroadrunner_nitro.

**Architecture:**
- **Engine** (`engine/features/calibration`): grows the `calib.*` problem and result (weighting, dose response, stats) and adds `calib.profile` and `calib.bootstrap`. Every optimizer runs on nitro, and `opt.rs`'s hand-rolled methods go.
- **App** (`app/src/workspaces/calibration.rs`): becomes a `wide()` workspace whose `output` draws FMX's layout. The tabs (Data, Results) and the fixed parameter panel are on the left; the fit and residual plots are on the right.

**Tech Stack:** Rust, egui + egui_plot + elegance, egui_kittest, serde_json, libroadrunner_nitro `fit::{lm, nm, trf, lbfgsb, global, profile, bootstrap, optimize::fisher}`.

**Spec:** `docs/superpowers/specs/2026-12-01-calibrate-fmx-design.md`. FMX reference: `specification.md` in github.com/hsauro/ModelFittingFMX (sections 6, 8, 11.2a, 11.2c, 13.4, 13.6, 14).

## Global Constraints

- Pure Rust and egui, with `elegance` widgets. No new dependencies, no server, no Python, no browser libraries.
- Numerics only through libroadrunner_nitro at the rev pinned in `engine/Cargo.toml`. A missing nitro API is reported with its exact signature, never hand-rolled.
- The engine owns parsing, the problem, fitting and statistics. The app only edits the problem and shows results.
- `calib.*` stays backward compatible. Old payloads keep working, and fields are added, never renamed. Every field change is written into `docs/CONTRACTS.md` (Calibration) in the same task.
- `AIC = N·ln(SSR/N) + 2K`, with K = fitted parameters + 1. `AICc = AIC + 2K(K+1)/(N−K−1)`, null when N ≤ K+1. Both are null when SSR = 0.
- The scale defaults to log10 when `lower > 0` and `upper/lower ≥ 100`. When lower ≤ 0, it reverts to linear and shows: `lower bound must be above zero for log10, scale set to linear`.
- Log10 standard error in model units: `value * ln(10) * sigma_log10`.
- Relative and Uniform weights are relative. After a fit they are rescaled by sqrt(reduced chi-square) before `fisher`, `profile` and `bootstrap`. Imported `+/- error` values are true SDs and are never rescaled.
- Commit as gshinkim with no co-author trailer. Run `graphify update .` after code changes. Each task ends with `cargo test` passing in the crate it touched.

## Review Focus

1. A grid cell with junk (`abc`, `1.2 +/-`, `1,5`) is kept as typed, marked red with a reason, and blocks Run with a message naming the dataset, row and column. It is not silently dropped. Owned by Task 2 (engine parse) and Task 8 (app).
2. A mapped column that is entirely empty is a validation error naming the column, not a fit on zero points. Owned by Task 2.
3. A log10 parameter whose initial value is 0 or outside its bounds is clamped into bounds with a status message, never NaN. Owned by Task 10.
4. Cancel during a profile or bootstrap keeps the parameters and replicates that finished, and the UI returns to idle. Owned by Task 6 (engine) and Task 11 (app).
5. A dose-response point with no steady state is reported with its dose value, not as a bare "no steady state". Owned by Task 4.

---

## Engine (crate `engine/features/calibration`)

### Task 1: Every optimizer on nitro; remove hand-rolled ones

**Files:**
- Modify: `engine/features/calibration/src/lib.rs` (`local`, `global`, `run_fit`, method validation), `src/nitro.rs` (`run`), `src/opt.rs`
- Test: `engine/features/calibration/tests/fit.rs`, `tests/parity.rs`

**Interfaces:**
- Produces: `method` values `lm` and `nelder` now run inside `nitro::run` via `fit::lm::lm` and `fit::nm::nelder_mead`, with nitro's `cancel` hooks. `dual_annealing` is refused by `calib.validate` with the error `dual_annealing was removed; use de or pso`.
- `opt.rs` keeps only `Rng`, `lhs` and `sobol`, which are samplers, not optimizers. `lm`, `lbfgsb`, `nelder` and `dual_annealing` are deleted.
- A model `nitro::map` refuses now returns that Err as the fit error. Hwacha's finite-difference fallback path is deleted with them.

- [ ] **Step 1: Write the failing tests**
  - `lm_and_nelder_run_on_engine`: fit the fixture model with `method:"lm"` and with `"nelder"`. Assert `status == "converged"` and `derivatives == "sensitivities"` for lm. Assert the estimates are within 1e-3 relative of the trf estimates on the same problem.
  - `dual_annealing_refused`: `calib.validate` with `method:"dual_annealing"` returns `ok:false`, and errors contain `dual_annealing was removed; use de or pso`.
  - `hybrid_polishes_with_lm`: `method:"hybrid", options.local:"lm"` is accepted and converges.
- [ ] **Step 2: Run them and check they fail**
  - Run `cd engine && cargo test -p hwacha-calibration --test fit lm_and_nelder_run_on_engine dual_annealing_refused hybrid_polishes_with_lm`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**
  - Add `"lm"` and `"nelder"` arms to `nitro::run`'s method match, using the existing `Run` residual and cost wrappers.
  - Allow `local` ∈ {trf, lbfgsb, lm} for hybrid.
  - Delete the fallback branch in `run_fit` and the dead `opt` functions.
  - Remove `lm`, `nelder` and `dual_annealing` from `parity.rs`'s method list.
  - Remove `dual_annealing` from the method list in CONTRACTS.md.
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cd engine && cargo test -p hwacha-calibration`.
  - Expected: all pass.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: lm and nelder on nitro, hand-rolled optimizers removed"`

### Task 2: Data cells with `value +/- error` and missing values

**Files:**
- Modify: `engine/features/calibration/src/data.rs`, `src/lib.rs` (`validate_problem`)
- Test: `engine/features/calibration/tests/fit.rs`

**Interfaces:**
- Produces: `pub fn cell(s: &str) -> Result<Option<(f64, Option<f64>)>, String>` in `data.rs`. Blank → `Ok(None)`. `"2.5"` → `Some((2.5, None))`. `"2.5 +/- 0.3"` and `"2.5±0.3"` → `Some((2.5, Some(0.3)))`. Anything else → `Err("not a number: '<text>'")`.
- `calib.parseData` result gains `cells: [[string]]` (the raw text, row-major) and `errors: [{row, column, message}]`.
- `observables[*].sd` is filled from `+/-` parts. A missing value is `null` in `values`.
- `validate_problem` errors on an all-null mapped observable with `<exp>: column '<col>' has no values`.

- [ ] **Step 1: Write the failing tests**
  - `cell_parses_error_and_missing` asserts the five cases above, plus `" 1e-3 +/- 2e-4 "` → `Some((1e-3, Some(2e-4)))`.
  - `parse_data_reports_bad_cells`: CSV `t,S1\n0,1\n1,abc\n2,1.2 +/-` gives two `errors` entries, with row 1 for `abc` and row 2 for `1.2 +/-`.
  - `empty_column_is_validation_error`: S1 entirely blank → validate errors contain `column 'S1' has no values`.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test -p hwacha-calibration --test fit cell_ parse_data_reports empty_column`.
  - Expected: FAIL.
- [ ] **Step 3: Implement** `cell`, use it in `parse_data`'s numeric path, and add the validation check. Document `cells` and `errors` in CONTRACTS.md.
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test -p hwacha-calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: value +/- error cells, missing values, bad-cell reports"`

### Task 3: Weighting, noise rescale, objective mapping

**Files:**
- Modify: `engine/features/calibration/src/lib.rs` (`Problem::new`, residual scaling), `src/nitro.rs` (`map`), `src/lib.rs` (`python_script`)
- Test: `engine/features/calibration/tests/fit.rs`

**Interfaces:**
- Produces: experiment fields `"weighting": "uniform"|"mean"|"meansq"|"sd"|"estimate"` (default `"mean"`) and `"multiplier": f64` (default 1).
- Per observable, sigma comes from the first rule that applies:
  - an imported sd, if present;
  - `mean`: mean |y|;
  - `meansq`: sqrt(mean y²);
  - `sd`: the SD of y;
  - `uniform`: 1;
  - `estimate`: the existing `gauss_nll` per-observable fitted sigma.
- The sigma is then divided by sqrt(multiplier). A zero mean or SD falls back to 1.
- Old top-level `objective`, when `weighting` is absent: `sse` → `uniform`, `wlsq` → imported sd (error if absent, as today), `gauss_nll` → `estimate`.
- Produces: `pub fn noise_scale(prob: &Mapped, theta: &[f64]) -> f64` = sqrt(weighted SSR / (N − k)), or 1 when every observable has imported sd. It is applied to the sigmas before `fisher`, `profile` and `bootstrap`.
- Result gains `share: {expId: percent}`, each experiment's weighted SSR / total × 100.
- `calib.script` refuses with `the Python script cannot express relative weighting` when any experiment's weighting is not `uniform`, or `estimate` with no imported sd.

- [ ] **Step 1: Write the failing tests**
  - `relative_mean_weights`: an observable with values [2, 4, 6] gets sigma 4. Check through a new `pub fn sigmas(problem: &Value) -> Result<Vec<Vec<f64>>, String>`.
  - `multiplier_scales_sigma`: multiplier 4 halves the sigma.
  - `old_objective_maps`: `objective:"sse"` with no weighting gives the same cost as `weighting:"uniform"`.
  - `imported_sd_not_rescaled`: with imported sd, the `ci95` widths are identical with `noise_scale` on and off.
  - `share_sums_to_100`: two experiments, |Σ share − 100| < 1e-9.
  - `script_refuses_relative`: the error message matches.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test -p hwacha-calibration --test fit relative_ multiplier_ old_objective imported_sd share_ script_refuses_relative`.
  - Expected: FAIL.
- [ ] **Step 3: Implement** as specified, and document the fields in CONTRACTS.md.
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test -p hwacha-calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: FMX weighting, noise rescale, per-dataset error share"`

### Task 4: Dose-response datasets

**Files:**
- Modify: `engine/features/calibration/src/lib.rs` (problem compile), `src/nitro.rs` (`map`)
- Test: `engine/features/calibration/tests/fit.rs`

**Interfaces:**
- Produces: experiment `"kind": "time"|"dose"` (default `"time"`). For `dose`, the `"dose": "<boundary species or parameter id>"` key says what is swept, and `time` holds the dose values.
- Each row becomes one nitro condition, `{dose: value}` plus the experiment's own conditions, with one measurement at time `inf`.
- A steady-state failure reports `<exp>: no steady state at <dose> = <value>`.
- `trajectories[exp]` gets `{dose: [...200 points over the dose range...], obs: [...]}` for the plot.
- `calib.script` refuses with `the Python script cannot express dose-response data`.

- [ ] **Step 1: Write the failing tests**
  - `dose_response_recovers_vmax`: the model `$X -> S; Vm*X/(Km+X); S -> ; kd*S; Vm=2; Km=1; kd=1`. Data is the steady-state S at X ∈ {0.1, 0.5, 1, 2, 5, 10}, computed with Vm=3. Fitting Vm from 1 converges to 3 ± 1e-4.
  - `dose_no_steady_state_names_dose`: a model with no steady state at one dose gives an error containing `no steady state at X =`.
  - `script_refuses_dose`.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test -p hwacha-calibration --test fit dose_ script_refuses_dose`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**, and document the fields in CONTRACTS.md.
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test -p hwacha-calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: dose-response datasets as steady-state conditions"`

### Task 5: FMX result statistics

**Files:**
- Modify: `engine/features/calibration/src/nitro.rs` (result assembly), `src/lib.rs`
- Test: `engine/features/calibration/tests/fit.rs`

**Interfaces:**
- Produces new result fields:
  - `ssr` (weighted) and `chi2` (= ssr with the rescaled sigmas)
  - `r2` and `rmse` overall, plus `byObservable: {exp: {obs: {r2, rmse}}}`
  - `ssr_aic` and `ssr_aicc` (Global Constraints formulas, N = number of measurements)
  - `iterations` and `converged: bool`
  - `cov` and `corr` as row-major arrays over the fitted ids, from `fisher` on the rescaled problem, or null when `fisher` fails
  - per parameter: `se` in model units (delta method for log10) and `initial`
- The existing `aic`, `aicc` and `bic` are unchanged.

- [ ] **Step 1: Write the failing tests**
  - `fmx_stats_match_formulas`: recompute `ssr_aic`, `ssr_aicc` and `r2` from the returned residuals and N, and assert they are equal to 1e-12 relative.
  - `log10_se_delta_method`: for a log10 parameter, `se == value*ln(10)*sd_log10`, where sd_log10 = sqrt(cov diagonal).
  - `corr_diag_is_one`.
  - `aicc_null_small_n`: 3 points and 2 parameters (K = 3) gives `ssr_aicc` null.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test -p hwacha-calibration --test fit fmx_stats log10_se corr_diag aicc_null`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**, and document the fields in CONTRACTS.md.
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test -p hwacha-calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: SSR, chi2, R2, FMX AIC/AICc, covariance and correlation"`

### Task 6: `calib.profile` and `calib.bootstrap`

**Files:**
- Modify: `engine/features/calibration/src/lib.rs` (`handlers`, two new handlers), `src/nitro.rs`
- Test: `engine/features/calibration/tests/fit.rs`

**Interfaces:**
- Consumes: `noise_scale` (Task 3) and a fitted `theta`.
- Produces:
  - `calib.profile {problem, estimate: {id: value}, params?: [id], level?: 0.95}`
    - Progress: `{done, total, param}`.
    - Result: `{threshold, fOpt, params: [{id, points: [[value, objective]], lower, upper, endLower, endUpper, identifiable}], better?: {objective, estimate}}`.
    - Values are in model units. It calls nitro `profile` once per parameter, so each parameter's result streams as progress `partial`.
  - `calib.bootstrap {problem, estimate, n?: 200, kind?: "nonparametric", seed?: 0, level?: 0.95}`
    - Progress: `{done, total}`.
    - Result: `{params: [{id, lower, upper, median, values: [..]}], nFailed}`.
  - Both honour `ctx` cancel. A cancelled run returns the finished part with `status: "cancelled"`.

- [ ] **Step 1: Write the failing tests**
  - `profile_closed_for_identifiable`: the fixture's well-determined parameter gives `identifiable == true` and `lower < estimate < upper`.
  - `profile_open_for_unidentifiable`: a parameter with no effect on the observables gives `endLower` or `endUpper` of `"bound"`.
  - `bootstrap_interval_contains_estimate`: n = 50, seed 1, and `lower ≤ estimate ≤ upper`.
  - `bootstrap_cancel_keeps_partial`: cancel after 5 replicates returns `status:"cancelled"` with 5 ≤ len(values) < 50.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test -p hwacha-calibration --test fit profile_ bootstrap_`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**, and document both handlers in CONTRACTS.md.
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test -p hwacha-calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: profile likelihood and bootstrap handlers"`

---

## App (`app/src/workspaces/calibration.rs`, split as below)

File split: `calibration.rs` (state, polling, problem JSON, `Workspace` impl), `calibration/data_tab.rs`, `calibration/params.rs`, `calibration/results.rs`, `calibration/plots.rs`. Make `calibration.rs` a module with `mod data_tab; mod params; mod results; mod plots;`.

### Task 7: FMX layout shell

**Files:**
- Modify: `app/src/workspaces/calibration.rs`
- Create: `app/src/workspaces/calibration/{data_tab,params,results,plots}.rs` (each starting with one `pub(super) fn show(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &mut AppCtx)`)
- Test: `app/tests/calibration.rs`

**Interfaces:**
- Produces:
  - `impl Workspace for Calibrate { fn wide(&self) -> bool { true } }`. `controls` only polls jobs and draws the one-line problem summary bar.
  - `output` lays out:
    - `egui::SidePanel::left("cal_left").resizable(true)`, holding `TopBottomPanel::bottom("cal_params").resizable(true)` (`params::show`) and a central area with a `[Data][Results]` `SegmentedControl` (`data_tab::show` or `results::show`).
    - A central area holding `TopBottomPanel::bottom("cal_lower").resizable(true)` (residuals, or the profile/bootstrap view) over the fit plot.
  - egui keeps panel sizes in its memory, which covers "splitter positions stored".
  - `Calibrate.tab: Tab` with `enum Tab { Data, Results }`.
  - Remove `STEPS`, `PRESETS` and `step`.
  - A model text change (compare the `AppCtx` source hash each frame) marks the last result stale, with the report header `Model changed since this fit`. Test: `model_change_marks_stale`.

- [ ] **Step 1: Write the failing test**
  - `calibrate_fmx_layout`: open Calibrate with the default model.
  - Assert the labels `Data`, `Results`, `Parameters` and `Run` are present, and `Step 1` / `Balanced` are absent.
  - Snapshot `calibrate_layout_dark` and `calibrate_layout_light`.
- [ ] **Step 2: Run it and check it fails**
  - Run `cd app && cargo test --test calibration calibrate_fmx_layout`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**, moving the existing data, parameter, run and results code into the new files unchanged wherever it still fits.
- [ ] **Step 4: Run the tests and check they pass**
  - Run `UPDATE_SNAPSHOTS=1 cargo test --test calibration`, then `cargo test --test calibration`, then look at both PNGs.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: FMX layout shell"`

### Task 8: Data tab, level 0 and dose response

**Files:**
- Modify: `app/src/workspaces/calibration/data_tab.rs`, `calibration.rs` (problem JSON)
- Test: `app/tests/calibration.rs`

**Interfaces:**
- Consumes: `calib.parseData` `cells` and `errors` (Task 2), and experiment `kind`, `dose`, `weighting` and `multiplier` (Tasks 3 and 4).
- Produces:
  - `Experiment` gains `cells: Vec<Vec<String>>`, `kind`, `dose: String`, `weighting: String` and `multiplier: String`.
  - The grid is a `egui_extras`-free table of `TextEdit::singleline` cells. Use `egui::Grid` inside a `ScrollArea::both`. A cell that fails `cell()` gets a red stroke and a hover reason.
  - The top line reads `Model: <name> · Edit model` (the link sets the app view to the editor).
  - Controls: [Import CSV] [Paste] [Clear] [Import PEtab…] (existing `calib.importPetab`); `Kind` (Time course / Dose response, plus a swept-quantity `Select` when dose); `Weighting` (Relative (mean) / Relative (mean square) / Relative (SD) / Uniform); a mapping `Select` row over the columns; and the summary line `N rows, M mapped`.
  - Run is disabled while any cell error exists, with the hover reason `<dataset> row R column C: <message>`.

- [ ] **Step 1: Write the failing tests**
  - `grid_cell_with_error_sets_sd`: type `1.2 +/- 0.1` in S1 row 0. The problem JSON has `values[0] == 1.2` and `sd[0] == 0.1`.
  - `blank_cell_is_missing`: the problem has `null` at that index.
  - `bad_cell_blocks_run`: type `abc`. The Run button is disabled, and its hover text contains `row 0 column S1`.
  - `dose_kind_shows_quantity`: choosing Dose response shows the swept-quantity select.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test --test calibration grid_cell blank_cell bad_cell dose_kind`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test --test calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: editable data grid, dose response, weighting"`

### Task 9: Data tab, levels 1 to 3 and error share

**Files:**
- Modify: `app/src/workspaces/calibration/data_tab.rs`, `params.rs`
- Test: `app/tests/calibration.rs`

**Interfaces:**
- Consumes: result `share` (Task 3) and `Experiment.cond`.
- Produces:
  - With 2 or more experiments, a dataset list column appears: tick, id, short summary or `glucose 10.0`, the `share%` after a fit, and [+] [-].
  - Under the grid: `Conditions: same as the model  [Change...]`. Change opens the quantity/value rows. Each row has an `unknown, estimate it` tick that adds `Param{id: "<exp>_<quantity>", fit: true, source: "condition"}` and sets the condition value to that id.
  - Nothing new shows for a single experiment.

- [ ] **Step 1: Write the failing tests**
  - `one_dataset_no_list`: the label `Conditions:` is absent.
  - `two_datasets_show_list_and_conditions`.
  - `unknown_condition_adds_param`: tick it, and the parameter grid contains `exp2_X`, ticked.
  - `share_shown_after_fit`: run a fit on 2 datasets, and both rows show text ending in `%`.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test --test calibration one_dataset two_datasets unknown_condition share_shown`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test --test calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: dataset list, conditions, unknown conditions, error share"`

### Task 10: Parameter panel and run controls

**Files:**
- Modify: `app/src/workspaces/calibration/params.rs`, `calibration.rs`
- Test: `app/tests/calibration.rs`

**Interfaces:**
- Consumes: result `se`, `initial` and `converged` (Task 5), and methods `lm` / `nelder` (Task 1).
- Produces:
  - Grid columns: fit, id, initial, lower, upper, scale (`linear` / `log10` select), fitted, ±.
  - `fn auto_scale(lower: f64, upper: f64) -> bool` (true when `lower > 0 && upper / lower >= 100`) applies when a parameter is suggested or its bounds are edited, unless the user set the scale by hand.
  - Choosing log10 with lower ≤ 0 reverts with the exact message from Global Constraints.
  - An initial value outside its bounds is clamped with `initial value of <id> moved into its bounds`.
  - Optimizer `Select`: `Levenberg-Marquardt` (lm), `Nelder-Mead` (nelder), `Differential Evolution` (hybrid with local lm when Polish is ticked, else de), `Particle Swarm` (pso, then lm when polished). Global methods get a `Polish with Levenberg-Marquardt` tick box, on by default.
  - `More methods` holds trf, lbfgsb, shade, multistart and `Estimate noise per observable` (weighting `estimate`).
  - Fields: max iterations, tolerance (→ `options.tol`, passed to the nitro `TrfOptions` ftol/xtol), population size and seed (global methods only).
  - [Run] [Cancel] and the progress line `iter <n>  chi2 <best>`.
  - [Reset parameters] and [Apply to model] sit here.

- [ ] **Step 1: Write the failing tests**
  - `auto_log10_when_span_100`: suggested bounds 0.01..10 give scale `log10`, and 1..10 gives `linear`.
  - `log10_reverts_with_message`: setting lower to 0 on a log10 parameter gives scale `linear`, and the status shows the exact message.
  - `initial_clamped_into_bounds`.
  - `pso_polish_sends_lm`: Particle Swarm with Polish gives the problem `method:"hybrid"`, `options.global:"pso"`, `options.local:"lm"`.
  - `reset_restores_prefit`: after a fit, Reset makes the initial values equal the pre-fit ones.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test --test calibration auto_log10 log10_reverts initial_clamped pso_polish reset_restores`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**. If `hybrid` does not yet take `options.global`, add it in `nitro::run` (`Global::parse(options.global or "de")`), with an engine test `hybrid_pso_then_lm`.
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test --test calibration && cd ../engine && cargo test -p hwacha-calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: FMX parameter grid with log10 scale, optimizer and run controls"`

### Task 11: Results tab, profile and bootstrap

**Files:**
- Modify: `app/src/workspaces/calibration/results.rs`, `plots.rs` (lower view)
- Test: `app/tests/calibration.rs`

**Interfaces:**
- Consumes: Task 5 fields, and `calib.profile` / `calib.bootstrap` (Task 6).
- Produces:
  - A monospaced report (selectable, with a Copy button) with SSR, chi-square, RMSE, R², AIC, AICc, iterations, converged, the covariance and correlation blocks, and the line `log10 parameters: the interval is multiplicative; ± shown in model units`.
  - A fitted table: parameter, initial, fitted, ±.
  - The correlation grid, cells tinted by |r|, or `not available for this method; use bootstrap`.
  - [Profile likelihood...] and [Bootstrap...] start jobs. Their results go to the lower-right view: profile curves per parameter with an `HLine` at `fOpt + threshold`, or one histogram per parameter (`egui_plot::BarChart`) with the interval lines. Each gets a verdict line per parameter. Cancel works mid-run and keeps the finished part.

- [ ] **Step 1: Write the failing tests**
  - `report_has_fmx_stats`: after a fit, the report contains `SSR`, `AICc`, `R²` and `converged`.
  - `corr_not_available_message`: a fit whose `corr` is null shows the exact message.
  - `profile_view_shows_threshold`: run a profile, and the lower view has a series named `threshold`.
  - `bootstrap_cancel_returns_idle`: start, cancel, and Run is enabled again with the partial histogram shown.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test --test calibration report_has corr_not profile_view bootstrap_cancel`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test --test calibration`, then update and check the snapshots.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: FMX results report, correlation grid, profile and bootstrap views"`

### Task 12: Fit and residual plots

**Files:**
- Modify: `app/src/workspaces/calibration/plots.rs`
- Test: `app/tests/calibration.rs`

**Interfaces:**
- Consumes: `trajectories` (including dose curves) and `residuals`. Uses `workspaces::{plot_y, series_color, reset_view_button}`.
- Produces:
  - Fit plot: data `Points` with Y error-bar line segments from `sd`, included in the bounds. Model `Line` in the same `series_color`.
  - A legend click toggles `hidden: HashSet<String>`. A hidden series is drawn dimmed in the legend only and is excluded from the bounds.
  - Residual plot: one vertical segment per point from 0 to the residual, plus an `HLine` at 0. The `Residuals...` popup ticks which observables show, stored in `Calibrate.resid_show`.

- [ ] **Step 1: Write the failing tests**
  - `error_bars_in_bounds`: one point 1 ± 5 makes the y bounds include -4 and 6.
  - `hidden_series_out_of_autoscale`: hiding the large series shrinks the y max below its values.
  - `residual_stems_drawn`: the residual plot has one segment per measurement.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test --test calibration error_bars hidden_series residual_stems`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the tests and check they pass**
  - Run `cargo test --test calibration`.
  - Expected: PASS.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: error bars, legend toggles, residual stems"`

### Task 13: Save with the project, and AI/MCP tools

**Files:**
- Modify: `app/src/app.rs` (the `Project` struct and its autosave fingerprint near line 983), `calibration.rs` (`fn state(&self) -> Value`, `fn restore(&mut self, v: &Value)`), `app/src/mcp.rs`, `engine/features/ai/src/lib.rs` (`HWACHA_TOOLS`)
- Test: `app/tests/calibration.rs`, `app/tests/mcp.rs`

**Interfaces:**
- Produces:
  - `Project.calibration: Option<Value>`, holding datasets (cells as typed, kind, dose, weighting, multiplier, mapping, conditions), parameter rows with scale, optimizer settings and the last result.
  - MCP tools `calib_profile` and `calib_bootstrap` that call the handlers. Both are added to the safe list.

- [ ] **Step 1: Write the failing tests**
  - `calibration_survives_save_load`: type data, fit, save, and load into a fresh app. The cells, the scale column and the report are equal.
  - `mcp_lists_profile_and_bootstrap`.
- [ ] **Step 2: Run them and check they fail**
  - Run `cargo test --test calibration calibration_survives && cargo test --test mcp mcp_lists_profile`.
  - Expected: FAIL.
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the full suite**
  - Run `cd app && cargo test && cd ../engine && cargo test`, then `graphify update .`.
  - Expected: all pass.
- [ ] **Step 5: Commit**
  - `git commit -am "Calibrate: saved with the project; profile and bootstrap for the AI"`
