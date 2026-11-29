import { describe, expect, it } from "vitest";
import { locate, parseData } from "./logic";
import { runLabel } from "./ValidationWorkspace";

describe("parseData", () => {
  it("reads wide csv with sd columns and gaps", () => {
    const d = parseData("time,S1,S1_sd,S2\n0,1,0.1,\n1,2,0.2,3\n");
    expect(d.time).toEqual([0, 1]);
    expect(d.series).toEqual({ S1: [1, 2], S2: [null, 3] });
    expect(d.sd).toEqual({ S1: [0.1, 0.2] });
  });
  it("reads tsv and rejects junk", () => {
    expect(parseData("t\tX\n0\t5").series.X).toEqual([5]);
    expect(() => parseData("time,X\n0,abc")).toThrow(/not a number/);
    expect(() => parseData("time,X_sd\n0,1")).toThrow();
  });
});

describe("locate", () => {
  const src = "// J1 comment\nJ1: S1 -> S2; k1*S1\nk1 = 0.1\nS1 = 10";
  it("finds reactions, assignments and bare ids", () => {
    expect(locate(src, "reaction J1")).toEqual({ line: 2, startCol: 1, endCol: 3 });
    expect(locate(src, "parameter k1")).toEqual({ line: 3, startCol: 1, endCol: 3 });
    expect(locate(src, "species S2")).toEqual({ line: 2, startCol: 11, endCol: 13 });
    expect(locate(src, null)).toBeNull();
    expect(locate(src, "nope")).toBeNull();
  });
});

describe("Validate run button label", () => {
  it("says what one primary button will run", () => {
    expect(runLabel(7, 7)).toBe("Run all 7 tools");
    expect(runLabel(3, 7)).toBe("Run 3 of 7 tools");
    expect(runLabel(0, 7)).toBe("Run");
  });
});
