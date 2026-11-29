/** Run step: optimizer budget, live convergence of the best cost, cancel, then hand the run to Results. */
import { useEffect, useRef, useState } from "react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import * as echarts from "echarts/core";
import type { ECharts } from "echarts/core";
import "@/echartsSetup";
import { nitroCall } from "@/nitro/engine";
import { editorContentAtom } from "@/globals/model";
import NumberBox from "@/components/input/NumberBox";
import Select from "@/components/input/Select";
import buttonStyles from "@/components/Button.module.css";
import styles from "./RunStep.module.css";
import { useThemeColors } from "./results/theme";
import { problemAtom, progressAtom, runLogAtom, runningAtom, runsAtom, selectedRunAtom, stepAtom } from "./state";
import type { CalibrationProblem, FitOptions, FitProgress, FitResult, Method, Objective } from "./types";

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
  const model = useAtomValue(editorContentAtom);
  const [progress, setProgress] = useAtom(progressAtom);
  const [running, setRunning] = useAtom(runningAtom);
  const setRuns = useSetAtom(runsAtom);
  const setSelected = useSetAtom(selectedRunAtom);
  const setStep = useSetAtom(stepAtom);
  const [advanced, setAdvanced] = useState(false);
  const [log, setLog] = useAtom(runLogAtom);
  const say = (line: string) => setLog((l) => [...l, `${new Date().toLocaleTimeString()}  ${line}`]);

  const preset = matchPreset(problem);
  const nFit = problem.parameters.filter((p) => p.fit).length;
  const blocker =
    problem.experiments.length === 0 ? "Import data on the Data step first" : nFit === 0 ? "Select at least one parameter to fit on the Parameters step" : null;
  const setOptions = (patch: Partial<FitOptions>) => setProblem((p) => ({ ...p, options: { ...p.options, ...patch } }));

  const run = async () => {
    const controller = new AbortController();
    setRunning(controller);
    setProgress([]);
    setLog([]);
    // Progress can arrive hundreds of times a second; buffer it and flush a few times a second so React keeps up.
    let buffer: FitProgress[] = [];
    const flush = () => {
      if (buffer.length) {
        const b = buffer;
        buffer = [];
        setProgress((p) => [...p, ...b]);
      }
    };
    const timer = setInterval(flush, 200);
    try {
      const v = await nitroCall<{ ok: boolean; errors: string[]; warnings: string[] }>("calib.validate", { problem }, { model });
      v.warnings.forEach((w) => say(`warning: ${w}`));
      if (!v.ok) {
        v.errors.forEach((e) => say(`error: ${e}`));
        say("Not started: fix the errors above.");
        return;
      }
      // Per-point standard deviations make weighted least squares the right objective (and the CIs honest);
      // plain SSE would weight a 0.01-sd point the same as a 0.5-sd one.
      const hasSd = problem.experiments.some((e) => Object.values(e.observables).some((o) => o.sd?.some((x) => x != null && x > 0)));
      const fitProblem = hasSd && problem.objective === "sse" ? { ...problem, objective: "wlsq" as const } : problem;
      if (fitProblem !== problem) {
        setProblem(fitProblem);
        say("Your data has standard deviations, so the fit uses weighted least squares (choose another objective under Advanced).");
      }
      say(`Started ${fitProblem.method}, ${nFit} parameters, objective ${fitProblem.objective}.`);
      const result = await nitroCall<FitResult>("calib.fit", { problem: fitProblem }, { model, signal: controller.signal, onProgress: (p) => buffer.push(p as FitProgress) });
      flush();
      // Fast fits finish before the first progress tick; always end the chart on the final cost.
      setProgress((p) => [...p, { iter: (p.at(-1)?.iter ?? 0) + 1, best: result.cost, evals: result.nEvals }]);
      say(`${result.status}: ${result.message} (cost ${result.cost}, ${result.nEvals} evaluations, ${result.nFailures} failed simulations, ${result.runtimeSec.toFixed(1)} s)`);
      let id = 0;
      setRuns((runs) => {
        id = runs.length; // id == index, so either reading of selectedRunAtom works
        return [...runs, { id, problem: fitProblem, result }];
      });
      setSelected(id);
      setStep("Results");
    } catch (e) {
      flush();
      say(`Failed: ${(e as Error).message}`);
    } finally {
      clearInterval(timer);
      setRunning(null);
    }
  };

  const last = progress.at(-1);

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
          {advanced ? "Hide advanced" : "Advanced"}
        </button>
      </div>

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
          <button className={buttonStyles.default} onClick={() => running.abort()} title="Stop the fit; the best result so far is kept">
            Cancel
          </button>
        ) : (
          <button className={buttonStyles.primary} disabled={!!blocker} onClick={() => void run()} title={blocker ?? "Validate and start the fit"}>
            Run fit
          </button>
        )}
        <span className={styles.dim}>
          {blocker ?? (running ? (last ? `iteration ${last.iter}${last.start !== undefined ? `, start ${last.start + 1}` : ""}, ${last.evals} evaluations, best cost ${last.best.toPrecision(4)}` : "running...") : `${nFit} parameters, ${problem.experiments.length} experiment(s)`)}
        </span>
      </div>

      <ConvergenceChart progress={progress} />

      {log.length > 0 && (
        <pre className={styles.log}>{log.join("\n")}</pre>
      )}
    </div>
  );
};

export default RunStep;
