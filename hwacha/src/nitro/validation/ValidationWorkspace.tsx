/**
 * Validate model: lists every val_* tool the engine has (val.tools), runs a selection through val.runAll,
 * and shows each Report as a verdict row that expands to its findings and evidence.
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import { atom, useAtom, useAtomValue } from "jotai";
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
import { editorContentAtom } from "@/globals/model";
import { nitroCall } from "@/nitro/engine";
import { locate, parseData, type Finding, type Report, type ValData, type ValTool } from "./logic";
import styles from "./ValidationWorkspace.module.css";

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
      <button className={styles.reportHead} onClick={() => setOpen(!open)} title={open ? "Hide findings" : "Show findings"}>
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
      {r.limitations.length > 0 && (
        <ul className={styles.limitations} aria-label="Limitations">
          {r.limitations.map((l, i) => (
            <li key={i}>{l}</li>
          ))}
        </ul>
      )}
    </div>
  );
};

// Module-level so a run, its progress and its reports survive closing or switching the workspace.
export const reportsAtom = atom<Report[]>([]);
const errorAtom = atom<string | null>(null);
const progressAtom = atom<string | null>(null);
const abortAtom = atom<AbortController | null>(null);

const ValidationWorkspace = ({ onClose }: { onClose: () => void }) => {
  const model = useAtomValue(editorContentAtom);
  const [tools, setTools] = useState<ValTool[] | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [csv, setCsv] = useState("");
  const [reports, setReports] = useAtom(reportsAtom);
  const [error, setError] = useAtom(errorAtom);
  const [progress, setProgress] = useAtom(progressAtom);
  const [abort, setAbort] = useAtom(abortAtom);

  const loadTools = useCallback(() => {
    setError(null);
    nitroCall<{ tools: ValTool[] }>("val.tools", {})
      .then((r) => {
        setTools(r.tools);
        setSelected(new Set(r.tools.map((t) => t.id)));
      })
      .catch((e: Error) => setError(e.message));
  }, []);
  useEffect(loadTools, [loadTools]);

  const parsed = useMemo((): { data?: ValData; error?: string } => {
    if (!csv.trim()) return {};
    try {
      return { data: parseData(csv) };
    } catch (e) {
      return { error: (e as Error).message };
    }
  }, [csv]);

  const run = async (ids: string[]) => {
    const ctl = new AbortController();
    setAbort(ctl);
    setError(null);
    setProgress("Starting…");
    try {
      const r = await nitroCall<{ reports: Report[]; cancelled?: boolean }>(
        "val.runAll",
        { tools: ids, data: parsed.data ?? null },
        {
          model,
          signal: ctl.signal,
          onProgress: (p) => {
            const { tool, done, total } = p as { tool?: string; done: number; total: number };
            setProgress(tool ? `Running ${tool} (${done + 1}/${total})` : `${done}/${total} done`);
          },
        },
      );
      setReports(r.reports);
      if (r.cancelled) setError("Cancelled: showing the tools that finished.");
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setProgress(null);
      setAbort(null);
    }
  };

  const toggle = (id: string, on: boolean) =>
    setSelected((s) => {
      const n = new Set(s);
      if (on) n.add(id);
      else n.delete(id);
      return n;
    });

  const names = Object.fromEntries((tools ?? []).map((t) => [t.id, t.name]));
  const needData = (tools ?? []).filter((t) => t.inputs.includes("data")).map((t) => t.name);
  const running = progress !== null;
  const sel = (tools ?? []).filter((t) => selected.has(t.id)).map((t) => t.id);

  return (
    <div className={styles.workspace}>
      <div className={clsx(tabStyles.topList, styles.header)}>
        <span className={styles.title}>Validate model</span>
        <div className={tabStyles.actionList}>
          <IconButton label="Close validation" onClick={onClose}>
            <CrossIcon width="1em" height="1em" />
          </IconButton>
          {running && (
            <button className={buttonStyles.default} onClick={() => abort?.abort()} title="Stop after the current tool">
              Cancel
            </button>
          )}
          <button
            className={buttonStyles.default}
            disabled={running || !tools?.length}
            onClick={() => run(tools!.map((t) => t.id))}
            title="Run every installed tool"
          >
            Run all
          </button>
          <button
            className={buttonStyles.primary}
            disabled={running || !sel.length}
            onClick={() => run(sel)}
            title={sel.length ? `Run ${sel.length} selected tool(s)` : "Select at least one tool"}
          >
            Run selected
          </button>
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
        </aside>

        <main className={styles.results}>
          {error && <p className={styles.error}>{error}</p>}
          {!reports.length && !error && (
            <p className={styles.dim}>Select tools and press Run selected. Results appear here, one row per tool.</p>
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
