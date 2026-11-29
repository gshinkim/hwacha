import { describe, expect, it, vi } from "vitest";
import { createStore } from "jotai";
import { discardPathwayAtom, pathwayBaseAtom, pathwayPendingAtom, stagePathwayEditAtom } from "./commands";

const seen: string[] = [];
vi.mock("@/nitro/engine", () => ({
  nitroCall: vi.fn((_t: string, p: { antimony: string; ops: { id: string }[] }) => {
    seen.push(p.antimony);
    return Promise.resolve({ antimony: `${p.antimony}\n${p.ops.map((o) => o.id).join(",")}`, diff: [], validation: null });
  }),
}));

describe("pathway commands", () => {
  it("edits stack on the pending edit; discard drops it and the base is the model again", async () => {
    const store = createStore();
    const model = store.get(pathwayBaseAtom);
    await store.set(stagePathwayEditAtom, { ops: [{ op: "addSpecies", id: "A" }] });
    await store.set(stagePathwayEditAtom, { ops: [{ op: "removeSpecies", id: "B" }], source: "ai" });
    expect(seen).toEqual([model, `${model}\nA`]);
    expect(store.get(pathwayPendingAtom)).toMatchObject({ antimony: `${model}\nA\nB`, source: "ai" });
    expect(store.set(discardPathwayAtom)).toBe(true);
    expect(store.get(pathwayPendingAtom)).toBeNull();
    expect(store.get(pathwayBaseAtom)).toBe(model);
    expect(store.set(discardPathwayAtom)).toBe(false);
  });
});
