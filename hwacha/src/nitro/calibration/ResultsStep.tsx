/**
 * Calibration Results step: status, metrics, parameter table, fitted trajectories vs data, residuals,
 * multistart waterfall, run history and comparison, and explicit (never automatic) apply-to-model plus exports.
 */
import { useMemo, useState } from "react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import clsx from "clsx";

import buttonStyles from "@/components/Button.module.css";
import Dialog from "@/components/Dialog";
import { useToast } from "@/components/Toast";
import { editorContentAtom, updateEditorContentAtom } from "@/globals/model";
import { promptDownloadString } from "@/features/download";
import { nitroCall, NITRO_URL } from "@/nitro/engine";

import { datasetsAtom, runsAtom, selectedRunAtom } from "./state";
import type { CalibrationRun, FitResult } from "./types";
import Chart from "./results/Chart";
import { useThemeColors } from "./results/theme";
import { fitOption, residualOption, waterfallOption } from "./results/plots";
import { assignmentDiff, fmt, trajectoriesCsv, waterfall } from "./results/logic";
import styles from "./ResultsStep.module.css";

const STATUS_TEXT: Record<FitResult["status"], string> = {
  converged: "Converged (local optimizer criteria met; not a proof of global optimum)",
  maxiter: "Stopped: iteration/evaluation limit reached",
  failed: "Failed",
  cancelled: "Cancelled: partial result",
};

// ponytail: fixed threshold; the engine does not say why ci95 is null, so we only blame conditioning when it is clearly bad.
const ILL_CONDITIONED = 1e8;

const sameData = (a: CalibrationRun, b: CalibrationRun) =>
  a.problem.objective === b.problem.objective && JSON.stringify(a.problem.experiments) === JSON.stringify(b.problem.experiments);

