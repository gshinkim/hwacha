import { describe, expect, it } from "vitest";
import { assignmentDiff, fmt, trajectoriesCsv, waterfall } from "./logic";
import type { CalibrationRun } from "../types";

describe("calibration results logic", () => {
  it("diffs assignments and counts other changed lines", () => {
    const before = "model m\n  J1: S1 -> S2; k1*S1\n  k1 = 0.3;\n  k2 = 1 // c\n  S1 = 10\nend";
    const after = "model m\n  J1: S1 -> S2; k1*S1\n  k1 = 0.512;\n  k2 = 1\n  S1 = 10\n  k3 = 2\nend";
    const { changes, otherLinesChanged } = assignmentDiff(before, after);
    expect(changes).toEqual([
      { name: "k1", before: "0.3", after: "0.512" },
      { name: "k3", before: null, after: "2" },
    ]);
    expect(otherLinesChanged).toBe(0);
    expect(assignmentDiff("a = 1\nfoo\n", "a = 1\nbar\n").otherLinesChanged).toBe(2);
  });

  it("writes long CSV with fit and data rows", () => {
    const run = {
      id: 1,
      problem: { experiments: [{ id: "e", conditions: {}, time: [0, 1], observables: { S1: { expr: "S1", values: [1, null], sd: [0.1, 0.2] } } }] },
      result: { trajectories: { e: { time: [0, 1], S1: [1.1, 0.9] } } },
    } as unknown as CalibrationRun;
    expect(trajectoriesCsv(run)).toBe(
      "experiment,kind,observable,time,value,sd\ne,fit,S1,0,1.1,\ne,fit,S1,1,0.9,\ne,data,S1,0,1,0.1\ne,data,S1,1,,0.2\n",
    );
  });

  it("sorts waterfall and counts failures", () => {
    expect(waterfall([{ cost: 3, status: "ok" }, { cost: null, status: "failed" }, { cost: 1, status: "ok" }])).toEqual({ costs: [1, 3], failed: 1 });
    expect(fmt(0.000012346)).toBe("1.235e-5");
    expect(fmt(12.3456)).toBe("12.35");
    expect(fmt(null)).toBe("n/a");
  });
});
