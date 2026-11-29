/**
 * Validate model: lists every val_* tool the engine has (val.tools), runs a selection through val.runAll,
 * and shows each Report as a verdict row that expands to its findings and evidence.
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import clsx from "clsx";
import * as monaco from "monaco-editor";
import IconButton from "@/components/IconButton";
import Checkbox from "@/components/input/Checkbox";
import buttonStyles from "@/components/Button.module.css";
import tabStyles from "@/components/TabbedPanel.module.css";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import ErrorIcon from "@/assets/icons/ErrorIcon.svg?react";
import WarningIcon from "@/assets/icons/WarningIcon.svg?react";
import InfoIcon from "@/assets/icons/InfoIcon.svg?react";
import SuccessIcon from "@/assets/icons/SuccessIcon.svg?react";
import ChevronDownIcon from "@/assets/icons/ChevronDownIcon.svg?react";
import { nitroCall } from "@/nitro/engine";
import { locate, parseData, type Finding, type Report, type ValData, type ValTool } from "./logic";
import { reportsAtom, runValidationAtom, untickedToolsAtom, validationCsvAtom, stopValidationAtom, validationErrorAtom, validationProgressAtom } from "./commands";
import { problemAtom } from "@/nitro/calibration/state";
import type { Experiment } from "@/nitro/calibration/types";
import styles from "./ValidationWorkspace.module.css";

/** A Calibrate experiment as the wide CSV the Data box takes (time, one column per observable, X_sd columns). */
export const experimentCsv = (e: Experiment) => {
  const obs = Object.values(e.observables);
  const head = ["time", ...obs.flatMap((o) => (o.sd ? [o.expr, `${o.expr}_sd`] : [o.expr]))];
  const rows = e.time.map((t, k) => [t, ...obs.flatMap((o) => (o.sd ? [o.values[k], o.sd[k]] : [o.values[k]]))].map((v) => v ?? "").join(","));
  return [head.join(","), ...rows].join("\n");
};

const cap = (s: string) => s[0].toUpperCase() + s.slice(1);
const SEVERITY_ICON = { error: ErrorIcon, warning: WarningIcon, info: InfoIcon };
const VERDICT_ICON = { pass: SuccessIcon, fail: ErrorIcon, inconclusive: WarningIcon, error: ErrorIcon };

/** Select the identifier in the editor; returns false when it cannot be found. */
const highlight = (where: string | null) => {
  const editor = monaco.editor.getEditors()[0];
  const loc = editor && locate(editor.getModel()?.getValue() ?? "", where);
  if (!loc) return false;
  editor.setSelection(new monaco.Range(loc.line, loc.startCol, loc.line, loc.endCol));
  editor.revealLineInCenter(loc.line);
  editor.focus();
  return true;
};

const FindingRow = ({ f }: { f: Finding }) => {
  const Icon = SEVERITY_ICON[f.severity] ?? InfoIcon;
  const [missing, setMissing] = useState(false);
  const hasEvidence = !!f.evidence && typeof f.evidence === "object" && Object.keys(f.evidence).length > 0;
  return (
    <li className={styles.finding}>
      <Icon className={styles[f.severity]} width="1em" height="1em" aria-label={f.severity} />
      <div className={styles.findingBody}>
        <span>{f.message}</span>
        {f.where && (
          <button
            className={styles.where}
            title={missing ? "Not found in the editor text" : `Select ${f.where} in the editor`}
            onClick={() => setMissing(!highlight(f.where))}
          >
            {f.where}
            {missing && " (not in editor)"}
          </button>
        )}
        {hasEvidence && (
          <details className={styles.evidence}>
            <summary>Evidence</summary>
            <pre>{JSON.stringify(f.evidence, null, 2)}</pre>
          </details>
        )}
      </div>
    </li>
  );
};

