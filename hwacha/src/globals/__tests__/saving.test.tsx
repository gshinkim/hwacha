import { describe, it, expect, afterEach, vi } from "vitest";
import { createStore, type Atom } from "jotai";
import {
  getMockProject,
  resetMockProjects,
  setMockProject,
} from "@/testing-utils/mockDatabase";
import {
  getNewProjectData,
  type ProjectData,
  type ProjectId,
} from "@/features/savedData";
import {
  _closeCurrentProjectAtom,
  _openProjectAtom,
  metadataAtom,
} from "../project";
import { SLICES, savePartialProjectAtom } from "../saving";
import { updateEditorContentAtom } from "../model";
import { independentVariableAtom, paletteAtom, timeCourseParametersAtom } from "../settings";
import { updateAllHistoryAtom, type HistoryRecord } from "../history";
import { variableSliderStatesAtom } from "../slider";
import { datasetsAtom as overlayDatasetsAtom, type Dataset } from "../overlays";
import {
  datasetsAtom as calibrationDatasetsAtom,
  problemAtom,
  runsAtom,
  selectedRunAtom,
  type DatasetEntry,
} from "@/nitro/calibration/state";
import type { CalibrationRun } from "@/nitro/calibration/types";
import { reportsAtom, untickedToolsAtom, validationCsvAtom } from "@/nitro/validation/ValidationWorkspace";
import type { Report } from "@/nitro/validation/logic";
import { pathwayPendingAtom } from "@/nitro/pathway/PathwayWorkspace";
import {
  codeAtom as scriptDraftAtom,
  fileNameAtom as scriptFileNameAtom,
  proposalAtom as scriptProposalAtom,
} from "@/nitro/scripts/ScriptWorkspace";
import { importDatasetAtom } from "@/nitro/calibration/commands";
import { activeProjectFileAtom } from "../project";
import { currentBottomPanelAtom } from "../layout";
import { chatAtom, openConversationAtom, saveConversationAtom, savePathwayChatAtom, type ChatMessage } from "../chat";

vi.mock("@/nitro/engine", () => ({
  nitroCall: vi.fn(async (type: string, p: { text?: string }) => {
    await Promise.resolve(); // like the engine: always async
    if (type === "calib.parseData") {
      const [head, ...rows] = p.text!.trim().split("\n");
      return { columns: head.split(","), rows: rows.map((r) => r.split(",").map(Number)), layout: "wide", timeColumn: "time", notes: [] };
    }
    if (type === "calib.suggestMapping") return { mappings: [] };
    throw new Error(type);
  }),
}));

afterEach(() => {
  resetMockProjects();
});

const KEYS = Object.keys(SLICES) as (keyof ProjectData)[];
type Store = ReturnType<typeof createStore>;

const projectNamed = (name: string): ProjectData => {
  const data = getNewProjectData();
  data.metadata.name = name;
  return data;
};

/** Every slice as the store holds it; `updated` is zeroed since every save bumps it. */
const snapshot = (store: Store): Record<string, unknown> =>
  Object.fromEntries(
    KEYS.map((k) => {
      const v = store.get(SLICES[k].atom as Atom<unknown>);
      return [k, k === "metadata" ? { ...(v as object), updated: 0 } : v];
    }),
  );

const open = (store: Store, id: string) =>
  store.set(_openProjectAtom, id as ProjectId);
const close = (store: Store) => store.set(_closeCurrentProjectAtom);

const dataset: DatasetEntry = {
  id: "d1",
  filename: "data.csv",
  original: {
    columns: ["time", "S1"],
    rows: [[0, 1]],
    layout: "wide",
    timeColumn: "time",
    notes: [],
  },
  transforms: [{ kind: "scale", detail: "x2" }],
  mapping: [{ column: "S1", target: "S1", confidence: 1, reason: "name" }],
  conditions: {},
};

/** Gives every slice a value that differs from a new project's. */
const editEverySlice = async (store: Store) => {
  store.set(metadataAtom, { ...store.get(metadataAtom), name: "A renamed" });
  store.set(timeCourseParametersAtom, {
    ...store.get(timeCourseParametersAtom),
    endTime: 99,
  });
  await store.set(updateEditorContentAtom, {
    content: getNewProjectData().code + "\n// edited",
    skipDebounce: true,
  });
  store.set(updateAllHistoryAtom, [
    { modelName: "A", code: "", unixTimestampMs: 1 } as HistoryRecord,
  ]);
  store.set(variableSliderStatesAtom, { k1: { value: 2, min: 0, max: 5 } });
  store.set(overlayDatasetsAtom, [{ name: "overlay" } as Dataset]);
  store.set(calibrationDatasetsAtom, [dataset]);
  store.set(problemAtom, { ...store.get(problemAtom), objective: "wlsq" });
  store.set(runsAtom, [{ id: 0, result: { cost: 1 } } as CalibrationRun]);
  store.set(selectedRunAtom, 0);
  store.set(reportsAtom, [{ tool: "structure", verdict: "pass" } as Report]);
  store.set(pathwayPendingAtom, {
    antimony: "S1 -> S2; k*S1",
    validation: null,
    source: "ai",
  });
  store.set(scriptDraftAtom, "print('draft')");
  store.set(scriptFileNameAtom, "fit.py");
  store.set(scriptProposalAtom, "S1 -> S2; k*S1");
  store.set(validationCsvAtom, "time,S1\n0,1");
  store.set(untickedToolsAtom, ["biobit"]);
  store.set(independentVariableAtom, "A"); // a species of the default model, so the reopen keeps it
  store.set(paletteAtom, "BlueRed");
  store.set(saveConversationAtom, { owner: store.get(activeProjectFileAtom), id: "c1", messages: chatTurn });
  store.set(savePathwayChatAtom, { owner: store.get(activeProjectFileAtom), messages: chatTurn });
};

