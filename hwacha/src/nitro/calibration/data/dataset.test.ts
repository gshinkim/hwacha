import { describe, expect, it } from "vitest";
import type { DatasetEntry } from "../state";
import { buildExperiment, conditionKey, excludeRowTransform, formatOf, keptRows, sdColumns, T, usedRows } from "./dataset";

const entry = (over: Partial<DatasetEntry> = {}): DatasetEntry => ({
  id: "exp1",
  filename: "d.csv",
  original: {
    columns: ["time", "S1", "S1_sd", "junk"],
    rows: [
      [0, 1, 0.1, 9],
      [1, null, 0.1, 9],
      [2, 3, null, 9],
    ],
    layout: "wide",
    timeColumn: "time",
    notes: [],
  },
  transforms: [],
  mapping: [
    { column: "time", target: null, confidence: 1, reason: "time" },
    { column: "S1", target: "S1", confidence: 1, reason: "exact" },
    { column: "junk", target: null, confidence: 0, reason: "" },
  ],
  conditions: { "init([S1])": 5 },
  ...over,
});

describe("calibration dataset helpers", () => {
  it("keeps gaps as null by default and pairs sd columns", () => {
    const e = buildExperiment(entry());
    expect(e.time).toEqual([0, 1, 2]);
    expect(e.observables.S1).toEqual({ expr: "S1", values: [1, null, 3], sd: [0.1, 0.1, null] });
    expect(e.observables.junk).toBeUndefined();
    expect(e.conditions).toEqual({ "init([S1])": 5 });
  });

  it("drops rows with missing mapped values only, and the last policy wins", () => {
    const e = buildExperiment(entry({ transforms: [{ kind: T.dropMissingRows, detail: "" }] }));
    expect(e.time).toEqual([0, 2]);
    const back = buildExperiment(
      entry({ transforms: [{ kind: T.dropMissingRows, detail: "" }, { kind: T.keepGaps, detail: "" }] }),
    );
    expect(back.time).toEqual([0, 1, 2]);
  });

  it("excludes recorded rows and never mutates the original", () => {
    const en = entry({ transforms: [excludeRowTransform(0, 0)] });
    expect(buildExperiment(en).time).toEqual([1, 2]);
    expect(en.original.rows.length).toBe(3);
    expect(keptRows(en.original, en.transforms, [])).toEqual([1, 2]);
  });

  it("rows with no time value are dropped under keep-gaps and reported by usedRows", () => {
    const en = entry();
    en.original = { ...en.original, rows: [[0, 1, 0.1, 9], [null, 2, 0.1, 9], [2, 3, 0.1, 9]] };
    expect(buildExperiment(en).time).toEqual([0, 2]);
    expect(usedRows(en.original, en.transforms, [1])).toEqual({ rows: [0, 2], noTime: [1] });
  });

  it("custom expressions pass through as expr", () => {
    const e = buildExperiment(
      entry({ mapping: [{ column: "junk", target: "scale*S1 + bg", confidence: 1, reason: "user" }] }),
    );
    expect(e.observables.junk.expr).toBe("scale*S1 + bg");
  });

  it("small helpers", () => {
    expect(sdColumns(["A", "A_sd", "sd(B)", "B", "C"])).toEqual({ A: "A_sd", B: "sd(B)" });
    expect(conditionKey("S1", true)).toBe("init([S1])");
    expect(conditionKey("k1", false)).toBe("k1");
    expect(formatOf("x.XLSX")).toBe("xlsx");
    expect(formatOf("x.txt")).toBeUndefined();
  });
});