const ResultsStep = () => {
  const runs = useAtomValue(runsAtom);
  const [selectedId, setSelectedId] = useAtom(selectedRunAtom);
  const datasets = useAtomValue(datasetsAtom);
  const editorContent = useAtomValue(editorContentAtom);
  const updateEditorContent = useSetAtom(updateEditorContentAtom);
  const { toast } = useToast();
  const colors = useThemeColors();
  const [applyOpen, setApplyOpen] = useState(false);
  const [scriptBusy, setScriptBusy] = useState(false);

  const run = runs.find((r) => r.id === selectedId) ?? runs[runs.length - 1];
  const residualOpt = useMemo(() => run && residualOption(colors, run), [colors, run]);
  const wf = useMemo(() => (run ? waterfall(run.result.starts) : { costs: [], failed: 0 }), [run]);
  const wfOpt = useMemo(() => waterfallOption(colors, wf.costs), [colors, wf]);
  const fitOpts = useMemo(() => (run ? run.problem.experiments.map((e) => fitOption(colors, run, e)) : []), [colors, run]);
  const diff = useMemo(() => (run && applyOpen ? assignmentDiff(editorContent, run.result.antimony) : null), [run, applyOpen, editorContent]);

  if (!run) return <div className={styles.empty}>No calibration runs yet. Start a fit in the Run step.</div>;
  const r = run.result;
  const initial = new Map(run.problem.parameters.map((p) => [p.id, p]));
  const illConditioned = r.conditionNumber === null || !Number.isFinite(r.conditionNumber) || r.conditionNumber > ILL_CONDITIONED;
  const nFit = run.problem.parameters.filter((p) => p.fit).length;
  const fileFor = (expId: string) => datasets.find((d) => d.id === expId)?.filename;
  const stamp = `calibration_run${run.id}`;

  const exportJson = () => {
    const bundle = {
      format: "hwacha-calibration/1",
      exportedAt: new Date().toISOString(),
      engine: { name: "tellurium_nitro (RoadRunner Nitro)", server: NITRO_URL },
      editorModelAtExport: editorContent,
      datasets: datasets.map((d) => ({ id: d.id, filename: d.filename, transforms: d.transforms, mapping: d.mapping, conditions: d.conditions })),
      problem: run.problem,
      result: r,
    };
    promptDownloadString(`${stamp}.json`, JSON.stringify(bundle, null, 2), "application/json");
  };

  const exportScript = async () => {
    setScriptBusy(true);
    try {
      const { python } = await nitroCall<{ python: string }>("calib.script", { problem: run.problem }, { model: editorContent });
      promptDownloadString(`${stamp}.py`, python, "text/x-python");
    } catch (e) {
      toast({ type: "error", title: "Python script export failed", description: e instanceof Error ? e.message : String(e) });
    } finally {
      setScriptBusy(false);
    }
  };

  const apply = async () => {
    setApplyOpen(false);
    const res = await updateEditorContent({ content: r.antimony });
    if (res.type === "failure") toast({ type: "error", title: "Fitted model did not load", description: res.message });
    else if (res.type === "success") toast({ type: "success", title: "Fitted values applied", description: `Run #${run.id} estimates are now in the editor. Use the editor history to undo.` });
  };

  const canApply = r.status !== "failed" && !!r.antimony;

  return (
    <div className={styles.root}>
      <aside className={styles.history}>
        <div className={styles.heading}>Runs</div>
        <ul className={styles.runList}>
          {[...runs].reverse().map((x) => (
            <li key={x.id}>
              <button
                className={clsx(styles.runItem, x.id === run.id && styles.runItemActive)}
                onClick={() => setSelectedId(x.id)}
                title={`Show run #${x.id}`}
              >
                <span>#{x.id} {x.problem.method}</span>
                <span className={clsx(styles.badge, styles[x.result.status])}>{x.result.status}</span>
                <span className={styles.dim}>cost {fmt(x.result.cost)}</span>
              </button>
            </li>
          ))}
        </ul>
      </aside>

      <div className={styles.main}>
        <div className={clsx(styles.banner, styles[r.status])} role="status">
          <strong>{STATUS_TEXT[r.status]}</strong>
          {r.message && <span> — {r.message}</span>}
        </div>

        <div className={styles.actions}>
          <button className={buttonStyles.primary} disabled={!canApply} onClick={() => setApplyOpen(true)}
            title={canApply ? "Review the changed assignments, then write the fitted model into the editor" : "Not available: this run failed or returned no fitted model"}>
            Apply to model…
          </button>
          <button className={buttonStyles.default} onClick={exportJson} title="Download problem, result and engine info as JSON">Export JSON</button>
          <button className={buttonStyles.default} onClick={() => promptDownloadString(`${stamp}_trajectories.csv`, trajectoriesCsv(run), "text/csv")}
            title="Download fitted trajectories and data as long-format CSV">Export CSV</button>
          <button className={buttonStyles.default} disabled={scriptBusy} onClick={() => void exportScript()}
            title="Download a standalone tellurium_nitro + scipy script that reproduces this fit">
            {scriptBusy ? "Generating…" : "Export Python script"}
          </button>
        </div>

        <dl className={styles.metrics}>
          {([
            ["Cost", fmt(r.cost), `Objective: ${run.problem.objective}`],
            ["RMSE", fmt(r.rmse), "Root mean squared residual over all data points"],
            ["AIC", fmt(r.aic), "Compare only between runs on the same data and objective"],
            ["BIC", fmt(r.bic), "Compare only between runs on the same data and objective"],
            ["Evaluations", String(r.nEvals), "Objective function evaluations"],
            ["Failures", String(r.nFailures), "Simulations that failed during the fit"],
            ["Runtime", `${fmt(r.runtimeSec, 3)} s`, "Wall-clock time"],
            ["Condition no.", fmt(r.conditionNumber, 3), "Of the approximate Hessian/Jacobian at the estimate; large means poorly identifiable"],
            ["Fitted params", String(nFit), "Parameters marked fit"],
            ["Method", run.problem.method, `${run.problem.method === "multistart" ? `Sampler ${run.problem.options.sampler}, ` : ""}seed ${run.problem.options.seed}`],
          ] as const).map(([k, v, t]) => (
            <div key={k} className={styles.metric} title={t}><dt>{k}</dt><dd>{v}</dd></div>
          ))}
        </dl>

        <section>
          <div className={styles.heading}>Parameters</div>
          <table className={styles.table}>
            <thead>
              <tr><th>Parameter</th><th>Initial</th><th>Estimate</th><th title="As reported by the engine">95% CI</th><th>Bounds</th><th>Scale</th><th>Notes</th></tr>
            </thead>
            <tbody>
              {r.parameters.map((p) => {
                const ip = initial.get(p.id);
                return (
                  <tr key={p.id}>
                    <td className={styles.mono}>{p.id}</td>
                    <td>{fmt(ip?.value)}</td>
                    <td><strong>{fmt(p.estimate)}</strong></td>
                    <td>{p.ci95 ? `[${fmt(p.ci95[0])}, ${fmt(p.ci95[1])}]` : <span className={styles.dim}>{illConditioned ? "not available: ill-conditioned" : "not available"}</span>}</td>
                    <td>{ip ? `[${fmt(ip.lower)}, ${fmt(ip.upper)}]` : "n/a"}{ip?.boundSource === "heuristic" && <span className={styles.dim} title="Bounds were suggested heuristically, not set by you"> (heuristic)</span>}</td>
                    <td>{ip?.scale ?? "n/a"}</td>
                    <td>{p.atBound && <span className={styles.warn} title="Estimate sits on a bound; the optimum may lie outside the search range">at bound</span>}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </section>

        <section>
          <div className={styles.heading}>Fitted trajectories vs data <span className={styles.dim}>(lines: fit, points: data, bars: ±1 sd)</span></div>
          <div className={styles.plots}>
            {run.problem.experiments.map((e, i) => (
              <figure key={e.id} className={styles.plot}>
                <figcaption>{e.id}{fileFor(e.id) && <span className={styles.dim}> · {fileFor(e.id)}</span>}
                  {!r.trajectories[e.id] && <span className={styles.warn}> · no fitted trajectory returned</span>}</figcaption>
                <Chart option={fitOpts[i]} />
              </figure>
            ))}
          </div>
        </section>

        <div className={styles.plots}>
          <figure className={styles.plot}>
            <figcaption>Residuals</figcaption>
            {Object.keys(r.residuals).length ? <Chart option={residualOpt} /> : <div className={styles.dim}>No residuals returned.</div>}
          </figure>
          <figure className={styles.plot}>
            <figcaption>Multistart waterfall{wf.failed > 0 && <span className={styles.warn}> · {wf.failed} of {r.starts.length} starts failed</span>}</figcaption>
            {wf.costs.length > 1 ? <Chart option={wfOpt} /> : <div className={styles.dim}>Single start: no waterfall.</div>}
          </figure>
        </div>

        {runs.length > 1 && (
          <section>
            <div className={styles.heading}>Compare runs <span className={styles.dim}>(AIC/BIC comparable only where marked same data)</span></div>
            <div className={styles.scroll}>
              <table className={styles.table}>
                <thead>
                  <tr><th>Parameter</th>{runs.map((x) => <th key={x.id} className={clsx(x.id === run.id && styles.selCol)}>#{x.id} {x.problem.method}</th>)}</tr>
                </thead>
                <tbody>
                  {[...new Set(runs.flatMap((x) => x.result.parameters.map((p) => p.id)))].map((id) => (
                    <tr key={id}>
                      <td className={styles.mono}>{id}</td>
                      {runs.map((x) => {
                        const p = x.result.parameters.find((q) => q.id === id);
                        return <td key={x.id} className={clsx(x.id === run.id && styles.selCol)}>{p ? fmt(p.estimate) : "n/a"}{p?.atBound && <span className={styles.warn} title="At bound"> *</span>}</td>;
                      })}
                    </tr>
                  ))}
                  {(["cost", "aic", "bic"] as const).map((k) => (
                    <tr key={k} className={styles.summaryRow}>
                      <td>{k.toUpperCase()}</td>
                      {runs.map((x) => <td key={x.id} className={clsx(x.id === run.id && styles.selCol)}>{fmt(x.result[k])}</td>)}
                    </tr>
                  ))}
                  <tr className={styles.summaryRow}>
                    <td>Same data as #{run.id}</td>
                    {runs.map((x) => <td key={x.id} className={clsx(x.id === run.id && styles.selCol)}>{sameData(x, run) ? "yes" : "no"}</td>)}
                  </tr>
                </tbody>
              </table>
            </div>
          </section>
        )}
      </div>

      {applyOpen && diff && (
        <Dialog title={`Apply run #${run.id} to model`} description="These assignments will change in the editor. Nothing is applied until you press Apply." onClose={() => setApplyOpen(false)}>
          {r.status !== "converged" && <div className={clsx(styles.banner, styles[r.status])}>This run did not converge ({r.status}). Its estimates may not be a minimum.</div>}
          {diff.changes.length === 0 ? <p className={styles.dim}>No assignment changes.</p> : (
            <table className={styles.table}>
              <thead><tr><th>Name</th><th>Current</th><th>Fitted</th></tr></thead>
              <tbody>
                {diff.changes.map((c) => (
                  <tr key={c.name}><td className={styles.mono}>{c.name}</td><td className={styles.mono}>{c.before ?? "(absent)"}</td><td className={styles.mono}>{c.after ?? "(removed)"}</td></tr>
                ))}
              </tbody>
            </table>
          )}
          {diff.otherLinesChanged > 0 && <p className={styles.warn}>{diff.otherLinesChanged} non-assignment line(s) also differ (the editor may have changed since the fit).</p>}
          <div className={styles.actions}>
            <button className={buttonStyles.default} onClick={() => setApplyOpen(false)}>Cancel</button>
            <button className={buttonStyles.primary} onClick={() => void apply()} title="Replace the editor text with the fitted model">Apply</button>
          </div>
        </Dialog>
      )}
    </div>
  );
};

export default ResultsStep;
