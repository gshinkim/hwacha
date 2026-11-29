/** Pure helpers for the calibration Results step: assignment diff, CSV/JSON export, number formatting. */
import type { CalibrationRun } from "../types";

export interface AssignmentChange { name: string; before: string | null; after: string | null }

// `k1 = 0.3;` or `const k1 = 0.3` or `var k1 := ...`; first statement on the line only.
const ASSIGN = /^\s*(?:const\s+|var\s+)?([A-Za-z_][\w.]*)\s*=\s*([^;#/\n]+?)\s*;?\s*(?:(?:#|\/\/).*)?$/;

const assignments = (src: string): Map<string, string> => {
  const out = new Map<string, string>();
  for (const line of src.split("\n")) {
    const m = ASSIGN.exec(line);
    if (m) out.set(m[1], m[2].trim()); // later assignment wins, like Antimony
  }
  return out;
};

/** Assignment-level diff between the current editor model and the fitted model, plus how many other lines differ. */
export const assignmentDiff = (before: string, after: string): { changes: AssignmentChange[]; otherLinesChanged: number } => {
  const a = assignments(before);
  const b = assignments(after);
  const changes: AssignmentChange[] = [];
  for (const [name, v] of b) if (a.get(name) !== v) changes.push({ name, before: a.get(name) ?? null, after: v });
  for (const [name, v] of a) if (!b.has(name)) changes.push({ name, before: v, after: null });
  const isAssign = (l: string) => ASSIGN.test(l);
  const rest = (s: string) => s.split("\n").filter((l) => !isAssign(l)).map((l) => l.trim()).filter(Boolean);
  const ra = rest(before);
  const rb = rest(after);
  const count = new Map<string, number>();
  for (const l of ra) count.set(l, (count.get(l) ?? 0) + 1);
  let common = 0;
  for (const l of rb) {
    const c = count.get(l) ?? 0;
    if (c > 0) { common++; count.set(l, c - 1); }
  }
  return { changes, otherLinesChanged: ra.length + rb.length - 2 * common };
};

const csvCell = (v: string | number | null) => {
  if (v === null || (typeof v === "number" && !Number.isFinite(v))) return "";
  const s = String(v);
  return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
};

/** Long-format CSV: one row per (experiment, kind, observable, time). kind = fit | data. */
export const trajectoriesCsv = (run: CalibrationRun): string => {
  const rows: (string | number | null)[][] = [["experiment", "kind", "observable", "time", "value", "sd"]];
  for (const [expId, traj] of Object.entries(run.result.trajectories)) {
    const t = traj.time ?? [];
    for (const [obs, vals] of Object.entries(traj)) {
      if (obs === "time") continue;
      vals.forEach((v, i) => rows.push([expId, "fit", obs, t[i] ?? null, v, null]));
    }
  }
  for (const exp of run.problem.experiments) {
    for (const [obs, d] of Object.entries(exp.observables)) {
      d.values.forEach((v, i) => rows.push([exp.id, "data", obs, exp.time[i] ?? null, v, d.sd?.[i] ?? null]));
    }
  }
  return rows.map((r) => r.map(csvCell).join(",")).join("\n") + "\n";
};

/** Finite start costs, ascending. Failed starts (null/non-finite) are counted separately, never plotted as numbers. */
export const waterfall = (starts: CalibrationRun["result"]["starts"]) => {
  const ok = starts.map((s) => s.cost).filter((c): c is number => c !== null && Number.isFinite(c)).sort((x, y) => x - y);
  return { costs: ok, failed: starts.length - ok.length };
};

export const fmt = (v: number | null | undefined, digits = 4): string => {
  if (v === null || v === undefined) return "n/a";
  if (!Number.isFinite(v)) return String(v);
  if (v === 0) return "0";
  const a = Math.abs(v);
  return a >= 1e5 || a < 1e-3 ? v.toExponential(digits - 1) : Number(v.toPrecision(digits)).toString();
};
