/**
 * Pure helpers for the calibration Data step: replay recorded transforms over the untouched original,
 * detect sd columns, and build contract Experiment objects (docs/CONTRACTS.md, calib.*).
 */
import type { DatasetEntry } from "../state";
import type { Experiment, ObservableData, ParsedData } from "../types";

export type Transform = DatasetEntry["transforms"][number];

/** Transform kinds the Data step records. `detail` of excludeRow starts with "row N" (N = original row index). */
export const T = {
  keepGaps: "keepGaps",
  dropMissingRows: "dropMissingRows",
  excludeRow: "excludeRow",
} as const;

export const excludeRowTransform = (index: number, time: number | null): Transform => ({
  kind: T.excludeRow,
  detail: `row ${index}${time === null ? "" : ` (t=${time})`} excluded`,
});

const rowIndexOf = (t: Transform) => Number(/^row (\d+)/.exec(t.detail)?.[1] ?? NaN);

export const isRowExcluded = (transforms: Transform[], index: number) =>
  transforms.some((t) => t.kind === T.excludeRow && rowIndexOf(t) === index);

/** Which original row indices survive the transform list, in order. Missing-value policy: last one recorded wins. */
export const keptRows = (original: ParsedData, transforms: Transform[], checkColumns: number[]): number[] => {
  const excluded = new Set(transforms.filter((t) => t.kind === T.excludeRow).map(rowIndexOf));
  const policy = [...transforms].reverse().find((t) => t.kind === T.keepGaps || t.kind === T.dropMissingRows);
  const drop = policy?.kind === T.dropMissingRows;
  const out: number[] = [];
  original.rows.forEach((row, i) => {
    if (excluded.has(i)) return;
    if (drop && checkColumns.some((c) => row[c] === null || Number.isNaN(row[c]))) return;
    out.push(i);
  });
  return out;
};

export const missingPolicy = (transforms: Transform[]): "keepGaps" | "dropMissingRows" | null => {
  const p = [...transforms].reverse().find((t) => t.kind === T.keepGaps || t.kind === T.dropMissingRows);
  return (p?.kind as "keepGaps" | "dropMissingRows" | undefined) ?? null;
};

const SD_PATTERNS = [/^(.+?)[ _.-]?(sd|std|stdev|se|sem|err|error)$/i, /^(sd|std|se|sem)[ _.(-](.+?)\)?$/i];

/** Map of observable column to its sd column, by naming convention (heuristic, shown to the user). */
export const sdColumns = (columns: string[]): Record<string, string> => {
  const set = new Set(columns);
  const out: Record<string, string> = {};
  for (const c of columns) {
    for (const re of SD_PATTERNS) {
      const m = re.exec(c);
      if (!m) continue;
      const base = re === SD_PATTERNS[0] ? m[1] : m[2];
      if (base && set.has(base) && base !== c) out[base] = c;
    }
  }
  return out;
};

export const countMissing = (data: ParsedData, col: number, rows: number[]) =>
  rows.reduce((n, r) => n + (data.rows[r][col] === null || Number.isNaN(data.rows[r][col]) ? 1 : 0), 0);

/** Observable id from a column header: identifier-safe, unique within the experiment. */
export const obsId = (column: string) => {
  const s = column.replace(/[^A-Za-z0-9_]/g, "_").replace(/^(\d)/, "_$1");
  return s || "obs";
};

/** Time column: parser's choice, else a header that looks like time, else the first column. */
export const timeColumnOf = (data: ParsedData) =>
  data.timeColumn ?? data.columns.find((c) => /^(time|t|times?|hours?|min(utes)?|sec(onds)?|h|s)$/i.test(c.trim())) ?? data.columns[0] ?? null;

const isMissing = (v: number | null) => v === null || Number.isNaN(v);

/**
 * Rows that reach the fit: keptRows minus rows with no time value, which cannot be placed on the time axis
 * under any missing-value policy. `noTime` lists those dropped rows so the UI can report them.
 */
export const usedRows = (data: ParsedData, transforms: Transform[], checkColumns: number[]) => {
  const timeCol = timeColumnOf(data);
  const ti = timeCol === null ? -1 : data.columns.indexOf(timeCol);
  const kept = keptRows(data, transforms, ti < 0 ? checkColumns : [ti, ...checkColumns.filter((c) => c !== ti)]);
  if (ti < 0) return { rows: kept, noTime: [] as number[] };
  return { rows: kept.filter((r) => !isMissing(data.rows[r][ti])), noTime: kept.filter((r) => isMissing(data.rows[r][ti])) };
};

/** Build the contract Experiment. Only columns with a target (model id or custom expression) become observables. */
export const buildExperiment = (entry: DatasetEntry): Experiment => {
  const data = entry.original;
  const timeCol = timeColumnOf(data);
  const ti = timeCol === null ? -1 : data.columns.indexOf(timeCol);
  const sds = sdColumns(data.columns);
  const sdCols = new Set(Object.values(sds));
  const mapped = entry.mapping.filter((m) => m.target && m.target.trim() && m.column !== timeCol && !sdCols.has(m.column));
  const { rows } = usedRows(data, entry.transforms, mapped.map((m) => data.columns.indexOf(m.column)).filter((i) => i >= 0));
  const col = (name: string) => {
    const i = data.columns.indexOf(name);
    return rows.map((r) => {
      const v = data.rows[r][i];
      return isMissing(v) ? null : v;
    });
  };
  const observables: Record<string, ObservableData> = {};
  for (const m of mapped) {
    let id = obsId(m.column);
    while (observables[id]) id += "_";
    observables[id] = { expr: m.target!.trim(), values: col(m.column), sd: sds[m.column] ? col(sds[m.column]) : null };
  }
  return {
    id: entry.id,
    conditions: { ...entry.conditions },
    time: ti < 0 ? rows.map((_, k) => k) : rows.map((r) => data.rows[r][ti] as number),
    observables,
  };
};

/** Condition key in the contract's form: species initial value becomes init([S]), anything else its id. */
export const conditionKey = (id: string, isSpecies: boolean) => (isSpecies ? `init([${id}])` : id);

/** Guess parse format from a filename. xlsx is sent as base64. */
export const formatOf = (filename: string): "csv" | "tsv" | "json" | "xlsx" | undefined => {
  const ext = filename.toLowerCase().split(".").pop();
  if (ext === "csv") return "csv";
  if (ext === "tsv" || ext === "tab") return "tsv";
  if (ext === "json") return "json";
  if (ext === "xlsx") return "xlsx";
  return undefined; // .txt: let the server sniff the delimiter
};
