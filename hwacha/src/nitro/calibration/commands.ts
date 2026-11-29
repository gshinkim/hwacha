/**
 * Calibration workspace commands: the one implementation behind the Data / Parameters / Run / Results buttons and the
 * app bridge. State stays in ./state (saved per project by globals/saving.ts); only these write it.
 */
import { atom, type Getter } from "jotai";
import { nitroCall, NITRO_URL } from "@/nitro/engine";
import { editorContentAtom } from "@/globals/model";
import { setModelTextAtom } from "@/nitro/workspaces/modelText";
import { datasetsAtom, problemAtom, progressAtom, runLogAtom, runningAtom, runsAtom, selectedRunAtom, stepAtom, type DatasetEntry } from "./state";
import { buildExperiment, excludeRowTransform, T, timeColumnOf } from "./data/dataset";
import { trajectoriesCsv } from "./results/logic";
import type { CalibrationRun, FitParameter, FitProgress, FitResult, MappingSuggestion, ParsedData } from "./types";

// ---------- Data step ----------

/** Every dataset change also rebuilds problemAtom.experiments, so the two never drift. */
export const commitDatasetsAtom = atom(null, (get, set, update: (prev: DatasetEntry[]) => DatasetEntry[]) => {
  const next = update(get(datasetsAtom));
  set(datasetsAtom, next);
  set(problemAtom, { ...get(problemAtom), experiments: next.map(buildExperiment) });
});

const nextId = (list: DatasetEntry[]) => {
  let n = list.length + 1;
  while (list.some((d) => d.id === `exp${n}`)) n++;
  return `exp${n}`;
};

const entryOf = (get: Getter, id: string) => {
  const list = get(datasetsAtom);
  return list.find((d) => d.id === id) ?? fail(`No experiment "${id}". Experiments: ${list.map((d) => d.id).join(", ") || "none"}.`);
};
const fail: (msg: string) => never = (msg) => {
  throw new Error(msg);
};

/** Parse one table (calib.parseData), suggest its column mapping, add it as a new experiment. */
export const importDatasetAtom = atom(null, async (get, set, { filename, payload }: { filename: string; payload: Record<string, unknown> }) => {
  const model = get(editorContentAtom);
  const raw = await nitroCall<ParsedData>("calib.parseData", { filename, ...payload }, { model });
  // Forgiving import: a text cell ("abc", "n.d.") becomes a gap, and the note says which column and value.
  const bad = new Map<string, unknown[]>();
  const rows = raw.rows.map((r) =>
    r.map((v, j) => {
      if (v === null || typeof v === "number") return v;
      const col = raw.columns[j];
      bad.set(col, [...(bad.get(col) ?? []), v]);
      return null;
    }),
  );
  const notes = [...raw.notes, ...[...bad].map(([c, vs]) => `Column '${c}': ${vs.length} non-numeric value(s) (e.g. "${String(vs[0])}") treated as missing.`)];
  const parsed: ParsedData = { ...raw, rows, notes };
  let mapping: MappingSuggestion[];
  try {
    const res = await nitroCall<{ mappings: MappingSuggestion[] }>("calib.suggestMapping", { columns: parsed.columns }, { model });
    const byCol = new Map(res.mappings.map((m) => [m.column, m]));
    mapping = parsed.columns.map((c) => byCol.get(c) ?? { column: c, target: null, confidence: 0, reason: "no suggestion" });
  } catch (e) {
    const reason = `suggestion unavailable: ${(e as Error).message}`;
    mapping = parsed.columns.map((c) => ({ column: c, target: null, confidence: 0, reason }));
  }
  const entry: DatasetEntry = { id: nextId(get(datasetsAtom)), filename, original: parsed, transforms: [], mapping, conditions: {} };
  set(commitDatasetsAtom, (prev) => [...prev, entry]);
  return entry;
});

/** Change one experiment; unknown ids throw (and change nothing). */
export const updateDatasetAtom = atom(null, (get, set, id: string, fn: (d: DatasetEntry) => DatasetEntry) => {
  entryOf(get, id);
  set(commitDatasetsAtom, (prev) => prev.map((d) => (d.id === id ? fn(d) : d)));
});

/** Remove experiment: its imported data is gone (import it again to undo). */
export const removeDatasetAtom = atom(null, (get, set, id: string) => {
  entryOf(get, id);
  set(commitDatasetsAtom, (prev) => prev.filter((d) => d.id !== id));
});

export const validExperimentId = (id: string, taken: string[]) => /^[A-Za-z_]\w*$/.test(id) && !taken.includes(id);

export const renameDatasetAtom = atom(null, (get, set, id: string, newId: string) => {
  entryOf(get, id);
  const taken = get(datasetsAtom).map((d) => d.id).filter((x) => x !== id);
  if (!validExperimentId(newId, taken)) fail(`"${newId}" is not a unique identifier (letters, digits, _; not ${taken.join(", ") || "another experiment"}).`);
  set(updateDatasetAtom, id, (d) => ({ ...d, id: newId }));
});

