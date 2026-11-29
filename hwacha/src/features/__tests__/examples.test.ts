import { it, expect } from "vitest";
import { examples, examplePresets } from "@/features/examples";

it("every preset names an existing example", () => {
  const missing = Object.keys(examplePresets).filter((k) => !(k in examples));
  expect(missing).toEqual([]);
});
