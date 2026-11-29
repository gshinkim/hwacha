import { it, expect } from "vitest";
import { rangeAround, recentred, fmt } from "./range";

it("ranges ÷10 … ×10 around the value, negatives too", () => {
  const r = rangeAround(0.35);
  expect(r.min).toBeCloseTo(0.035);
  expect(r.max).toBeCloseTo(3.5);
  expect(rangeAround(-2)).toEqual({ value: -2, min: -20, max: -0.2 });
  expect(rangeAround(0)).toEqual({ value: 0, min: 0, max: 1 });
});

it("re-centres at either end, leaves the middle alone", () => {
  expect(recentred({ value: 3.5, min: 0.035, max: 3.5 })).toEqual(
    rangeAround(3.5),
  );
  expect(recentred({ value: 0.035, min: 0.035, max: 3.5 })).toEqual(
    rangeAround(0.035),
  );
  const mid = { value: 1, min: 0.035, max: 3.5 };
  expect(recentred(mid)).toBe(mid);
  const zero = { value: 0, min: 0, max: 1 };
  expect(recentred(zero)).toBe(zero);
});

it("formats compactly", () => {
  expect(fmt(0.35)).toBe("0.35");
  expect(fmt(1 / 3)).toBe("0.3333");
  expect(fmt(10)).toBe("10");
});