/** Map a column to a model id or expression (null unmaps it), like picking a target in the mapping table. */
export const setMappingAtom = atom(null, (get, set, id: string, column: string, target: string | null, reason: string = "set by user") => {
  const e = entryOf(get, id);
  if (!e.mapping.some((m) => m.column === column)) fail(`"${column}" is not a column of ${id}. Columns: ${e.mapping.map((m) => m.column).join(", ")}.`);
  const t = target?.trim() || null;
  set(updateDatasetAtom, id, (d) => ({ ...d, mapping: d.mapping.map((m) => (m.column === column ? { ...m, target: t, confidence: t ? 1 : 0, reason } : m)) }));
});

/** Add or change a per-experiment initial-value override (key as in the contract, e.g. init([S1])); null removes it. */
export const setConditionAtom = atom(null, (get, set, id: string, key: string, value: number | null) => {
  const e = entryOf(get, id);
  if (value === null && !(key in e.conditions)) fail(`Experiment ${id} has no override of "${key}". Overrides: ${Object.keys(e.conditions).join(", ") || "none"}.`);
  if (value !== null && (!Number.isFinite(value) || !key.trim())) fail(`Condition "${key}" must be a finite number, or null to remove it.`);
  set(updateDatasetAtom, id, (d) => {
    const conditions = { ...d.conditions };
    if (value === null) delete conditions[key];
    else conditions[key] = value;
    return { ...d, conditions };
  });
});

/** Record a visible transform (missing-value policy, row exclusion); replayed over the untouched original. */
export const recordTransformAtom = atom(null, (_get, set, id: string, t: DatasetEntry["transforms"][number]) =>
  set(updateDatasetAtom, id, (d) => ({ ...d, transforms: [...d.transforms, t] })),
);

/** Exclude original row `index` (0-based), as unticking Use in the preview. */
export const excludeRowAtom = atom(null, (get, set, id: string, index: number) => {
  const e = entryOf(get, id);
  if (!Number.isInteger(index) || index < 0 || index >= e.original.rows.length) fail(`Row ${index} does not exist in ${id} (rows 0 to ${e.original.rows.length - 1}).`);
  const ti = e.original.columns.indexOf(timeColumnOf(e.original) ?? ""); // same time column as the preview
  set(recordTransformAtom, id, excludeRowTransform(index, ti >= 0 ? e.original.rows[index][ti] : null));
});

/** Missing values: keep as gaps, or drop rows with a missing value in time or a mapped column. */
export const setMissingPolicyAtom = atom(null, (_get, set, id: string, policy: "keepGaps" | "dropMissingRows") =>
  set(recordTransformAtom, id,
    policy === T.dropMissingRows
      ? { kind: T.dropMissingRows, detail: "rows with a missing value in time or a mapped column dropped" }
      : { kind: T.keepGaps, detail: "missing values kept as gaps (null)" }),
);

/** Undo the last transform; returns what was undone, or null when there was none. */
export const undoTransformAtom = atom(null, (get, set, id: string) => {
  const last = entryOf(get, id).transforms.at(-1) ?? null;
  if (last) set(updateDatasetAtom, id, (d) => ({ ...d, transforms: d.transforms.slice(0, -1) }));
  return last;
});

// ---------- Parameters step ----------

/** Reset to suggested: the server's suggested values and heuristic bounds replace the table. */
export const suggestParametersAtom = atom(null, async (get, set) => {
  const r = await nitroCall<{ parameters: FitParameter[] }>("calib.suggestParameters", {}, { model: get(editorContentAtom) });
  set(problemAtom, (p) => ({ ...p, parameters: r.parameters }));
  return r.parameters;
});

// ---------- Run step ----------

/** Thrown when calib.validate refuses the problem; the errors are already in the run log. */
export class FitNotStarted extends Error {}

export interface RunFit {
  /** Keep the problem's objective even when the data has sd columns (the caller chose it). */
  keepObjective?: boolean;
  /** Added to the "Started" log line. */
  note?: string;
  signal?: AbortSignal;
  /** The latest progress, a few times a second. */
  onProgress?: (p: FitProgress) => void;
}

/**
 * The one fit run: validate, pick the objective, calib.fit with live progress and the run log, store the run, select it
 * and show Results. Cancel through runningAtom (the Cancel button) or `signal`.
 */
