import { atom, type Atom } from "jotai";
import { simulatorAtom } from "./simulator";
import { hasActiveProjectAtom } from "./project";

export type LeftPanel = (typeof ALL_LEFT_PANELS)[number];

/** "Results" or the name of a workspace in src/nitro/workspaces/registry.tsx. */
export type RightPanel = string;

export type VeryRightPanel = "Plot Settings" | "Overlays" | "Chat";

export type BottomPanel = "Sliders";

export const ALL_LEFT_PANELS = [
  "Time Course",
  "Steady State",
  "Parameter Scan",
  "History",
  "Examples",
  "Chat",
];

const DEFAULT_LEFT_PANEL: LeftPanel | null = "Time Course"; // Iridium opens on the time-course form

const _currentVeryRightPanelAtom = atom<VeryRightPanel | null>(null);
// used to restore the left panel after its closed by opening the very right panel
const _lastLeftPanelAtom = atom<LeftPanel | null>(DEFAULT_LEFT_PANEL);
const _currentLeftPanelAtom = atom<LeftPanel | null>(DEFAULT_LEFT_PANEL);
const _currentRightPanelAtom = atom<RightPanel | null>(null);

export const currentLeftPanelAtom = atom(
  (get) => {
    const chosen = get(_currentLeftPanelAtom);
    // The user might switch to something like libsbmlsimulator while still on the steady state panel.
    // Since libsbmlsim does not support steady state, have to fall back to the default panel.
    if (chosen && !get(availableLeftPanelsAtom).includes(chosen)) {
      return DEFAULT_LEFT_PANEL;
    } else {
      return chosen;
    }
  },
  (_, set, panel: LeftPanel | null) => {
    set(_lastLeftPanelAtom, panel);
    set(_currentLeftPanelAtom, panel);
  },
);

export const availableLeftPanelsAtom: Atom<LeftPanel[]> = atom((get) => {
  const simulator = get(simulatorAtom);
  const available: LeftPanel[] = ["Time Course"];

  if (simulator.capabilities.canRunSteadyState) {
    available.push("Steady State");
  }

  available.push("Parameter Scan");

  if (get(hasActiveProjectAtom)) {
    available.push("History");
    available.push("Examples");
  }

  available.push("Chat");

  return available;
});

// also want to close the very right panel since it is bound to this one
export const currentRightPanelAtom = atom(
  (get) => get(_currentRightPanelAtom),
  (get, set, panel: RightPanel | null) => {
    if (panel === null && get(currentVeryRightPanelAtom) !== null) {
      set(currentVeryRightPanelAtom, null);
    }
    set(_currentRightPanelAtom, panel);
  },
);

export const currentBottomPanelAtom = atom<BottomPanel | null>("Sliders"); // sliders under the editor, as in Iridium

export const currentVeryRightPanelAtom = atom(
  (get) => get(_currentVeryRightPanelAtom),
  (get, set, panel: VeryRightPanel | null) => {
    if (panel === "Chat" || (panel === null && get(_currentVeryRightPanelAtom) === "Chat")) {
      // the assistant docks beside everything; it never hides the analysis form
    } else if (panel === null) {
      // restore the left panel when closing
      set(_currentLeftPanelAtom, get(_lastLeftPanelAtom));
    } else {
      // close the left panel if it's visible to conserve space
      set(_currentLeftPanelAtom, null);
    }

    set(_currentVeryRightPanelAtom, panel);
  },
);
