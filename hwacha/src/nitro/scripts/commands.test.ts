import { describe, expect, it, vi } from "vitest";
import { createStore } from "jotai";
import { consoleAtom, filesChangedAtom, proposalAtom, publishedAtom, runAtom, runScriptAtom, stopScriptAtom, discardProposalAtom, deleteScriptAtom } from "./commands";

const h = vi.hoisted(() => ({ calls: [] as { type: string; payload: unknown; signal?: AbortSignal }[] }));

vi.mock("@/nitro/engine", () => ({
  nitroCall: vi.fn((type: string, payload: unknown, o: { signal?: AbortSignal; onProgress?: (p: unknown) => void } = {}) => {
    h.calls.push({ type, payload, signal: o.signal });
    if (type !== "script.run") return Promise.resolve({});
    o.onProgress?.({ stream: "stdout", text: "hi\n" });
    return new Promise((resolve) => {
      const done = (cancelled: boolean) => resolve({ exitCode: cancelled ? -9 : 0, cancelled, model: cancelled ? undefined : "S1 = 2" });
      o.signal?.addEventListener("abort", () => done(true));
      if ((payload as { code: string }).code === "quick") done(false);
    });
  }),
}));

describe("script commands", () => {
  it("run streams lines, records the proposal and refreshes the file list", async () => {
    const store = createStore();
    const lines: string[] = [];
    const r = await store.set(runScriptAtom, { code: "quick", name: "a.py", header: "Running a.py\n", onLine: (l) => lines.push(l.text) });
    expect(r.exitCode).toBe(0);
    expect(lines).toEqual(["hi\n"]);
    expect(store.get(consoleAtom).map((l) => l.text)).toEqual(["Running a.py\n", "hi\n", expect.stringMatching(/^Exited with code 0 after/)]);
    expect(store.get(proposalAtom)).toBe("S1 = 2");
    expect(store.get(publishedAtom)).toBe(false);
    expect(store.get(filesChangedAtom)).toBe(1);
    expect(store.get(runAtom)).toBeNull();
    expect(store.set(discardProposalAtom)).toBe(true);
    expect(store.get(proposalAtom)).toBeNull();
  });

  it("Stop aborts the run whoever started it, and a second run is refused meanwhile", async () => {
    const store = createStore();
    const outer = new AbortController();
    const run = store.set(runScriptAtom, { code: "slow", name: "b.py", signal: outer.signal });
    expect(store.get(runAtom)).not.toBeNull();
    await expect(store.set(runScriptAtom, { code: "quick", name: "c.py" })).rejects.toThrow(/already running/);
    expect(store.set(stopScriptAtom)).toBe(true);
    const r = await run;
    expect(r.cancelled).toBe(true);
    expect(store.get(consoleAtom).at(-1)?.text).toMatch(/^Stopped after/);
    expect(store.get(runAtom)).toBeNull();
    expect(store.set(stopScriptAtom)).toBe(false);
  });

  it("delete calls script.delete for that file and refreshes the list", async () => {
    const store = createStore();
    h.calls.length = 0;
    await store.set(deleteScriptAtom, "a.py");
    expect(h.calls).toEqual([{ type: "script.delete", payload: { project: "default", name: "a.py" }, signal: undefined }]);
    expect(store.get(filesChangedAtom)).toBe(1);
  });
});