export const runFitAtom = atom(null, async (get, set, { keepObjective, note, signal, onProgress }: RunFit = {}): Promise<CalibrationRun> => {
  if (get(runningAtom)) throw new Error("A fit is already running in the Calibrate tab.");
  const problem = get(problemAtom);
  const model = get(editorContentAtom);
  const nFit = problem.parameters.filter((p) => p.fit).length;
  const controller = new AbortController();
  signal?.addEventListener("abort", () => controller.abort(), { once: true });
  set(runningAtom, controller);
  set(progressAtom, []);
  set(runLogAtom, []);
  const say = (line: string) => set(runLogAtom, (l) => [...l, `${new Date().toLocaleTimeString()}  ${line}`]);
  // Progress can arrive hundreds of times a second; buffer it and flush a few times a second so React keeps up.
  let buffer: FitProgress[] = [];
  const flush = () => {
    if (buffer.length) {
      const b = buffer;
      buffer = [];
      set(progressAtom, (p) => [...p, ...b]);
      onProgress?.(b[b.length - 1]);
    }
  };
  const timer = setInterval(flush, 200);
  try {
    const v = await nitroCall<{ ok: boolean; errors: string[]; warnings: string[] }>("calib.validate", { problem }, { model });
    v.warnings.forEach((w) => say(`warning: ${w}`));
    if (!v.ok) {
      v.errors.forEach((e) => say(`error: ${e}`));
      say("Not started: fix the errors above.");
      throw new FitNotStarted(`Fit not started: ${v.errors.join("; ")}`);
    }
    // Per-point standard deviations make weighted least squares the right objective (and the CIs honest);
    // plain SSE would weight a 0.01-sd point the same as a 0.5-sd one.
    const hasSd = problem.experiments.some((e) => Object.values(e.observables).some((o) => o.sd?.some((x) => x != null && x > 0)));
    const fitProblem = hasSd && problem.objective === "sse" && !keepObjective ? { ...problem, objective: "wlsq" as const } : problem;
    if (fitProblem !== problem) {
      set(problemAtom, fitProblem);
      say("Your data has standard deviations, so the fit uses weighted least squares (choose another objective under Advanced).");
    }
    say(`Started ${fitProblem.method}, ${nFit} parameters, objective ${fitProblem.objective}${note ? ` (${note})` : ""}.`);
    const result = await nitroCall<FitResult>("calib.fit", { problem: fitProblem }, { model, signal: controller.signal, onProgress: (p) => buffer.push(p as FitProgress) });
    flush();
    // Fast fits finish before the first progress tick; always end the chart on the final cost.
    set(progressAtom, (p) => [...p, { iter: (p.at(-1)?.iter ?? 0) + 1, best: result.cost, evals: result.nEvals }]);
    say(`${result.status}: ${result.message} (cost ${result.cost}, ${result.nEvals} evaluations, ${result.nFailures} failed simulations, ${result.runtimeSec.toFixed(1)} s)`);
    const run: CalibrationRun = { id: get(runsAtom).length, problem: fitProblem, result }; // id == index
    set(runsAtom, (runs) => [...runs, run]);
    set(selectedRunAtom, run.id);
    set(stepAtom, "Results");
    return run;
  } catch (e) {
    flush();
    if (!(e instanceof FitNotStarted)) say(`Failed: ${(e as Error).message}`);
    throw e;
  } finally {
    clearInterval(timer);
    set(runningAtom, null);
  }
});

/** Cancel the running fit; false when none runs. */
export const cancelFitAtom = atom(null, (get) => {
  const c = get(runningAtom);
  c?.abort();
  return Boolean(c);
});

// ---------- Results step ----------

/** The run `id`, else the selected run, else the latest. Throws naming the runs when there is no such run. */
export const runOf = (get: Getter, id?: number) => {
  const runs = get(runsAtom);
  const want = id ?? get(selectedRunAtom) ?? runs.at(-1)?.id;
  return runs.find((r) => r.id === want) ?? fail(runs.length ? `No run #${want}. Runs: ${runs.map((r) => r.id).join(", ")}.` : "No calibration run yet. Run a fit first.");
};

/** Apply to model: the run's fitted Antimony into the editor (undoable). */
export const applyRunAtom = atom(null, async (get, set, id?: number) => {
  const run = runOf(get, id);
  if (run.result.status === "failed" || !run.result.antimony) fail(`Run #${run.id} failed or returned no fitted model, so there is nothing to apply.`);
  return { run, result: await set(setModelTextAtom, run.result.antimony) };
});

export type CalibrationExport = "json" | "trajectories" | "script";

/** The Results step's exports as `{filename, text}`: problem+result JSON bundle, trajectories CSV, reproduction script. */
export const exportRunAtom = atom(null, async (get, _set, kind: CalibrationExport, id?: number) => {
  const run = runOf(get, id);
  const stamp = `calibration_run${run.id}`;
  if (kind === "trajectories") return { filename: `${stamp}_trajectories.csv`, text: trajectoriesCsv(run) };
  if (kind === "script") {
    const { python } = await nitroCall<{ python: string }>("calib.script", { problem: run.problem }, { model: get(editorContentAtom) });
    return { filename: `${stamp}.py`, text: python };
  }
  const bundle = {
    format: "hwacha-calibration/1",
    exportedAt: new Date().toISOString(),
    engine: { name: "tellurium_nitro (RoadRunner Nitro)", server: NITRO_URL },
    editorModelAtExport: get(editorContentAtom),
    datasets: get(datasetsAtom).map((d) => ({ id: d.id, filename: d.filename, transforms: d.transforms, mapping: d.mapping, conditions: d.conditions })),
    problem: run.problem,
    result: run.result,
  };
  return { filename: `${stamp}.json`, text: JSON.stringify(bundle, null, 2) };
});