const chatTurn: ChatMessage[] = [
  { id: "u1", role: "user", text: "add degradation of B" },
  { id: "a1", role: "llm", text: "Here is the change.", proposals: [{ kind: "antimony", content: "B -> ; kd*B" }] },
];

describe("project document", () => {
  it("round-trips every slice through close and open, and never shows one project's state in another", async () => {
    await setMockProject("A", projectNamed("A"));
    await setMockProject("B", projectNamed("B"));
    const store = createStore();

    await open(store, "A");
    const fresh = snapshot(store);
    await editEverySlice(store);
    const edited = snapshot(store);
    for (const k of KEYS) {
      expect(edited[k], `test does not change slice ${k}`).not.toEqual(fresh[k]);
    }

    // closed at once: no autosave has run, so closing must write everything
    await close(store);
    expect((await getMockProject("A"))!.calibration.datasets).toEqual([
      dataset,
    ]);

    await open(store, "B");
    const b = snapshot(store);
    for (const k of KEYS) {
      if (k !== "metadata") {
        expect(b[k], `slice ${k} of A shows in B`).toEqual(fresh[k]);
      }
    }
    await close(store);

    await open(store, "A");
    expect(snapshot(store)).toEqual(edited);
  });

  it("a chat turn still streaming at close reopens as stopped with what had arrived, not as still working", async () => {
    await setMockProject("A", projectNamed("A"));
    const store = createStore();
    await open(store, "A");
    store.set(openConversationAtom, "c1");
    const streaming = { id: "a1", role: "llm" as const, text: "Half an ans", pending: true, thinking: false };
    store.set(saveConversationAtom, { owner: "A", id: "c1", messages: [chatTurn[0], streaming] });
    await close(store);
    await open(store, "A");
    const [conv] = store.get(chatAtom).conversations;
    expect(conv.messages[1]).toEqual({ id: "a1", role: "llm", text: "Half an ans", stopped: true });
    expect(store.get(chatAtom).activeId).toBe("c1");
  });

  it("a late chat write from a closed project never lands in the next one", async () => {
    await setMockProject("A", projectNamed("A"));
    await setMockProject("B", projectNamed("B"));
    const store = createStore();
    await open(store, "A");
    await close(store);
    await open(store, "B");
    store.set(saveConversationAtom, { owner: "A", id: "c1", messages: chatTurn }); // A's chat, still streaming
    expect(store.get(chatAtom).conversations).toEqual([]);
  });

  it("calibration data pasted into the Data step is there after close and reopen", async () => {
    await setMockProject("A", projectNamed("A"));
    const store = createStore();
    await open(store, "A");
    // the Data step's Paste…, then File > Close Project before any autosave ran
    await store.set(importDatasetAtom, { filename: "pasted", payload: { text: "time,A\n0,1\n1,0.6\n2,0.4" } });
    await close(store);
    await open(store, "A");
    const [d] = store.get(calibrationDatasetsAtom);
    expect(d.filename).toBe("pasted");
    expect(d.original.rows).toEqual([[0, 1], [1, 0.6], [2, 0.4]]);
  });

  it("a failed open lets go of the project, so the next open works", async () => {
    await setMockProject("A", projectNamed("A"));
    const store = createStore();
    const load = vi.spyOn(SLICES.sliders, "load").mockImplementationOnce(() => {
      throw new Error("bad slice");
    });
    await expect(open(store, "A")).rejects.toThrow("bad slice");
    expect(store.get(activeProjectFileAtom)).toBeNull();
    await open(store, "A"); // used to throw "Another project is already open."
    expect(store.get(activeProjectFileAtom)).toBe("A");
    load.mockRestore();
  });

  it("keeps the Sliders panel through close and reopen", async () => {
    await setMockProject("A", projectNamed("A"));
    const store = createStore();
    await open(store, "A");
    expect(store.get(currentBottomPanelAtom)).toBe("Sliders");
    await close(store);
    await open(store, "A");
    expect(store.get(currentBottomPanelAtom)).toBe("Sliders");
  });

  it("refuses a late write for a project that is no longer open", async () => {
    await setMockProject("A", projectNamed("A"));
    await setMockProject("B", projectNamed("B"));
    const store = createStore();

    await open(store, "A");
    await close(store);
    await open(store, "B");
    const before = (await getMockProject("B"))!.code;

    // what an autosave timer scheduled while A was open does when it fires now
    await expect(
      store.set(savePartialProjectAtom, { code: "stale A" }, "A" as ProjectId),
    ).rejects.toThrow();
    expect((await getMockProject("B"))!.code).toBe(before);
  });
});
