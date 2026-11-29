import { expect, test } from "vitest";
import { pickLegendCorner } from "../generatePlotParameters";

test("legend moves to the emptier top corner", () => {
  const rising: [number, number][] = [[0, 0], [5, 5], [9, 9], [10, 10]];
  const falling: [number, number][] = [[0, 10], [1, 9], [5, 5], [10, 0]];
  expect(pickLegendCorner([rising], [0, 10], [0, 10])).toBe("left");
  expect(pickLegendCorner([falling], [0, 10], [0, 10])).toBe("right");
  expect(pickLegendCorner([], [0, 10], [0, 10])).toBe("right");
});