const ReportRow = ({ r, name }: { r: Report; name: string }) => {
  const [open, setOpen] = useState(r.verdict !== "pass");
  const Icon = VERDICT_ICON[r.verdict] ?? WarningIcon;
  const counts = (["error", "warning", "info"] as const)
    .map((s) => [s, r.findings.filter((f) => f.severity === s).length] as const)
    .filter(([, n]) => n);
  return (
    <div className={clsx(styles.report, styles[`verdict${cap(r.verdict)}`])}>
      <button className={styles.reportHead} onClick={() => setOpen(!open)} aria-expanded={open} title={open ? "Hide findings" : "Show findings"}>
        <ChevronDownIcon className={clsx(styles.chevron, !open && styles.closed)} width="1em" height="1em" />
        <Icon width="1em" height="1em" aria-hidden />
        <span className={styles.verdict}>{r.verdict}</span>
        <span className={styles.reportName}>{name}</span>
        <span className={styles.summary}>{r.summary}</span>
        <span className={styles.meta}>
          {counts.map(([s, n]) => `${n} ${s}`).join(" · ")}
          {r.runtimeSec != null && ` · ${r.runtimeSec.toFixed(2)} s`}
        </span>
      </button>
      {open && r.findings.length > 0 && (
        <ul className={styles.findings}>
          {r.findings.map((f, i) => (
            <FindingRow key={i} f={f} />
          ))}
        </ul>
      )}
      {open && r.limitations.length > 0 && (
        <ul className={styles.limitations} aria-label="Limitations">
          {r.limitations.map((l, i) => (
            <li key={i}>{l}</li>
          ))}
        </ul>
      )}
    </div>
  );
};

// The state lives in ./commands (shared with the app bridge); re-exported for globals/saving.ts and tests.
export { reportsAtom, untickedToolsAtom, validationCsvAtom } from "./commands";

/** "Run all 7 tools" when everything is ticked, "Run 3 of 7 tools" otherwise, plain "Run" while nothing is. */
export const runLabel = (selected: number, total: number) =>
  selected === 0 ? "Run" : selected === total ? `Run all ${total} tool${total === 1 ? "" : "s"}` : `Run ${selected} of ${total} tools`;

