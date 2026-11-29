import { it, expect, vi, beforeEach } from "vitest";
import { renderWithinWorkspace } from "@/testing-utils/render";
import { getToastHistory, resetToastHistory } from "@/testing-utils/mockToast";
import { nitroCall } from "@/nitro/engine";
import ScriptWorkspace from "./ScriptWorkspace";

vi.mock("monaco-editor", () => ({
  editor: {
    create: () => ({ onDidChangeModelContent() {}, dispose() {}, updateOptions() {}, getValue: () => "", setValue() {} }),
  },
}));
vi.mock("@/nitro/engine", () => ({ nitroCall: vi.fn(() => Promise.reject(new Error("engine offline"))) }));

beforeEach(() => {
  resetToastHistory();
  Element.prototype.scrollTo = () => {}; // jsdom has no scrollTo
});

it("shows one error when a superseded file listing also fails", async () => {
  // the test workspace switches from "no project" to a stub project right after mount: two listings, one live
  await renderWithinWorkspace(<ScriptWorkspace onClose={() => {}} />);
  await new Promise((r) => setTimeout(r, 20));

  expect(vi.mocked(nitroCall).mock.calls.filter(([m]) => m === "script.files").length).toBe(2);
  expect(getToastHistory().filter((t) => t.title === "Could not list project files")).toHaveLength(1);
});
