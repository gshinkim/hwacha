import { describe, expect, it } from "vitest";
import { autoLayout, findRateLaw, findValue, lineDiff, nextId, placeNodes, type PathwayGraph } from "./logic";

const chain: PathwayGraph = {
  nodes: [
    { id: "S1", kind: "species", label: "S1", compartment: "c", annotations: [] },
    { id: "S2", kind: "species", label: "S2", compartment: "c", annotations: [] },
    { id: "S3", kind: "species", label: "S3", compartment: "c", annotations: [], x: 5, y: 6 },
    { id: "J1", kind: "reaction", label: "J1", compartment: null, annotations: [] },
    { id: "J2", kind: "reaction", label: "J2", compartment: null, annotations: [] },
  ],
  edges: [
    { source: "S1", target: "J1", role: "reactant", stoich: 1 },
    { source: "J1", target: "S2", role: "product", stoich: 1 },
    { source: "S2", target: "J2", role: "reactant", stoich: 1 },
    { source: "J2", target: "S3", role: "product", stoich: 1 },
  ],
};

describe("pathway logic", () => {
  it("lays a chain out left to right with reactions between species", () => {
    const p = autoLayout(chain);
    expect(p.get("S1")!.x).toBeLessThan(p.get("J1")!.x);
    expect(p.get("J1")!.x).toBeLessThan(p.get("S2")!.x);
    expect(p.get("S2")!.x).toBeLessThan(p.get("S3")!.x);
  });

  it("keeps server positions", () => {
    expect(placeNodes(chain).get("S3")).toEqual({ x: 5, y: 6 });
  });

  it("handles a cycle without hanging", () => {
    const cyc: PathwayGraph = {
      nodes: chain.nodes,
      edges: [...chain.edges, { source: "S3", target: "J1", role: "reactant", stoich: 1 }],
    };
    expect(autoLayout(cyc).size).toBe(5);
  });

  it("diffs lines", () => {
    expect(lineDiff("a\nb\nc", "a\nx\nc")).toEqual([
      { kind: " ", text: "a" },
      { kind: "-", text: "b" },
      { kind: "+", text: "x" },
      { kind: " ", text: "c" },
    ]);
  });

  it("reads values and rate laws from antimony", () => {
    const ant = "J1: S1 -> S2; k1*S1\nS1 = 10\nk1 = 0.1; S1 = 12";
    expect(findValue(ant, "S1")).toBe("12");
    expect(findValue(ant, "k1")).toBe("0.1");
    expect(findRateLaw(ant, "J1")).toBe("k1*S1");
    expect(findValue(ant, "S9")).toBeNull();
  });

  it("picks a free id", () => {
    expect(nextId("S", ["S1", "S2"])).toBe("S3");
  });
});
