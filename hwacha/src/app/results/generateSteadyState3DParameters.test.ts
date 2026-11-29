import { describe, expect, it } from "vitest";
import { generateSteadyState3DParameters } from "./generateSteadyState3DParameters";
import { defaultGraphSettings } from "@/globals/graphPresets";
import type { SteadyStateResult } from "@/features/simulation/Simulator";

const empty = { rows: [], columns: [], values: [] };
const result: SteadyStateResult = {
  type: "steadyState",
  value: 0,
  concentrations: [],
  eigenValues: [],
  jacobian: empty,
  fluxControl: empty,
  elasticities: empty,
  concentrationControl: {
    rows: ["S1", "S2"],
    columns: ["J1", "J2", "J3"],
    values: [
      [0.4, -0.2, NaN],
      [0.1, -0.5, 0],
    ],
  },
};

type Opt = {
  title: { subtext: string };
  visualMap: { min: number; max: number; inRange: { color: string[] } };
  series: { data: number[][] }[];
};

describe("generateSteadyState3DParameters", () => {
  it("builds a signed bar chart with rows/cols title", () => {
    const o = generateSteadyState3DParameters(
      result,
      defaultGraphSettings,
      "Concentration Control",
    ) as unknown as Opt;
    expect(o.title.subtext).toBe("rows: 2    cols: 3");
    expect(o.visualMap.min).toBe(-0.5); // symmetric around zero
    expect(o.visualMap.max).toBe(0.5);
    expect(o.series[0].data).toHaveLength(5); // NaN dropped
    expect(o.series[0].data).toContainEqual([1, 1, -0.5]);
  });

  it("returns undefined for an empty matrix", () => {
    expect(
      generateSteadyState3DParameters(result, defaultGraphSettings, "Jacobian"),
    ).toBeUndefined();
  });

  it("uses a palette gradient when one is chosen", () => {
    const o = generateSteadyState3DParameters(
      result,
      defaultGraphSettings,
      "Concentration Control",
      { scheme: "BlueRed" },
    ) as unknown as Opt;
    expect(o.visualMap.inRange.color).toHaveLength(11);
  });
});