const ValidationWorkspace = ({ onClose }: { onClose: () => void }) => {
  const [tools, setTools] = useState<ValTool[] | null>(null);
  const [unticked, setUnticked] = useAtom(untickedToolsAtom);
  const selected = { has: (id: string) => !unticked.includes(id) };
  const [csv, setCsv] = useAtom(validationCsvAtom);
  const reports = useAtomValue(reportsAtom);
  const [error, setError] = useAtom(validationErrorAtom);
  const progress = useAtomValue(validationProgressAtom);
  const runValidation = useSetAtom(runValidationAtom);
  const stopValidation = useSetAtom(stopValidationAtom);
  const calibExps = useAtomValue(problemAtom).experiments.filter((e) => Object.keys(e.observables).length > 0);
  const [calibIdx, setCalibIdx] = useState(0);
  const calibExp = calibExps[calibIdx] ?? calibExps[0];
  const [biobitTarget, setBiobitTarget] = useState("");

  const loadTools = useCallback(() => {
    setError(null);
    nitroCall<{ tools: ValTool[] }>("val.tools", {})
      .then((r) => {
        setTools(r.tools);
      })
      .catch((e: Error) => setError(e.message));
  }, [setError]);
  useEffect(loadTools, [loadTools]);

  const parsed = useMemo((): { data?: ValData; error?: string } => {
    if (!csv.trim()) return {};
    try {
      return { data: parseData(csv) };
    } catch (e) {
      return { error: (e as Error).message };
    }
  }, [csv]);
  const seriesNames = Object.keys(parsed.data?.series ?? {});
  const target = seriesNames.includes(biobitTarget) ? biobitTarget : seriesNames[0]; // BioBit forecasts this series

  const run = async (ids: string[]) => {
    try {
      await runValidation({ tools: ids, data: parsed.data ?? null, options: target ? { biobit: { target } } : undefined });
    } catch {
      // the command already shows the error
    }
  };

  const toggle = (id: string, on: boolean) =>
    setUnticked((u) => (on ? u.filter((x) => x !== id) : u.includes(id) ? u : [...u, id]));

  const names = Object.fromEntries((tools ?? []).map((t) => [t.id, t.name]));
  const needData = (tools ?? []).filter((t) => t.inputs.includes("data")).map((t) => t.name);
  const running = progress !== null;
  const sel = (tools ?? []).filter((t) => selected.has(t.id)).map((t) => t.id);

  return (
    <div className={styles.workspace}>
      <div className={clsx(tabStyles.topList, styles.header)}>
        <span className={styles.title}>Validate model</span>
        {/* actionList is row-reverse: markup order is right-to-left on screen */}
        <div className={tabStyles.actionList}>
          <IconButton label="Close validation" onClick={onClose}>
            <CrossIcon width="1em" height="1em" />
          </IconButton>
          {/* one primary action: its label says what runs (all tools are ticked by default) */}
          <button
            className={buttonStyles.primary}
            disabled={running || !sel.length}
            onClick={() => run(sel)}
            title={sel.length ? undefined : "Tick at least one tool"}
          >
            {runLabel(sel.length, tools?.length ?? 0)}
          </button>
          {running && (
            <button className={buttonStyles.default} onClick={() => stopValidation()} title="Stop after the current tool">
              Cancel
            </button>
          )}
          {progress && <span className={styles.progress}>{progress}</span>}
        </div>
      </div>

      <div className={styles.body}>
        <aside className={styles.side}>
          <h3 className={styles.section}>Tools</h3>
          {!tools && !error && <p className={styles.dim}>Loading tools…</p>}
          {!tools && error && (
            <button className={buttonStyles.default} onClick={loadTools}>
              Retry
            </button>
          )}
          <ul className={styles.tools}>
            {tools?.map((t) => (
              <li key={t.id} className={styles.tool}>
                <Checkbox name={`val-${t.id}`} value={selected.has(t.id)} onChange={(v) => toggle(t.id, v)} />
                <label htmlFor={`val-${t.id}`} className={styles.toolText}>
                  <span className={styles.toolName}>
                    {t.name}
                    <span className={clsx(styles.badge, styles[`status${cap(t.status)}`])} title={`Status: ${t.status}`}>
                      {t.status}
                    </span>
                  </span>
                  <span className={styles.dim}>{t.question}</span>
                  <span className={styles.inputs}>needs: {t.inputs.join(", ")}</span>
                </label>
              </li>
            ))}
          </ul>

          <h3 className={styles.section}>Data</h3>
          {!csv.trim() && calibExp && (
            <div className={styles.dataRow}>
              <button className={buttonStyles.default} onClick={() => setCsv(experimentCsv(calibExp))} title="Fill the Data box with this Calibrate experiment">
                Use Calibrate data{calibExps.length > 1 ? "" : ` (${calibExp.id})`}
              </button>
              {calibExps.length > 1 && (
                <select aria-label="Calibrate experiment" value={calibIdx} onChange={(e) => setCalibIdx(Number(e.target.value))}>
                  {calibExps.map((e, i) => (
                    <option key={e.id} value={i}>
                      {e.id}
                    </option>
                  ))}
                </select>
              )}
            </div>
          )}
          <p className={styles.dim}>
            {needData.length ? `Used by ${needData.join(", ")}. ` : ""}Wide CSV/TSV: a time column, one column per
            species, optional X_sd columns. Empty cells are missing.
          </p>
          <textarea
            className={styles.data}
            value={csv}
            onChange={(e) => setCsv(e.target.value)}
            placeholder={"time,S1,S1_sd\n0,10,0.5\n1,8.1,0.5"}
            spellCheck={false}
            aria-label="Experimental data"
          />
          {parsed.error && <p className={styles.error}>{parsed.error}</p>}
          {parsed.data && (
            <p className={styles.dim}>
              {Object.keys(parsed.data.series).length} series × {parsed.data.time.length} times
              {parsed.data.sd ? `, sd for ${Object.keys(parsed.data.sd).join(", ")}` : ""}
            </p>
          )}
          {selected.has("biobit") && seriesNames.length > 0 && (
            <label className={styles.dataRow}>
              BioBit target
              <select value={target} onChange={(e) => setBiobitTarget(e.target.value)}>
                {seriesNames.map((n) => (
                  <option key={n}>{n}</option>
                ))}
              </select>
            </label>
          )}
        </aside>

        <main className={styles.results}>
          {error && <p className={styles.error}>{error}</p>}
          {!reports.length && !error && (
            <p className={styles.dim}>Tick the tools to run and press Run. Results appear here, one row per tool.</p>
          )}
          {reports.length > 0 && (
            <p className={styles.dim} role="status">
              {(["fail", "error", "inconclusive", "pass"] as const)
                .map((v) => [v, reports.filter((r) => r.verdict === v).length] as const)
                .filter(([, n]) => n)
                .map(([v, n]) => `${n} ${v}`)
                .join(" · ")}
              {reports.some((r) => r.verdict === "inconclusive") && " — open an inconclusive row to see what it needs"}
            </p>
          )}
          {reports.map((r, i) => (
            <ReportRow key={`${r.tool}-${i}`} r={r} name={names[r.tool] ?? r.tool} />
          ))}
        </main>
      </div>
    </div>
  );
};

export default ValidationWorkspace;
