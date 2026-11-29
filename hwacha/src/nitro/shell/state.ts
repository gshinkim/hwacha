import { atom } from "jotai";

/** Selected tab in the right-hand pane: a results tab ("Plotting", "Text View", "3D", "Steady State")
 *  or a workspace name from nitro/workspaces/registry.tsx. */
export const rightTabAtom = atom<string>("Plotting");

/** AI chat: hidden by default (desktop Iridium has none; the toolbar robot button opens it), docked under the editor or beside the results. */
export const chatOpenAtom = atom<boolean>(false);
export const chatDockAtom = atom<"bottom" | "side">("bottom");

/** Project tabs above the editor: "Model" (the Antimony source) or a workspace tab label (Pathway, Calibrate, ...). */
export const projectTabAtom = atom<string>("Model");
