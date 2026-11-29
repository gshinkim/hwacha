/**
 * The one way to replace the model text because of a user or AI action. Resolves once editorContentAtom holds the
 * text and the compile result is known. With the editor mounted, an undoable change is one Cmd+Z-able edit in it;
 * without an editor (or undoable:false) the atom alone is set, and the editor takes the text without undo history.
 * Loads that reset the editor on purpose (opening a project) keep using setModelAtom in globals/model.ts.
 */
import { atom } from "jotai";
import { updateEditorContentAtom } from "@/globals/model";
import { editorActionsDispatcherAtom } from "@/globals/editorActions";

export const setModelTextAtom = atom(null, (get, set, antimony: string, { undoable = true }: { undoable?: boolean } = {}) => {
  const editor = get(editorActionsDispatcherAtom);
  if (undoable && editor) editor.setText(antimony); // the editor does not load it: this call does, once
  return set(updateEditorContentAtom, { content: antimony, skipDebounce: true });
});

/** Cmd+Z / Cmd+Shift+Z in the model editor, then load the result. null when there was nothing to undo (or no editor). */
export const undoModelTextAtom = atom(null, async (get, set, redo: boolean = false) => {
  const text = get(editorActionsDispatcherAtom)?.undo(redo) ?? null;
  return text === null ? null : { antimony: text, result: await set(updateEditorContentAtom, { content: text, skipDebounce: true }) };
});
