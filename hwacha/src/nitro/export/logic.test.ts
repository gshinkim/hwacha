import { describe, expect, it } from "vitest";
import { appendSimulateBlock } from "./logic";

const tc = { startTime: 0, endTime: 20, numberOfPoints: 200 };

describe("appendSimulateBlock", () => {
  it("appends a metadata comment with the current settings", () => {
    const { content, name } = appendSimulateBlock("A -> B; k*A\n", tc);
    expect(name).toBe("exp1");
    expect(content).toBe(
      "A -> B; k*A\n\n/*\n@simulate exp1: { timestart: 0, timeend: 20, points: 200 }\n*/\n",
    );
  });
  it("picks an unused name", () => {
    const first = appendSimulateBlock("m", tc).content;
    const { content, name } = appendSimulateBlock(first, { ...tc, endTime: 5 });
    expect(name).toBe("exp2");
    expect(content).toContain(
      "@simulate exp2: { timestart: 0, timeend: 5, points: 200 }",
    );
    expect(content.match(/@simulate/g)).toHaveLength(2);
  });
});
