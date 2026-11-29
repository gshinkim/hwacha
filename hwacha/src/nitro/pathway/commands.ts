/** Pathway workspace commands: stage / apply / discard behind its buttons and the app bridge. They own the pending edit. */
import { atom } from "jotai";
import { nitroCall } from "@/nitro/engine";
import { editorContentAtom } from "@/globals/model";
import { setModelTextAtom } from "@/nitro/workspaces/modelText";
import type { EditResult, Op, Report } from "./logic";

export type Pending = { antimony: string; validation: Report | null; source: "edit" | "ai" };
/** The unapplied edit, shown as a diff in the Pathway tab; nothing reaches the editor until apply. */
export const pathwayPendingAtom = atom<Pending | null>(null);

/** The text edits stack on: the pending edit, else the editor's model. */
export const pathwayBaseAtom = atom((get) => get(pathwayPendingAtom)?.antimony ?? get(editorContentAtom));

/** Run edit ops on the base text and make the result the pending edit (ops stack on an earlier pending edit). */
export const stagePathwayEditAtom = atom(null, async (get, set, { ops, source = "edit" }: { ops: Op[]; source?: Pending["source"] }) => {
  const base = get(pathwayBaseAtom);
  const r = await nitroCall<EditResult>("pathway.edit", { antimony: base, ops }, { model: base });
  set(pathwayPendingAtom, { antimony: r.antimony, validation: r.validation ?? null, source });
  return r;
});

/** Apply to model: write the pending text into the editor (undoable) and clear it. null when nothing is pending. */
export const applyPathwayAtom = atom(null, async (get, set) => {
  const pending = get(pathwayPendingAtom);
  if (!pending) return null;
  const r = await set(setModelTextAtom, pending.antimony);
  set(pathwayPendingAtom, null);
  return r;
});

/** Discard: drop the pending edit; false when there was none. */
export const discardPathwayAtom = atom(null, (get, set) => {
  const had = get(pathwayPendingAtom) !== null;
  set(pathwayPendingAtom, null);
  return had;
});
