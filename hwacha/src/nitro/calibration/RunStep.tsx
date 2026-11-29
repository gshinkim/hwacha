/** Run step: optimizer budget, live convergence of the best cost, cancel, then hand the run to Results. */
import { useEffect, useRef, useState } from "react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import * as echarts from "echarts/core";
import type { ECharts } from "echarts/core";
import "@/echartsSetup";
import NumberBox from "@/components/input/NumberBox";
import Select from "@/components/input/Select";
import buttonStyles from "@/components/Button.module.css";
import ChevronDownIcon from "@/assets/icons/ChevronDownIcon.svg?react";
import styles from "./RunStep.module.css";
import { useThemeColors } from "./results/theme";
import { problemAtom, progressAtom, runLogAtom, runningAtom } from "./state";
import { cancelFitAtom, runFitAtom, suggestParametersAtom } from "./commands";
import type { CalibrationProblem, FitOptions, FitProgress, Method, Objective } from "./types";

/**
 * Presets are a fixed, documented mapping (no hidden auto-selection):
 * - Quick: one local trust-region (trf) run from the current start values, maxiter 200. Finds the nearest minimum only.
 * - Balanced: multistart, 20 Latin-hypercube starts inside the bounds, each refined by trf to convergence.
 * - Ultra: global search always. Differential evolution + dual annealing + 128 Sobol local starts, then local
 *   refinement of the 5 best distinct candidates. Slowest; for rugged problems where local fits disagree.
 * - Thorough: hybrid, differential evolution (its own Latin-hypercube population, from the seed and current start values),
 *   then trf refinement of its best point, maxiter 2000. starts/sampler are stored but unused by hybrid.
 */
export const PRESETS = {
  Quick: { method: "trf", options: { starts: 1, sampler: "lhs", maxiter: 200, local: "trf" } },
  Balanced: { method: "multistart", options: { starts: 20, sampler: "lhs", maxiter: null, local: "trf" } },
  Thorough: { method: "hybrid", options: { starts: 64, sampler: "sobol", maxiter: 2000, local: "trf" } },
  Ultra: { method: "ultra", options: { starts: 128, sampler: "sobol", maxiter: 2000, local: "trf" } },
} as const satisfies Record<string, { method: Method; options: Omit<FitOptions, "seed"> }>;
export type PresetName = keyof typeof PRESETS;

/** One line per preset, shown under the buttons so the choice does not need the tooltip (Hick). */
const PRESET_HINT: Record<PresetName, string> = {
  Quick: "One local fit from the start values. Seconds; finds the nearest minimum only.",
  Balanced: "Recommended. 20 local fits from spread-out starts; good for most models.",
  Thorough: "Global search (differential evolution), then local refinement. Slower.",
  Ultra: "Every global method plus 128 starts. Slowest; for rugged fits where runs disagree.",
};

/** When each fit started, keyed by its controller so the clock survives leaving and returning to this step. */
const startedAt = new WeakMap<AbortController, number>();

export const applyPreset = (p: CalibrationProblem, name: PresetName): CalibrationProblem => ({
  ...p,
  method: PRESETS[name].method,
  options: { ...p.options, ...PRESETS[name].options },
});

/** The preset whose method and options exactly match, or null when the user has customised them. */
export const matchPreset = (p: CalibrationProblem): PresetName | null =>
  (Object.keys(PRESETS) as PresetName[]).find((n) => {
    const s = PRESETS[n];
    const o = p.options;
    return p.method === s.method && o.starts === s.options.starts && o.sampler === s.options.sampler && o.maxiter === s.options.maxiter && o.local === s.options.local;
  }) ?? null;

const METHODS: Record<string, Method> = {
  "Trust-region reflective (local, least squares)": "trf",
  "Levenberg-Marquardt (local, unbounded)": "lm",
  "L-BFGS-B (local, gradient)": "lbfgsb",
  "Nelder-Mead (local, derivative-free)": "nelder",
  "Differential evolution (global)": "de",
  "Dual annealing (global)": "dual_annealing",
  "Multistart local": "multistart",
  "Hybrid global + local": "hybrid",
  "Ultra: always global (DE + annealing + Sobol multistart)": "ultra",
};
const MULTI = new Set<Method>(["multistart", "hybrid", "de", "dual_annealing", "ultra"]);

