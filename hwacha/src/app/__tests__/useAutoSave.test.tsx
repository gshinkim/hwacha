import { afterEach, describe, expect, it } from "vitest";
import { render, waitFor } from "@testing-library/react";
import { Provider, createStore } from "jotai";
import useAutoSave from "../useAutoSave";
import { _closeCurrentProjectAtom, _openProjectAtom, activeProjectFileAtom } from "@/globals/project";
import { ToastProvider } from "@/components/Toast";
import { getToastHistory, resetToastHistory } from "@/testing-utils/mockToast";
import { getNewProjectData, type ProjectId } from "@/features/savedData";
import { getMockProject, resetMockProjects, setMockProject, setMockSaveError } from "@/testing-utils/mockDatabase";
import { datasetsAtom } from "@/nitro/calibration/state";
import { saveConversationAtom } from "@/globals/chat";
import type { DatasetEntry } from "@/nitro/calibration/state";

afterEach(() => {
  resetMockProjects();
  resetToastHistory();
});

const AutoSave = () => {
  useAutoSave();
  return null;
};

const entry = { id: "exp1", filename: "pasted", original: { columns: ["time"], rows: [[0]], layout: "wide", timeColumn: "time", notes: [] }, transforms: [], mapping: [], conditions: {} } as DatasetEntry;

/** The page going away must write what the 1 s autosave has not yet: tab hidden, reload (pagehide), Mac app quit. */
describe("flush before the page goes away", () => {
  const setup = async () => {
    await setMockProject("A", getNewProjectData());
    const store = createStore();
    render(
      <Provider store={store}>
        <ToastProvider>
          <AutoSave />
        </ToastProvider>
      </Provider>,
    );
    await store.set(_openProjectAtom, "A" as ProjectId);
    store.set(datasetsAtom, [entry]);
    return store;
  };
  const saved = async () => (await getMockProject("A"))!.calibration.datasets;

  it("on visibilitychange to hidden", async () => {
    await setup();
    Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
    await waitFor(async () => expect(await saved()).toEqual([entry]), { timeout: 500 }); // well inside the debounce
    Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
  });

  it("on pagehide", async () => {
    await setup();
    window.dispatchEvent(new Event("pagehide"));
    await waitFor(async () => expect(await saved()).toEqual([entry]), { timeout: 500 });
  });

  it("through window.hwachaFlush, which the Mac app awaits on quit, AI chat included", async () => {
    const store = await setup();
    const messages = [{ id: "u1", role: "user" as const, text: "why does B pile up?" }];
    store.set(saveConversationAtom, { owner: "A", id: "c1", messages });
    await (window as { hwachaFlush?: () => Promise<void> }).hwachaFlush!();
    expect(await saved()).toEqual([entry]);
    expect((await getMockProject("A"))!.chat.conversations[0].messages).toEqual(messages);
  });
});

describe("a save that fails is never silent", () => {
  const setup = async () => {
    await setMockProject("A", getNewProjectData());
    const store = createStore();
    render(
      <Provider store={store}>
        <ToastProvider>
          <AutoSave />
        </ToastProvider>
      </Provider>,
    );
    await store.set(_openProjectAtom, "A" as ProjectId);
    return store;
  };
  const errors = () => getToastHistory().filter((t) => t.type === "error");

  it("autosave: one toast with the reason, not one per retry; a later success clears it", async () => {
    const store = await setup();
    setMockSaveError(new Error("QuotaExceededError: disk full"));
    store.set(datasetsAtom, [entry]);
    await waitFor(() => expect(errors()).toHaveLength(1), { timeout: 3000 });
    expect(errors()[0].title).toBe("Project could not be saved");
    expect(errors()[0].description).toMatch(/disk full/);

    store.set(datasetsAtom, []); // the next autosave fails the same way
    await new Promise((r) => setTimeout(r, 1500));
    expect(errors()).toHaveLength(1);

    setMockSaveError(null);
    store.set(datasetsAtom, [entry]);
    await waitFor(async () => expect((await getMockProject("A"))!.calibration.datasets).toEqual([entry]), { timeout: 3000 });
    setMockSaveError(new Error("QuotaExceededError: disk full")); // the same failure again after a success is news
    store.set(datasetsAtom, []);
    await waitFor(() => expect(errors()).toHaveLength(2), { timeout: 3000 });
  }, 10_000);

  it("save before close: the project stays open and the user is told why", async () => {
    const store = await setup();
    setMockSaveError(new Error("QuotaExceededError: disk full"));
    store.set(datasetsAtom, [entry]);
    await expect(store.set(_closeCurrentProjectAtom)).rejects.toThrow("disk full");
    expect(store.get(activeProjectFileAtom)).toBe("A");
    expect(store.get(datasetsAtom)).toEqual([entry]);
    await waitFor(() => expect(errors().at(-1)?.title).toBe("Project not closed: it could not be saved"));
    expect(errors().at(-1)?.description).toMatch(/disk full/);
  });
});
