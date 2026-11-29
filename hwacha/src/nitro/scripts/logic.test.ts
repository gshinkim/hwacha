import { expect, test } from "vitest";
import { appendCapped, toTimeCourse, type Line } from "./logic";

test("publish table becomes a time course with gaps for null", () => {
  const r = toTimeCourse({ columns: ["time", "S1"], rows: [[0, 10], [1, null]] });
  expect(r.columns[0]).toEqual({ title: "time", values: [0, 1] });
  expect(r.columns[1].values[0]).toBe(10);
  expect(Number.isNaN(r.columns[1].values[1])).toBe(true);
});

test("console keeps the newest lines behind one truncation marker", () => {
  const ln = (i: number): Line => ({ stream: "stdout", text: `${i}\n` });
  let c: Line[] = [];
  for (let i = 0; i < 25; i++) c = appendCapped(c, [ln(i)], 10);
  expect(c).toHaveLength(10);
  expect(c[0].stream).toBe("info");
  expect(c.filter((l) => l.stream === "info")).toHaveLength(1);
  expect(c[9].text).toBe("24\n");
  expect(appendCapped([ln(0)], [ln(1)], 10)).toHaveLength(2);
});
