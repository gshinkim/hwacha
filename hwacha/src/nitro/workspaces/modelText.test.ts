import { describe, expect, it, vi } from "vitest";
import { createStore } from "jotai";
import { editorContentAtom } from "@/globals/model";
import { editorActionsDispatcherAtom, type EditorActionsDispatcher } from "@/globals/editorActions";
import { setModelTextAtom, undoModelTextAtom } from "./modelText";

// The real load (simulator, debounce) is replaced by: set the text, then a compile that fails on "bad".
vi.mock("@/globals/model", async () => {
  const { atom } = await import("jotai");
  const content = atom("old");
  return {
    editorContentAtom: atom((get) => get(content)),
    updateEditorContentAtom: atom(null, async (_get, set, { content: text, skipDebounce }: { content: string; skipDebounce: boolean }) => {
      set(content, text);
      await new Promise((r) => setTimeout(r, 5));
      if (!skipDebounce) throw new Error("the writer must skip the debounce");
      return text.includes("bad") ? { type: "failure", message: "syntax error" } : { type: "success", oldVariables: [], newVariables: [] };
    }),
  };
});

/** A fake Monaco: an undo stack of whole texts. */
const fakeEditor = (store: ReturnType<typeof createStore>) => {
  const undo: string[] = [];
  const redo: string[] = [];
  let text = store.get(editorContentAtom);
  const d: EditorActionsDispatcher = {
    setText: (t) => { undo.push(text); redo.length = 0; text = t; },
    undo: (isRedo) => {
      const [from, to] = isRedo ? [redo, undo] : [undo, redo];
      const t = from.pop();
      if (t === undefined) return null;
      to.push(text);
      text = t;
      return t;
    },
    select: () => {},
  };
  store.set(editorActionsDispatcherAtom, d);
  return { undo, get text() { return text; } };
};

describe("model text writer", () => {
  it("without an editor: the atom holds the text before the call resolves, and a failed compile is reported", async () => {
    const store = createStore();
    const p = store.set(setModelTextAtom, "S1 = 1");
    expect(store.get(editorContentAtom)).toBe("S1 = 1");
    expect((await p).type).toBe("success");
    expect((await store.set(setModelTextAtom, "bad")).type).toBe("failure");
    expect(await store.set(undoModelTextAtom)).toBeNull(); // no editor, nothing to undo
  });

  it("with an editor: undoable writes are Cmd+Z-able and loaded once; undoable:false skips the undo history", async () => {
    const store = createStore();
    const ed = fakeEditor(store);
    await store.set(setModelTextAtom, "a");
    await store.set(setModelTextAtom, "b");
    expect(ed.undo).toEqual(["old", "a"]);
    expect(ed.text).toBe("b");
    await store.set(setModelTextAtom, "example", { undoable: false });
    expect(ed.undo).toEqual(["old", "a"]); // the editor takes it from the atom, without history
    expect(store.get(editorContentAtom)).toBe("example");

    const u = await store.set(undoModelTextAtom);
    expect(u?.antimony).toBe("a");
    expect(store.get(editorContentAtom)).toBe("a");
    expect((await store.set(undoModelTextAtom, true))?.antimony).toBe("b");
    await store.set(undoModelTextAtom);
    await store.set(undoModelTextAtom);
    expect(await store.set(undoModelTextAtom)).toBeNull();
  });
});
