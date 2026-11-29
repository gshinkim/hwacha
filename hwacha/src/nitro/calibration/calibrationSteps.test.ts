import { describe, expect, it } from "vitest";
import { applyPreset, matchPreset, OBJECTIVES, PRESETS } from "./RunStep";
import { editParam, rowIssues } from "./ParamsStep";
import { stepDone } from "./CalibrationWorkspace";
import type { CalibrationProblem, FitParameter } from "./types";

const base: CalibrationProblem = {
  experiments: [],
  parameters: [],
  objective: "sse",
  method: "lm",
  options: { starts: 5, sampler: "random", seed: 7, maxiter: 10, local: "trf" },
};
const k1: FitParameter = { id: "k1", value: 1, lower: 0.1, upper: 10, scale: "log10", fit: true, boundSource: "heuristic" };

describe("RunStep presets", () => {
  it("applies each preset, keeps the seed, and recognises it back", () => {
    for (const name of Object.keys(PRESETS) as (keyof typeof PRESETS)[]) {
      const p = applyPreset(base, name);
      expect(p.method).toBe(PRESETS[name].method);
      expect(p.options.seed).toBe(7);
      expect(matchPreset(p)).toBe(name);
    }
    expect(matchPreset(base)).toBeNull();
  });
  it("documents an assumption for every objective", () => {
    for (const o of Object.values(OBJECTIVES)) expect(o.assumption.length).toBeGreaterThan(20);
  });
});

describe("ParamsStep rows", () => {
  it("flags bad bounds locally", () => {
    expect(rowIssues(k1)).toEqual([]);
    expect(rowIssues({ ...k1, lower: 0 })).toContain("log10 scale needs lower > 0");
    expect(rowIssues({ ...k1, value: 20 })).toContain("start value is outside the bounds");
    expect(rowIssues({ ...k1, lower: 10, upper: 1 })).toContain("lower must be below upper");
  });
  it("marks bounds as user only when a bound is edited", () => {
    expect(editParam(k1, { value: 2 }).boundSource).toBe("heuristic");
    expect(editParam(k1, { fit: false }).boundSource).toBe("heuristic");
    expect(editParam(k1, { upper: 5 }).boundSource).toBe("user");
  });
});

describe("Calibration step marks", () => {
  it("marks a step done once what it produces exists, never Results", () => {
    const empty = { datasets: [], fitted: 0, runs: [] };
    for (const step of ["Data", "Parameters", "Run", "Results"] as const) expect(stepDone(step, empty)).toBe(false);
    const full = { datasets: [{}], fitted: 2, runs: [{}] };
    expect(stepDone("Data", full)).toBe(true);
    expect(stepDone("Parameters", full)).toBe(true);
    expect(stepDone("Run", full)).toBe(true);
    expect(stepDone("Results", full)).toBe(false);
  });
});
