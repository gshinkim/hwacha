import { describe, expect, it, vi } from "vitest";
import { createStore } from "jotai";
import { copySlidersToModelAtom, resetSlidersAndSimulateAtom, setSliderValuesAndSimulateAtom, variableSliderStatesAtom } from "../slider";
import { editorActionsDispatcherAtom } from "../editorActions";
import { editorContentAtom } from "../model";

const h = vi.hoisted(() => ({ sims: 0 }));
vi.mock("@/globals/simulation", async () => {
  const { atom: a } = await import("jotai");
  const sim = a(null, () => (h.sims++, Promise.resolve({ type: "success" })));
  return { computeSteadyStateAtom: sim, runParameterScanAtom: sim, simulateTimeCourseAtom: sim, simulationResultAtom: a(null) };
});
vi.mock("@/globals/model", async () => {
  const { atom: a } = await import("jotai");
  const content = a("S1 = 0");
  return {
    variablesMapAtom: a(new Map([["k1", { name: "k1", type: "settable", defaultValue: 1 }], ["S1", { name: "S1", type: "settable", defaultValue: 0 }]])),
    editorContentAtom: a((get) => get(content)),
    updateEditorContentAtom: a(null, (_g, set, { content: t }: { content: string }) => (set(content, t), Promise.resolve({ type: "success" }))),
  };
});

describe("slider commands", () => {
  it("set re-centres a value outside its track, reset drops overrides, each re-simulates once", async () => {
    const store = createStore();
    expect(await store.set(setSliderValuesAndSimulateAtom, { k1: 5, nope: 1 })).toEqual({ type: "success" });
    expect(store.get(variableSliderStatesAtom)).toEqual({ k1: { value: 5, min: 0.1, max: 10 } }); // inside ÷10…×10 of 1
    await store.set(setSliderValuesAndSimulateAtom, { k1: 500, S1: 2 });
    expect(store.get(variableSliderStatesAtom).k1).toEqual({ value: 500, min: 50, max: 5000 });
    await store.set(resetSlidersAndSimulateAtom, ["k1"]);
    expect(Object.keys(store.get(variableSliderStatesAtom))).toEqual(["S1"]);
    await store.set(resetSlidersAndSimulateAtom);
    expect(store.get(variableSliderStatesAtom)).toEqual({});
    expect(h.sims).toBe(4);
  });

  it("copy to model is one undoable edit, writes only moved sliders, and nothing when none moved", async () => {
    const store = createStore();
    const edits: string[] = [];
    const selected: number[][] = [];
    store.set(editorActionsDispatcherAtom, { setText: (t) => void edits.push(t), undo: () => null, select: (l, c) => void selected.push([l, c]) });
    expect(await store.set(copySlidersToModelAtom)).toBeNull();
    expect(edits).toEqual([]);
    store.set(variableSliderStatesAtom, { k1: { value: 2, min: 0, max: 3 }, gone: { value: 1, min: 0, max: 2 } });
    const r = await store.set(copySlidersToModelAtom);
    expect(r).toMatchObject({ preset: { k1: 2 }, result: { type: "success" } });
    expect(edits).toHaveLength(1); // through the editor's undo stack
    expect(edits[0]).toMatch(/k1 = 2/);
    expect(store.get(editorContentAtom)).toBe(edits[0]); // and in the model before the call resolved
    expect(selected).toHaveLength(1);
  });
});
