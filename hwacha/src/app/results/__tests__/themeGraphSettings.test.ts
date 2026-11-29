import { expect, test } from "vitest";
import { builtinGraphPresets, defaultGraphSettings } from "@/globals/graphPresets";
import { themeGraphSettings, type ChartColors } from "../visuals/chartColors";

const c: ChartColors = { bg: "rgb(1,1,1)", fg: "rgb(2,2,2)", dim: "rgb(3,3,3)", line: "rgb(4,4,4)", pos: "", neg: "", dark: true };

test("default colors follow the theme, edited ones stay", () => {
  const g = themeGraphSettings(defaultGraphSettings, c);
  expect(g.backgroundColor).toBe(c.bg);
  expect(g.xAxis.color).toBe(c.fg);
  expect(g.legend.textColor).toBe(c.fg);
  expect(g.majorGrid.xColor).toBe(c.dim);
  expect(themeGraphSettings(builtinGraphPresets.Winter, c).backgroundColor).toBe("#72b7f7");
});
