/**
 * Calibration step 1: import measurement tables (one per experiment), map columns to the model,
 * set per-experiment initial-value overrides, and record every transform. Writes problemAtom.experiments.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { useAtomValue, useSetAtom } from "jotai";
import clsx from "clsx";
import { nitroCall } from "@/nitro/engine";
import { editorContentAtom } from "@/globals/model";
import { datasetsAtom, type DatasetEntry } from "./state";
import {
  excludeRowAtom, importDatasetAtom, removeDatasetAtom, renameDatasetAtom, setConditionAtom, setMappingAtom, setMissingPolicyAtom,
  undoTransformAtom, validExperimentId,
} from "./commands";
import type { MappingSuggestion } from "./types";
import {
  T,
  conditionKey,
  countMissing,
  formatOf,
  isRowExcluded,
  missingPolicy,
  sdColumns,
  timeColumnOf,
  usedRows,
} from "./data/dataset";
import styles from "./DataStep.module.css";

interface ModelInfo { floating: string[]; boundary: string[]; parameters: string[]; reactions: string[] }

const PAGE = 200;
const CUSTOM = "__custom__";
const NONE = "__none__";

const readFile = (file: File, asBase64: boolean) =>
  new Promise<string>((resolve, reject) => {
    const r = new FileReader();
    r.onerror = () => reject(r.error ?? new Error("Could not read file"));
    r.onload = () => {
      const text = r.result as string;
      resolve(asBase64 ? text.replace(/^data:[^,]*,/, "") : text);
    };
    if (asBase64) r.readAsDataURL(file);
    else r.readAsText(file);
  });

const fmt = (v: number | null) =>
  typeof v !== "number" || Number.isNaN(v) ? String(v ?? "") : Math.abs(v) >= 1e5 || (v !== 0 && Math.abs(v) < 1e-3) ? v.toExponential(3) : String(+v.toPrecision(6));

const DataStep = () => {
  const model = useAtomValue(editorContentAtom);
  const datasets = useAtomValue(datasetsAtom);
  const importDataset = useSetAtom(importDatasetAtom);
  const renameDataset = useSetAtom(renameDatasetAtom);
  const removeDataset = useSetAtom(removeDatasetAtom);
  const [selected, setSelected] = useState<string | null>(null);
  const [info, setInfo] = useState<ModelInfo | null>(null);
  const [infoError, setInfoError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pasteOpen, setPasteOpen] = useState(false);
  const [pasteText, setPasteText] = useState("");
  const fileRef = useRef<HTMLInputElement>(null);

  const loadInfo = () => {
    setInfoError(null);
    nitroCall<ModelInfo>("model.info", {}, { model })
      .then(setInfo)
      .catch((e: Error) => {
        setInfo(null);
        setInfoError(e.message);
      });
  };
  // Re-read model ids when the editor text changes (debounced: typing should not flood the engine).
  useEffect(() => {
    const h = setTimeout(loadInfo, 400);
    return () => clearTimeout(h);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [model]);

  const current = datasets.find((d) => d.id === selected) ?? datasets[0] ?? null;

  const importOne = async (filename: string, payload: Record<string, unknown>) => {
    const entry = await importDataset({ filename, payload });
    setSelected(entry.id);
  };

  const run = async (label: string, job: () => Promise<void>) => {
    setBusy(label);
    setError(null);
    try {
      await job();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(null);
    }
  };

  const onFiles = (files: FileList | null) => {
    if (!files?.length) return;
    const list = Array.from(files);
    void run(`Importing ${list.length} file${list.length > 1 ? "s" : ""}…`, async () => {
      for (const f of list) {
        const format = formatOf(f.name);
        const payload =
          format === "xlsx" ? { base64: await readFile(f, true), format } : { text: await readFile(f, false), format };
        await importOne(f.name, payload);
      }
    });
    if (fileRef.current) fileRef.current.value = "";
  };

  const onPaste = () =>
    void run("Parsing pasted data…", async () => {
      await importOne("pasted", { text: pasteText });
      setPasteText("");
      setPasteOpen(false);
    });

  return (
    <div className={styles.root}>
      <div className={styles.toolbar}>
        <button className={styles.btn} onClick={() => fileRef.current?.click()} disabled={!!busy} title="Import CSV, TSV, TXT, JSON or XLSX files; each file becomes one experiment">
          Import files…
        </button>
        <input
          ref={fileRef}
          type="file"
          multiple
          hidden
          accept=".csv,.tsv,.tab,.txt,.json,.xlsx"
          onChange={(e) => onFiles(e.target.files)}
        />
        <button className={clsx(styles.btn, pasteOpen && styles.active)} onClick={() => setPasteOpen((o) => !o)} disabled={!!busy} title="Paste a table copied from a spreadsheet or text">
          Paste…
        </button>
        <span className={styles.spacer} />
        {busy && <span className={styles.dim}>{busy}</span>}
        <span className={styles.dim} title={infoError ?? undefined}>
          {info
            ? `Model: ${info.floating.length} species, ${info.parameters.length} parameters`
            : infoError
              ? "Model ids unavailable (engine offline or model does not compile)"
              : "Reading model…"}
        </span>
        <button
          className={styles.btn}
          onClick={loadInfo}
          title="Reload the species and parameter names from the model in the editor, after you change it, so column mapping offers the current names"
        >
          Re-read model names
        </button>
      </div>

      {error && <div className={styles.error}>{error}</div>}

      {pasteOpen && (
        <div className={styles.paste}>
          <textarea
            className={styles.textarea}
            value={pasteText}
            onChange={(e) => setPasteText(e.target.value)}
            placeholder={"time\tS1\tS2\n0\t1.0\t0\n1\t0.8\t0.2"}
            spellCheck={false}
            aria-label="Pasted data"
          />
          <button className={styles.btn} onClick={onPaste} disabled={!pasteText.trim() || !!busy} title="Parse the pasted table as a new experiment">
            Add as experiment
          </button>
        </div>
      )}

      {datasets.length === 0 ? (
        <p className={styles.empty}>No data yet. Import a file or paste a table; each one becomes an experiment.</p>
      ) : (
        <div className={styles.body}>
          <ul className={styles.list} aria-label="Experiments">
            {datasets.map((d) => (
              <li key={d.id}>
                <button
                  className={clsx(styles.listItem, current?.id === d.id && styles.selected)}
                  onClick={() => setSelected(d.id)}
                  title={`${d.id} — ${d.filename}`}
                >
                  <span>{d.id}</span>
                  <span className={styles.dim}>{d.filename}</span>
                </button>
              </li>
            ))}
          </ul>
          {current && (
            <DatasetPanel
              key={current.id}
              entry={current}
              info={info}
              taken={datasets.filter((d) => d !== current).map((d) => d.id)}
              onRename={(id) => {
                renameDataset(current.id, id);
                setSelected(id);
              }}
              onRemove={() => {
                removeDataset(current.id);
                setSelected(null);
              }}
            />
          )}
        </div>
      )}
    </div>
  );
};

interface PanelProps {
  entry: DatasetEntry;
  info: ModelInfo | null;
  taken: string[];
  onRename: (id: string) => void;
  onRemove: () => void;
}

const DatasetPanel = ({ entry, info, taken, onRename, onRemove }: PanelProps) => {
  const setMappingCmd = useSetAtom(setMappingAtom);
  const setMissingPolicy = useSetAtom(setMissingPolicyAtom);
  const excludeRow = useSetAtom(excludeRowAtom);
  const undoTransform = useSetAtom(undoTransformAtom);
  const data = entry.original;
  const timeCol = timeColumnOf(data);
  const sds = useMemo(() => sdColumns(data.columns), [data.columns]);
  const sdOf = useMemo(() => Object.fromEntries(Object.entries(sds).map(([k, v]) => [v, k])), [sds]);
  const modelIds = useMemo(
    () => new Set(info ? [...info.floating, ...info.boundary, ...info.parameters, ...info.reactions] : []),
    [info],
  );
  const mappedIdx = entry.mapping
    .filter((m) => m.target && m.column !== timeCol && !sdOf[m.column])
    .map((m) => data.columns.indexOf(m.column));
  const { rows, noTime } = useMemo(
    () => usedRows(data, entry.transforms, mappedIdx.filter((i) => i >= 0)),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [data, entry.transforms, mappedIdx.join(",")],
  );
  const kept = useMemo(() => new Set(rows), [rows]);
  const policy = missingPolicy(entry.transforms);
  const [shown, setShown] = useState(PAGE);
  const [idDraft, setIdDraft] = useState(entry.id);
  const [confirmRemove, setConfirmRemove] = useState(false);

  const setMapping = (column: string, target: string | null) => setMappingCmd(entry.id, column, target);

  const totalMissing = mappedIdx.reduce((n, c) => n + countMissing(data, c, rows), 0);
  const unmapped = entry.mapping.filter((m) => !m.target && m.column !== timeCol && !sdOf[m.column]);
  const idValid = validExperimentId(idDraft, taken);

  return (
    <div className={styles.panel}>
      <div className={styles.row}>
        <label className={styles.label}>
          Experiment id
          <input
            className={clsx(styles.input, !idValid && styles.invalid)}
            value={idDraft}
            onChange={(e) => setIdDraft(e.target.value)}
            onBlur={() => (idValid ? idDraft !== entry.id && onRename(idDraft) : setIdDraft(entry.id))}
            aria-label="Experiment id"
            title={idValid ? "Identifier used in the calibration problem" : "Must be a unique identifier (letters, digits, _)"}
          />
        </label>
        <span className={styles.dim}>
          {entry.filename} · {data.layout} layout · time column: {timeCol ?? "none (row index used)"} · {rows.length} of{" "}
          {data.rows.length} rows used
        </span>
        <span className={styles.spacer} />
        {confirmRemove ? (
          <>
            <span>Remove {entry.id} and its imported data?</span>
            <button className={styles.btn} onClick={() => setConfirmRemove(false)} autoFocus>
              Keep
            </button>
            <button className={styles.btn} onClick={onRemove} title="Cannot be undone; import the file again to restore it">
              Remove
            </button>
          </>
        ) : (
          <button className={styles.btn} onClick={() => setConfirmRemove(true)} title="Remove this experiment from the problem (asks first)">
            Remove experiment
          </button>
        )}
      </div>
      {(data.notes.length > 0 || noTime.length > 0) && (
        <ul className={styles.notes}>
          {data.notes.map((n, i) => (
            <li key={i}>{n}</li>
          ))}
          {noTime.length > 0 && (
            <li>
              {noTime.length} row{noTime.length > 1 ? "s" : ""} not used: no time value (row {noTime.join(", ")})
            </li>
          )}
        </ul>
      )}

      <section>
        <h4 className={styles.h}>Mapping</h4>
        {unmapped.length > 0 && (
          <div className={styles.warn}>
            {unmapped.length} column{unmapped.length > 1 ? "s" : ""} unmapped and not fitted: {unmapped.map((m) => m.column).join(", ")}
          </div>
        )}
        <table className={styles.table}>
          <thead>
            <tr>
              <th>Column</th>
              <th>Model id</th>
              <th>Expression</th>
              <th>Confidence</th>
              <th>Missing</th>
            </tr>
          </thead>
          <tbody>
            {entry.mapping.map((m) => {
              const ci = data.columns.indexOf(m.column);
              if (m.column === timeCol)
                return (
                  <tr key={m.column}>
                    <td>{m.column}</td>
                    <td colSpan={4} className={styles.dim}>time (independent variable)</td>
                  </tr>
                );
              if (sdOf[m.column])
                return (
                  <tr key={m.column}>
                    <td>{m.column}</td>
                    <td colSpan={4} className={styles.dim} title="Detected by column name (heuristic); used as measurement sd for weighted objectives">
                      sd of {sdOf[m.column]} (name heuristic)
                    </td>
                  </tr>
                );
              const custom = !!m.target && !modelIds.has(m.target);
              return (
                <tr key={m.column}>
                  <td>{m.column}</td>
                  <td>
                    <select
                      className={styles.select}
                      value={!m.target ? NONE : custom ? CUSTOM : m.target}
                      onChange={(e) => {
                        const v = e.target.value;
                        setMapping(m.column, v === NONE ? null : v === CUSTOM ? m.target ?? m.column : v);
                      }}
                      aria-label={`Model id for ${m.column}`}
                    >
                      <option value={NONE}>— unmapped —</option>
                      {info && info.floating.length > 0 && (
                        <optgroup label="Species">
                          {info.floating.map((s) => <option key={s} value={s}>{s}</option>)}
                        </optgroup>
                      )}
                      {info && info.boundary.length > 0 && (
                        <optgroup label="Boundary species">
                          {info.boundary.map((s) => <option key={s} value={s}>{s}</option>)}
                        </optgroup>
                      )}
                      {info && info.parameters.length > 0 && (
                        <optgroup label="Parameters">
                          {info.parameters.map((s) => <option key={s} value={s}>{s}</option>)}
                        </optgroup>
                      )}
                      {info && info.reactions.length > 0 && (
                        <optgroup label="Reaction rates">
                          {info.reactions.map((s) => <option key={s} value={s}>{s}</option>)}
                        </optgroup>
                      )}
                      <option value={CUSTOM}>Custom expression…</option>
                    </select>
                  </td>
                  <td>
                    <ExprInput key={m.target ?? ""} value={m.target ?? ""} onCommit={(v) => setMapping(m.column, v.trim() || null)} column={m.column} />
                  </td>
                  <td>
                    <Badge m={m} />
                  </td>
                  <td className={styles.num}>{ci >= 0 ? countMissing(data, ci, rows) : ""}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </section>

      <Conditions entry={entry} info={info} />

      <section>
        <h4 className={styles.h}>Transforms</h4>
        <div className={styles.row}>
          <span>Missing values{totalMissing ? ` (${totalMissing} in mapped columns)` : ""}:</span>
          <label className={styles.radio} title="Missing cells stay as gaps (null) and are skipped by the objective">
            <input type="radio" checked={policy !== T.dropMissingRows} onChange={() => setMissingPolicy(entry.id, T.keepGaps)} />
            keep as gap
          </label>
          <label className={styles.radio} title="Rows with any missing value in time or a mapped column are dropped">
            <input type="radio" checked={policy === T.dropMissingRows} onChange={() => setMissingPolicy(entry.id, T.dropMissingRows)} />
            drop row
          </label>
          <span className={styles.spacer} />
          <button
            className={styles.btn}
            disabled={entry.transforms.length === 0}
            onClick={() => undoTransform(entry.id)}
            title={entry.transforms.length ? `Undo: ${entry.transforms.at(-1)!.detail}` : "Nothing to undo"}
          >
            Undo
          </button>
        </div>
        {entry.transforms.length === 0 ? (
          <p className={styles.dim}>No transforms. Data is used exactly as imported; missing values are kept as gaps.</p>
        ) : (
          <ol className={styles.transforms}>
            {entry.transforms.map((t, i) => (
              <li key={i}>{t.detail}</li>
            ))}
          </ol>
        )}
      </section>

      <section>
        <h4 className={styles.h}>
          Preview <span className={styles.dim}>(original values; struck-out rows are not used)</span>
        </h4>
        <div className={styles.grid}>
          <table className={styles.table}>
            <thead>
              <tr>
                <th title="Exclude a row (recorded as a transform)">Use</th>
                <th>#</th>
                {data.columns.map((c) => (
                  <th key={c}>{c}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {data.rows.slice(0, shown).map((r, i) => {
                const excluded = isRowExcluded(entry.transforms, i);
                return (
                  <tr key={i} className={clsx(!kept.has(i) && styles.excluded)}>
                    <td>
                      <input
                        type="checkbox"
                        checked={!excluded}
                        disabled={excluded}
                        title={excluded ? "Excluded — use Undo to restore" : "Uncheck to exclude this row"}
                        aria-label={`Use row ${i}`}
                        onChange={() => excludeRow(entry.id, i)}
                      />
                    </td>
                    <td className={styles.dim}>{i}</td>
                    {r.map((v, j) => (
                      <td key={j} className={clsx(styles.num, (v === null || Number.isNaN(v)) && styles.gap)}>
                        {v === null || Number.isNaN(v) ? "—" : fmt(v)}
                      </td>
                    ))}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        <div className={styles.row}>
          <span className={styles.dim}>
            Showing {Math.min(shown, data.rows.length)} of {data.rows.length} rows
          </span>
          {shown < data.rows.length && (
            <button className={styles.btn} onClick={() => setShown((s) => s + PAGE)} title={`Render ${PAGE} more rows`}>
              Show more
            </button>
          )}
        </div>
      </section>
    </div>
  );
};

const ExprInput = ({ value, onCommit, column }: { value: string; onCommit: (v: string) => void; column: string }) => {
  const [draft, setDraft] = useState(value); // parent keys this by value, so it resets when the mapping changes
  return (
    <input
      className={styles.input}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => draft !== value && onCommit(draft)}
      onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
      placeholder="e.g. scale*S1 + bg"
      aria-label={`Observable expression for ${column}`}
      title="Model id or expression in model ids (new symbols such as scale or offset must be defined as parameters)"
    />
  );
};

const Badge = ({ m }: { m: MappingSuggestion }) => {
  if (!m.target) return <span className={clsx(styles.badge, styles.badgeNone)} title={m.reason}>unmapped</span>;
  const level = m.confidence >= 0.9 ? "high" : m.confidence >= 0.5 ? "medium" : "low";
  return (
    <span
      className={clsx(styles.badge, level === "high" ? styles.badgeHigh : level === "medium" ? styles.badgeMed : styles.badgeLow)}
      title={`${m.reason}${level !== "high" ? " — please confirm" : ""}`}
    >
      {level} {Math.round(m.confidence * 100)}%
    </span>
  );
};

const Conditions = ({ entry, info }: { entry: DatasetEntry; info: ModelInfo | null }) => {
  const setCondition = useSetAtom(setConditionAtom);
  const [id, setId] = useState("");
  const [value, setValue] = useState("");
  const ids = info ? [...info.floating, ...info.boundary, ...info.parameters] : [];
  const species = new Set(info ? [...info.floating, ...info.boundary] : []);
  const num = Number(value);
  const canAdd = id !== "" && value.trim() !== "" && Number.isFinite(num);

  return (
    <section>
      <h4 className={styles.h}>
        Conditions <span className={styles.dim}>(initial values overridden for this experiment only)</span>
      </h4>
      {Object.keys(entry.conditions).length > 0 && (
        <table className={styles.table}>
          <tbody>
            {Object.entries(entry.conditions).map(([k, v]) => (
              <tr key={k}>
                <td>{k}</td>
                <td>
                  <input
                    className={styles.input}
                    type="number"
                    defaultValue={v}
                    aria-label={`Value of ${k}`}
                    onBlur={(e) => {
                      const n = Number(e.target.value);
                      if (e.target.value.trim() !== "" && Number.isFinite(n)) setCondition(entry.id, k, n);
                      else e.target.value = String(v);
                    }}
                  />
                </td>
                <td>
                  <button className={styles.btn} onClick={() => setCondition(entry.id, k, null)} title={`Remove override of ${k}`}>
                    Remove
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <div className={styles.row}>
        <select className={styles.select} value={id} onChange={(e) => setId(e.target.value)} aria-label="Condition id" disabled={!info}>
          <option value="">{info ? "Choose species or parameter…" : "Model ids unavailable"}</option>
          {ids.map((s) => (
            <option key={s} value={s}>
              {species.has(s) ? `${s} (initial)` : s}
            </option>
          ))}
        </select>
        <input
          className={styles.input}
          type="number"
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder="value"
          aria-label="Condition value"
        />
        <button
          className={styles.btn}
          disabled={!canAdd}
          title={canAdd ? "Add this initial-value override" : "Choose an id and enter a finite number"}
          onClick={() => {
            setCondition(entry.id, conditionKey(id, species.has(id)), num);
            setId("");
            setValue("");
          }}
        >
          Add override
        </button>
      </div>
    </section>
  );
};

export default DataStep;