export const OBJECTIVES: Record<Objective, { label: string; assumption: string }> = {
  sse: { label: "Sum of squared errors", assumption: "Assumes independent noise with the same constant variance on every point; SDs in the data are ignored." },
  wlsq: { label: "Weighted least squares", assumption: "Assumes independent Gaussian noise with the per-point SD given in the data; residuals are divided by SD." },
  gauss_nll: { label: "Gaussian negative log-likelihood", assumption: "Assumes independent Gaussian noise; the cost is a true -log L, so AIC/BIC compare likelihoods." },
};

const ConvergenceChart = ({ progress }: { progress: FitProgress[] }) => {
  const ref = useRef<HTMLDivElement>(null);
  const chart = useRef<ECharts | null>(null);
  const c = useThemeColors();

  useEffect(() => {
    if (!ref.current) return;
    chart.current = echarts.init(ref.current);
    const ro = new ResizeObserver(() => chart.current?.resize());
    ro.observe(ref.current);
    return () => {
      ro.disconnect();
      chart.current?.dispose();
      chart.current = null;
    };
  }, []);

  useEffect(() => {
    if (!chart.current) return;
    const axis = { axisLine: { lineStyle: { color: c.dim } }, axisLabel: { color: c.dim }, splitLine: { lineStyle: { color: c.grid } }, nameTextStyle: { color: c.dim } };
    // log axis cannot show cost <= 0 (an exact fit); those points are dropped rather than faked.
    const data = progress.filter((p) => p.best > 0 && Number.isFinite(p.best)).map((p) => [p.evals, p.best]);
    chart.current.setOption(
      {
        animation: false,
        grid: { left: 60, right: 16, top: 12, bottom: 36 },
        tooltip: { trigger: "axis" },
        xAxis: { type: "value", name: "evaluations", nameLocation: "middle", nameGap: 22, ...axis },
        yAxis: { type: "log", name: "best cost", ...axis },
        series: [{ type: "line", showSymbol: false, step: "end", data, lineStyle: { color: c.accent }, itemStyle: { color: c.accent } }],
      },
      true,
    );
  }, [progress, c]);

  return <div ref={ref} className={styles.chart} />;
};

