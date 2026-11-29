import { describe, expect, it } from "vitest";
import { diffStats, lineDiff, pickDefault, resolveProviders, type Provider } from "./logic";

const p = (id: Provider["id"], available: boolean): Provider => ({ id, name: id, available, detail: "" });

describe("ai logic", () => {
  it("key providers need their own key", () => {
    const list = [p("anthropic-key", true), p("openai-key", true), p("codex", false)];
    const r = resolveProviders(list, { anthropic: "sk-a" });
    expect(r.map((x) => x.available)).toEqual([true, false, false]);
  });

  it("default: server choice, else contract order, else first", () => {
    expect(pickDefault([p("claude-code", true), p("codex", true)], "claude-code")).toBe("claude-code");
    expect(pickDefault([p("claude-code", false), p("codex", true)], "claude-code")).toBe("codex");
    expect(pickDefault([p("local", true), p("openai-key", true)], null)).toBe("openai-key");
    expect(pickDefault([p("claude-code", false)], null)).toBe("claude-code");
    expect(pickDefault([], null)).toBeNull();
  });

  it("line diff", () => {
    const d = lineDiff("a\nb\nc\n", "a\nB\nc\nd\n");
    expect(d).toEqual([
      { op: " ", text: "a" },
      { op: "-", text: "b" },
      { op: "+", text: "B" },
      { op: " ", text: "c" },
      { op: "+", text: "d" },
    ]);
    expect(diffStats(d)).toEqual({ added: 2, removed: 1 });
    expect(lineDiff("x", "x")).toEqual([{ op: " ", text: "x" }]);
  });
});
