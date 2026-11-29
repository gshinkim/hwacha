# Calibration engine (`server/features/calibration.py`)

Handlers: `calib.validate`, `calib.suggestParameters`, `calib.fit`, `calib.script`. Problem and result shapes are in
`docs/CONTRACTS.md`. `calib.parseData` and `calib.suggestMapping` live in `calibration_data.py` (another task).
Check: `python3 tests/test_calibration.py`.

## Simulation
- Each fit uses `ctx.fresh_model()`, so the editor's model stays responsive.
- For each experiment and each evaluation, the engine runs `resetAll()`, then applies the conditions
  (`setValue`, e.g. `init([S1])` or a parameter id), then the fixed parameters, then the fitted parameters.
  It then calls `simulate(times=...)` at the experiment's exact data times. No interpolation is used.
  If the first time point is after 0, the engine prepends t = 0 and drops it from the output.
- Observables are arithmetic expressions over model ids. They are parsed with `ast` against a whitelist:
  numbers, `+ - * / **`, unary minus, and `exp log ln log10 sqrt abs sin cos tanh min max pow`.
  A species name means its concentration (`S1` and `[S1]` are the same). Any other syntax is rejected.
- Missing data values (`null`) are masked out.
- If a simulation raises an error or returns a non-finite observable, the failure is counted in `nFailures`.
  Every point of that experiment then gets residual `1e5`. The result message reports the failure count.

## Parameters
- `scale: "log10"` means the optimizer works in log10 space. Bounds must then be > 0.
- Parameters with `fit: false` are held at `value`.
- A start value outside the bounds is clipped to them, with a validation warning.
- `calib.suggestParameters` lists the global parameters that have no rule. A positive value v gets the box
  [v/100, v*100] on log10 scale. Zero or negative values are set to `fit: false` on a linear box.
  All suggested bounds are labeled `boundSource: "heuristic"`.

## Objectives
| objective | cost | assumption |
|---|---|---|
| `sse` | Σ r² | equal, unknown Gaussian noise on every point |
| `wlsq` | Σ (r/sd)² | independent Gaussian noise with the known per-point sd (sd required) |
| `gauss_nll` | −log L | Gaussian noise. With known sd the likelihood is exact. Without sd, a separate sigma is estimated at its MLE for each observable (profile likelihood). |

`gauss_nll` without sd is not a sum of squares, so it cannot be used with `trf` or `lm`. Validation rejects
that combination, and multistart/hybrid then use `lbfgsb` for their local step.

## Methods
- `trf`: `least_squares`, trust-region reflective, bounded.
- `lm`: Levenberg-Marquardt, unbounded (validation warns about this).
- `lbfgsb`: `minimize` L-BFGS-B.
- `nelder`: Nelder-Mead with bounds.
- `de`: `differential_evolution`, seeded, starting from the given values.
- `dual_annealing`: seeded, starting from the given values.
- `multistart`: start 0 is the user's values. The other `starts − 1` starts are seeded LHS, Sobol or random
  points in the scaled box. A local run (`options.local`, default `trf`) is done from each start.
  Every start's cost, status, start point and estimate are returned.
  The message also says how many starts reached the best cost.
- `hybrid`: differential evolution, then a local run from its best point.
- `options.maxiter` maps to `max_nfev` for least squares and `maxiter` for the other methods.

The engine never claims to have found the global optimum. Global methods and multistart say
"global optimality not guaranteed".

## Uncertainty and statistics
- **Jacobian.** A central finite-difference Jacobian J is computed at the estimate, in scaled (log10 or
  linear) space. It uses residuals divided by sigma: the given sd; for `sse`, the pooled SSE/(n−p); for
  `gauss_nll` without sd, the per-observable MLE.
- **Covariance.** Cov = (JᵀJ)⁻¹. `conditionNumber` = cond(JᵀJ).
- **When CIs are reported.** `ci95` is θ ± 1.96·se, transformed back to the original scale, so it is
  asymmetric on log10 scale. It is reported only when all of these hold:
  - cond < 1e8;
  - n > p;
  - no simulation failed during the differencing.
- **When CIs are null.** Otherwise `ci95` is `null` and the message says why. For example, two parameters
  that appear only as a product give cond ≈ 1e16 and null CIs.
- **Validity.** These are local, linearized (Wald) intervals. They do not replace profile likelihood.
- **atBound.** True when the estimate is within 0.1% of the box width from a bound.
- **rmse.** Computed on the raw, unweighted residuals.
- **AIC and BIC.** Computed from the Gaussian log-likelihood above: AIC = 2k + 2·nll, BIC = k·ln n + 2·nll.
  k counts the fitted parameters plus every sigma that was estimated.
- **Trajectories.** Each experiment is simulated on 201 points from 0 to its last time, merged with the data
  times. Residuals (sim − data) are reported at the data times, with `null` where a value is missing.
- **Fitted model.** `antimony` is the editor text with the top-level `id = value` statements of the fitted
  parameters replaced. Comments, `/* */` blocks and `:=` rules are left unchanged. Ids with no such statement
  are added before the final `end`, or at the end of a flat model.

## Progress and cancel
- Progress `{iter, best, evals, start?}` is sent at most every 0.2 s. `iter` is the count of objective
  evaluations.
- `ctx.cancelled` is checked on every evaluation. On cancel, the result has status `"cancelled"` and
  `cancelled: true`, with the best parameters evaluated so far and the starts completed so far.

## `calib.script`
Returns a standalone Python file. It contains this module's source verbatim, plus the model text and the
problem JSON, and a `__main__` block that validates, fits and prints the result. It needs only numpy, scipy
and tellurium_nitro.

## Not done
- **Parallel starts.** Starts are not evaluated in parallel. Python threads give no speedup: the engine holds
  the GIL (≈ 50 µs per small simulation). A process pool would help large models but needs
  cross-process cancel and progress.
- **Analytic sensitivities.** `roadrunner_nitro.time_sensitivities` is not yet used for J. Finite differences
  are used instead.
- **Not implemented.** Profile likelihood, PEtab import, and noise models other than Gaussian.
- **Old estimator not reused.** `tellurium_nitro/analysis/parameterestimation.py` has an inverted `func is not None`
  check, zero-order-hold data matching, and returns √SSE.