const RunStep = () => {
  const [problem, setProblem] = useAtom(problemAtom);
  const progress = useAtomValue(progressAtom);
  const running = useAtomValue(runningAtom);
  const runFit = useSetAtom(runFitAtom);
  const cancelFit = useSetAtom(cancelFitAtom);
  const [advanced, setAdvanced] = useState(false);
  const log = useAtomValue(runLogAtom);
  const suggestParameters = useSetAtom(suggestParametersAtom);
  // Skipped the Parameters step: fill in the suggested parameters (as that step would) so Run is not a dead end.
  useEffect(() => {
    if (problem.parameters.length === 0) suggestParameters().catch(() => {}); // on failure the blocker line still says what to do
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const preset = matchPreset(problem);
  const nFit = problem.parameters.filter((p) => p.fit).length;
  const blocker =
    problem.experiments.length === 0 ? "Import data on the Data step first" : nFit === 0 ? "Select at least one parameter to fit on the Parameters step" : null;
  const setOptions = (patch: Partial<FitOptions>) => setProblem((p) => ({ ...p, options: { ...p.options, ...patch } }));

  const run = async () => {
    try {
      await runFit();
    } catch {
      // the command already wrote why to the run log
    }
  };

  const last = progress.at(-1);
  const [clock, setClock] = useState<{ run: AbortController; sec: number } | null>(null);
  useEffect(() => {
    if (!running) return;
    if (!startedAt.has(running)) startedAt.set(running, Date.now());
    const h = setInterval(() => setClock({ run: running, sec: Math.round((Date.now() - startedAt.get(running)!) / 1000) }), 1000);
    return () => clearInterval(h);
  }, [running]);
  const elapsed = `${clock && clock.run === running ? clock.sec : 0} s`;

  return (
    <div className={styles.step}>
      <div className={styles.row}>
        <span className={styles.label}>Preset</span>
        {(Object.keys(PRESETS) as PresetName[]).map((n) => (
          <button
            key={n}
            className={buttonStyles.default}
            data-active={preset === n}
            disabled={!!running}
            onClick={() => setProblem((p) => applyPreset(p, n))}
            title={`${n}: ${PRESETS[n].method}${PRESETS[n].method === "multistart" ? `, ${PRESETS[n].options.starts} ${PRESETS[n].options.sampler} starts` : ""}, maxiter ${PRESETS[n].options.maxiter ?? "solver default"}`}
          >
            {n}
          </button>
        ))}
        {!preset && <span className={styles.dim}>custom settings</span>}
        <span className={styles.spacer} />
        <button className={buttonStyles.ghost} onClick={() => setAdvanced((a) => !a)} aria-expanded={advanced} title="Show or hide every optimizer setting">
          <ChevronDownIcon className={styles.chevron} width="1em" height="1em" aria-hidden />
          {advanced ? "Hide advanced" : "Advanced"}
        </button>
      </div>
      {preset && <div className={styles.dim}>{PRESET_HINT[preset]}</div>}

      {advanced && (
        <div className={styles.advanced}>
          <label>Method</label>
          <Select name="calib-method" aria-label="Optimization method" value={problem.method} options={METHODS} disabled={!!running} onChange={(m) => setProblem((p) => ({ ...p, method: m as Method }))} />
          <label>Objective</label>
          <div>
            <Select
              name="calib-objective"
              aria-label="Objective function"
              value={problem.objective}
              options={Object.fromEntries(Object.entries(OBJECTIVES).map(([k, o]) => [o.label, k]))}
              disabled={!!running}
              onChange={(o) => setProblem((p) => ({ ...p, objective: o as Objective }))}
            />
            <div className={styles.dim}>{OBJECTIVES[problem.objective].assumption}</div>
          </div>
          <label title={MULTI.has(problem.method) ? undefined : "Only multistart, hybrid and global methods use several starts"}>Starts</label>
          <NumberBox name="calib-starts" className={styles.num} value={problem.options.starts} disabled={!!running || !MULTI.has(problem.method)} validator={(n) => Number.isInteger(n) && n >= 1} onChange={(starts) => setOptions({ starts })} />
          <label>Sampler</label>
          <Select name="calib-sampler" aria-label="Start point sampler" value={problem.options.sampler} options={{ "Latin hypercube": "lhs", Sobol: "sobol", Random: "random" }} disabled={!!running || !MULTI.has(problem.method)} onChange={(s) => setOptions({ sampler: s as FitOptions["sampler"] })} />
          <label>Seed</label>
          <NumberBox name="calib-seed" className={styles.num} value={problem.options.seed} disabled={!!running} validator={(n) => Number.isInteger(n) && n >= 0} onChange={(seed) => setOptions({ seed })} />
          <label title="0 = solver default">Max iterations</label>
          <NumberBox name="calib-maxiter" className={styles.num} value={problem.options.maxiter ?? 0} disabled={!!running} validator={(n) => Number.isInteger(n) && n >= 0} onChange={(n) => setOptions({ maxiter: n === 0 ? null : n })} />
        </div>
      )}

      <div className={styles.row}>
        {running ? (
          <button className={buttonStyles.default} onClick={() => cancelFit()} title="Stop the fit; the best result so far is kept">
            Cancel
          </button>
        ) : (
          <button className={buttonStyles.primary} disabled={!!blocker} onClick={() => void run()} title={blocker ?? "Validate and start the fit"}>
            Run fit
          </button>
        )}
        <span className={styles.dim}>
          {blocker ?? (running ? (last ? `${elapsed} · iteration ${last.iter}${last.start !== undefined ? `, start ${last.start + 1}` : ""}, ${last.evals} evaluations, best cost ${last.best.toPrecision(4)}` : `${elapsed} · starting…`) : `${nFit} parameters, ${problem.experiments.length} experiment(s)`)}
        </span>
      </div>

      {progress.length || running ? (
        <ConvergenceChart progress={progress} />
      ) : (
        <p className={styles.dim}>The best cost is plotted here as the fit runs; when it finishes, Results opens.</p>
      )}

      {log.length > 0 && (
        <pre className={styles.log}>{log.join("\n")}</pre>
      )}
    </div>
  );
};

export default RunStep;
