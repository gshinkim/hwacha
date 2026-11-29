import { describe, expect, it, vi } from "vitest";
import { createStore } from "jotai";
import { activeProjectFileAtom } from "@/globals/project";
import type { ProjectId } from "@/features/savedData";
import { reportsAtom, runValidationAtom, stopValidationAtom, validationErrorAtom, validationProgressAtom } from "./commands";

const report = { tool: "structure", verdict: "pass", summary: "ok", findings: [], limitations: [], runtimeSec: 0 };
const h = vi.hoisted(() => ({ release: null as null | (() => void) }));

vi.mock("@/nitro/engine", () => ({
  nitroCall: vi.fn((_t: string, _p: unknown, o: { signal?: AbortSignal; onProgress?: (p: unknown) => void }) => {
    o.onProgress?.({ tool: "structure", done: 0, total: 1 });
    return new Promise((resolve) => {
      h.release = () => resolve({ reports: [report] });
      o.signal?.addEventListener("abort", () => resolve({ reports: [report], cancelled: true }));
    });
  }),
}));

const started = (store: ReturnType<typeof createStore>) => {
  store.set(activeProjectFileAtom, "p1" as ProjectId);
  return store.set(runValidationAtom, { tools: ["structure"], data: null });
};

describe("validation commands", () => {
  it("shows progress while running and stores the reports", async () => {
    const store = createStore();
    const run = started(store);
    expect(store.get(validationProgressAtom)).toBe("Running structure (1/1)");
    await expect(store.set(runValidationAtom, { tools: [], data: null })).rejects.toThrow(/already running/);
    h.release!();
    expect((await run).stored).toBe(true);
    expect(store.get(reportsAtom)).toEqual([report]);
    expect(store.get(validationProgressAtom)).toBeNull();
  });

  it("Stop keeps the partial reports and says so", async () => {
    const store = createStore();
    const run = started(store);
    expect(store.set(stopValidationAtom)).toBe(true);
    expect((await run).cancelled).toBe(true);
    expect(store.get(validationErrorAtom)).toMatch(/Cancelled/);
  });

  it("a run whose project was switched stores nothing in the next project", async () => {
    const store = createStore();
    const run = started(store);
    store.set(activeProjectFileAtom, "p2" as ProjectId);
    h.release!();
    expect((await run).stored).toBe(false);
    expect(store.get(reportsAtom)).toEqual([]);
    expect(store.get(validationErrorAtom)).toBeNull();
  });
});
