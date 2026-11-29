/**
 * EditorActionsDispatcher is an object that should be instantiated by whatever component creates the Monaco component (EditorPanel).
 * It provides actions you can call to manipulate the code/Monaco instance.
 */

import { atom } from "jotai";

/**
 * Only nitro/workspaces/modelText.ts calls setText and undo: they change the editor without loading the model, and
 * the writer then loads it once and returns the result.
 */
export interface EditorActionsDispatcher {
  /** Replace the whole text as one undoable edit (Cmd+Z restores the previous model). Does not load it. */
  setText: (text: string) => void;
  /** Cmd+Z (or Cmd+Shift+Z with redo): the text after it, or null when there was nothing to undo or redo. Does not load it. */
  undo: (redo?: boolean) => string | null;
  /** Focus the editor and select from (line, column), 1-based, to the end of that line, centred. */
  select: (line: number, column: number) => void;
}

export const editorActionsDispatcherAtom = atom<EditorActionsDispatcher | null>(
  null,
);
