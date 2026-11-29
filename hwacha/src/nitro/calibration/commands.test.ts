import { describe, expect, it, vi } from "vitest";
import { createStore } from "jotai";
import { datasetsAtom, problemAtom, progressAtom, runLogAtom, runningAtom, runsAtom, selectedRunAtom, stepAtom, type DatasetEntry } from "./state";
import {
  cancelFitAtom, excludeRowAtom, exportRunAtom, FitNotStarted, importDatasetAtom, removeDatasetAtom, renameDatasetAtom, runFitAtom, setMissingPolicyAtom,
  undoTransformAtom,
} from "./commands";

const h = vi.hoisted(() => ({ valid: true, hang: false }));
const result = { status: "converged", message: "ok", parameters: [{ id: "k1", estimate: 0.5, ci95: [0.4, 0.6], atBound: false }], cost: 1, rmse: 1, aic: 0, bic: 0, nEvals: 9, nFailures: 0, runtimeSec: 0.1, conditionNumber: 1, starts: [], trajectories: {}, residuals: {}, antimony: "k1 = 0.5" };

vi.mock("@/nitro/engine", () => ({
  NITRO_URL: "ws://test",
  nitroCall: vi.fn((type: string, _p: unknown, o: { signal?: AbortSignal; onProgress?: (p: unknown) => void } = {}) => {
    if (type === "calib.validate") return Promise.resolve(h.valid ? { ok: true, errors: [], warnings: [] } : { ok: false, errors: ["no data"], warnings: [] });
    if (type === "calib.fit") {
      o.onProgress?.({ iter: 1, best: 2, evals: 3 });
      return new Promise((resolve) => {
        o.signal?.addEventListener("abort", () => resolve({ ...result, status: "cancelled" }));
        if (!h.hang) resolve(result);
      });
    }
    if (type === "calib.parseData")
      return Promise.resolve({ columns: ["time", "B"], rows: [[0, 1], [1, "abc"]], layout: "wide", timeColumn: "time", notes: [] });
    return Promise.reject(new Error(type));
  }),
}));

const parsed = { columns: ["time", "S1"], rows: [[0, 1], [1, null], [2, 3]], layout: "wide" as const, timeColumn: "time", notes: [] };
const entry = (id: string): DatasetEntry => ({
  id, filename: `${id}.csv`, original: parsed, transforms: [], conditions: {},
  mapping: [{ column: "time", target: null, confidence: 0, reason: "" }, { column: "S1", target: "S1", confidence: 1, reason: "" }],
});
const withData = () => {
  const store = createStore();
  store.set(datasetsAtom, [entry("exp1"), entry("exp2")]);
  store.set(problemAtom, (p) => ({ ...p, experiments: [], parameters: [{ id: "k1", value: 1, lower: 0.01, upper: 10, scale: "log10", fit: true, boundSource: "user" }] }));
  return store;
};

describe("calibration fit command", () => {
  it("validates, fits, logs, stores and selects the run, and shows Results", async () => {
    h.valid = true;
    h.hang = false;
    const store = withData();
    const seen: unknown[] = [];
    const run = await store.set(runFitAtom, { note: "test", onProgress: (p) => seen.push(p) });
    expect(run.id).toBe(0);
    expect(store.get(runsAtom)).toHaveLength(1);
    expect(store.get(selectedRunAtom)).toBe(0);
    expect(store.get(stepAtom)).toBe("Results");
    expect(store.get(progressAtom).at(-1)).toMatchObject({ best: 1, evals: 9 }); // ends on the final cost
    expect(store.get(runLogAtom).join("\n")).toMatch(/Started multistart, 1 parameters, objective sse \(test\)[\s\S]*converged: ok/);
    expect(store.get(runningAtom)).toBeNull();
    const csv = await store.set(exportRunAtom, "trajectories");
    expect(csv.filename).toBe("calibration_run0_trajectories.csv");
    const json = JSON.parse((await store.set(exportRunAtom, "json", 0)).text) as { result: { cost: number } };
    expect(json.result.cost).toBe(1);
    await expect(store.set(exportRunAtom, "json", 7)).rejects.toThrow(/No run #7/);
  });

  it("a refused problem logs the errors and stores nothing", async () => {
    h.valid = false;
    const store = withData();
    await expect(store.set(runFitAtom)).rejects.toBeInstanceOf(FitNotStarted);
    expect(store.get(runLogAtom).join("\n")).toMatch(/error: no data[\s\S]*Not started/);
    expect(store.get(runsAtom)).toEqual([]);
  });

  it("Cancel stops the one running fit; a second run is refused meanwhile", async () => {
    h.valid = true;
    h.hang = true;
    const store = withData();
    const run = store.set(runFitAtom);
    await vi.waitFor(() => expect(store.get(runningAtom)).not.toBeNull());
    await expect(store.set(runFitAtom)).rejects.toThrow(/already running/);
    expect(store.set(cancelFitAtom)).toBe(true);
    expect((await run).result.status).toBe("cancelled");
    expect(store.set(cancelFitAtom)).toBe(false);
  });
});

describe("calibration data commands", () => {
  it("remove, rename, exclude, missing policy and undo keep problem.experiments in step", () => {
    const store = withData();
    expect(() => store.set(removeDatasetAtom, "exp9")).toThrow(/No experiment "exp9"/);
    store.set(removeDatasetAtom, "exp1");
    expect(store.get(problemAtom).experiments.map((e) => e.id)).toEqual(["exp2"]);
    expect(() => store.set(renameDatasetAtom, "exp2", "1bad")).toThrow(/not a unique identifier/);
    store.set(renameDatasetAtom, "exp2", "dose_high");
    expect(store.get(problemAtom).experiments[0].id).toBe("dose_high");
    store.set(excludeRowAtom, "dose_high", 2);
    expect(store.get(problemAtom).experiments[0].time).toEqual([0, 1]);
    expect(() => store.set(excludeRowAtom, "dose_high", 9)).toThrow(/Row 9 does not exist/);
    store.set(setMissingPolicyAtom, "dose_high", "dropMissingRows");
    expect(store.get(problemAtom).experiments[0].time).toEqual([0]);
    expect(store.set(undoTransformAtom, "dose_high")?.kind).toBe("dropMissingRows");
    expect(store.set(undoTransformAtom, "dose_high")?.detail).toBe("row 2 (t=2) excluded");
    expect(store.set(undoTransformAtom, "dose_high")).toBeNull();
    expect(store.get(problemAtom).experiments[0].time).toEqual([0, 1, 2]);
  });
});

describe("calibration import", () => {
  it("turns a text cell into a gap and says so, instead of crashing the preview", async () => {
    const store = createStore();
    const e = await store.set(importDatasetAtom, { filename: "x.csv", payload: { text: "" } });
    expect(e.original.rows[1]).toEqual([1, null]);
    expect(e.original.notes.at(-1)).toBe(`Column 'B': 1 non-numeric value(s) (e.g. "abc") treated as missing.`);
  });
});
