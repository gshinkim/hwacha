/**
 * The project document: every piece of per-project state, as a list of slices. Each slice is one key of ProjectData
 * (one IndexedDB store, typed and migrated in features/savedData.ts) and says how to read itself from the store
 * (`atom`, which autosave watches) and write itself back (`load`). Save, autosave and open each loop over SLICES,
 * so a slice is declared once and cannot be saved without being restored.
 */
import { atom, type Atom, type Setter } from "jotai";
import {
  incrementDbChangeIdAtom,
  activeProjectFileAtom,
  metadataAtom,
} from "./project";
import { editorContentAtom, setModelAtom, variableSettingssAtom } from "./model";
import type { ProjectData, ProjectId } from "@/features/savedData";
import {
  currentPresetAtom,
  projectGraphSettingsAtom,
  updateCurrentPresetAtom,
} from "./graphPresets";
import {
  independentVariableAtom,
  paletteAtom,
  parameterScanOptionsAtom,
  timeCourseParametersAtom,
} from "./settings";
import { historyAtom, updateAllHistoryAtom } from "./history";
import { saveProjectRaw } from "@/features/db";
import { projectChatAtom } from "./chat";
import { errorToDisplayString } from "@/features/formatUtils";
import { datasetsAtom as overlayDatasetsAtom } from "./overlays";
import { variableSliderStatesAtom } from "./slider";
import {
  datasetsAtom as calibrationDatasetsAtom,
  problemAtom,
  progressAtom,
  runLogAtom,
  runsAtom,
  selectedRunAtom,
} from "@/nitro/calibration/state";
import {
  reportsAtom,
  untickedToolsAtom,
  validationCsvAtom,
} from "@/nitro/validation/ValidationWorkspace";
import { pathwayPendingAtom } from "@/nitro/pathway/PathwayWorkspace";
import {
  codeAtom as scriptDraftAtom,
  fileNameAtom as scriptFileNameAtom,
  proposalAtom as scriptProposalAtom,
} from "@/nitro/scripts/ScriptWorkspace";

const _isSavingAtom = atom(0);

/**
 * Why the open project could not be saved, until a later save succeeds; useAutoSave shows each new value as one
 * error toast. A repeat of the same autosave failure keeps the same value, so it is not shown again on every retry.
 * `closing`: the save before a close failed, so the project was left open (always a new value, always shown).
 */
export const saveErrorAtom = atom<{ reason: string; closing?: true } | null>(
  null,
);
export const isSavingAtom = atom((get) => get(_isSavingAtom) > 0);

interface Slice<K extends keyof ProjectData> {
  atom: Atom<ProjectData[K]>;
  /** `doc` is the whole document being opened, for a slice that needs a neighbour's value. */
  load: (
    set: Setter,
    value: ProjectData[K],
    doc: ProjectData,
  ) => void | Promise<void>;
}

/** Opened in this order: iridium before code (the model load reads the scan options and variable settings),
 *  sliders after code (the model load drops slider states of the previous model), metadata last. */
export const SLICES: { [K in keyof ProjectData]: Slice<K> } = {
  iridium: {
    atom: atom((get) => ({
      versionTag: 5 as const,
      currentGraphPreset: get(currentPresetAtom),
      graphSettings: get(projectGraphSettingsAtom),
      variableSettings: get(variableSettingssAtom),
      timeCourseParameters: get(timeCourseParametersAtom),
      parameterScanOptions: get(parameterScanOptionsAtom),
      independentVariable: get(independentVariableAtom),
      palette: get(paletteAtom),
    })),
    load: (set, iridium) => {
      // before code: the model load keeps this X axis if the model has it, else falls back to time
      set(independentVariableAtom, iridium.independentVariable);
      set(paletteAtom, iridium.palette);
      set(timeCourseParametersAtom, iridium.timeCourseParameters);
      set(parameterScanOptionsAtom, iridium.parameterScanOptions);
      set(updateCurrentPresetAtom, iridium.currentGraphPreset);
      set(projectGraphSettingsAtom, iridium.graphSettings);
    },
  },
  code: {
    atom: atom((get) => get(editorContentAtom)),
    load: async (set, code, doc) => {
      await set(setModelAtom, {
        name: doc.metadata.name,
        content: code,
        variableSettingss: doc.iridium.variableSettings,
      });
    },
  },
  results: {
    atom: atom((get) => ({ versionTag: 1 as const, records: get(historyAtom) })),
    load: (set, results) => set(updateAllHistoryAtom, results.records),
  },
  sliders: {
    atom: atom((get) => ({
      versionTag: 1 as const,
      states: get(variableSliderStatesAtom),
    })),
    load: (set, sliders) => set(variableSliderStatesAtom, sliders.states),
  },
  overlays: {
    atom: atom((get) => ({
      versionTag: 1 as const,
      datasets: get(overlayDatasetsAtom),
    })),
    load: (set, overlays) => set(overlayDatasetsAtom, overlays.datasets),
  },
  // Stores every finished run in full (trajectories and residuals too) so Results can plot a reopened fit. It is
  // its own store, so it is rewritten only when calibration state changes, never on a slider or plot edit.
  // ponytail: no cap on runs; drop old runs' trajectories here if projects with many big fits get slow to save.
  calibration: {
    atom: atom((get) => ({
      versionTag: 1 as const,
      datasets: get(calibrationDatasetsAtom),
      problem: get(problemAtom),
      runs: get(runsAtom),
      selectedRun: get(selectedRunAtom),
    })),
    load: (set, calibration) => {
      set(calibrationDatasetsAtom, calibration.datasets);
      set(problemAtom, calibration.problem);
      set(runsAtom, calibration.runs);
      set(selectedRunAtom, calibration.selectedRun);
      // the live fit chart and log belong to the run that was going on in the previous project
      set(progressAtom, []);
      set(runLogAtom, []);
    },
  },
  validation: {
    atom: atom((get) => ({
      versionTag: 3 as const,
      reports: get(reportsAtom),
      csv: get(validationCsvAtom),
      unticked: get(untickedToolsAtom),
    })),
    load: (set, validation) => {
      set(reportsAtom, validation.reports);
      set(validationCsvAtom, validation.csv);
      set(untickedToolsAtom, validation.unticked);
    },
  },
  pathway: {
    atom: atom((get) => ({
      versionTag: 1 as const,
      pending: get(pathwayPendingAtom),
    })),
    load: (set, pathway) => set(pathwayPendingAtom, pathway.pending),
  },
  scripts: {
    atom: atom((get) => ({
      versionTag: 2 as const,
      draft: get(scriptDraftAtom),
      fileName: get(scriptFileNameAtom),
      proposal: get(scriptProposalAtom),
    })),
    load: (set, scripts) => {
      set(scriptDraftAtom, scripts.draft);
      set(scriptFileNameAtom, scripts.fileName);
      // a model change proposed by a run in this project; never one from the previous project
      set(scriptProposalAtom, scripts.proposal);
    },
  },
  // Written on every streamed chunk while a reply arrives; the 1 s debounce keeps that to one write a second.
  chat: {
    atom: atom((get) => ({ versionTag: 1 as const, ...get(projectChatAtom) })),
    load: (set, { conversations, activeId, pathway }) =>
      set(projectChatAtom, { conversations, activeId, pathway }),
  },
  metadata: {
    atom: atom((get) => get(metadataAtom)),
    load: (set, metadata) => set(metadataAtom, metadata),
  },
};

const SLICE_KEYS = Object.keys(SLICES) as (keyof ProjectData)[];

/** Puts every slice of `doc` into the store. Every slice is written, so nothing of the previous project is left. */
export const loadProjectDocumentAtom = atom(
  null,
  async (_get, set, doc: ProjectData) => {
    for (const key of SLICE_KEYS) {
      await (SLICES[key] as Slice<typeof key>).load(set, doc[key], doc);
    }
  },
);

/**
 * `id` is the project `data` was read from; it defaults to the active one. Autosave passes the id it captured when
 * it scheduled the write, so a late write can never land in a project opened since.
 */
export const savePartialProjectAtom = atom(
  null,
  async (
    get,
    set,
    data: Partial<ProjectData>,
    id: ProjectId | null = get(activeProjectFileAtom),
    closing = false,
  ) => {
    if (id === null) return;

    set(_isSavingAtom, get(_isSavingAtom) + 1);
    try {
      // a stale write for a project closed since is refused below; that is expected, not a failure to report
      const reportable = id === get(activeProjectFileAtom);
      // make sure to always update the Updated timestamp
      await saveProjectRaw(
        {
          ...data,
          metadata: {
            ...(data.metadata ?? get(metadataAtom)),
            updated: Date.now(),
          },
        },
        id,
      ).catch((e: unknown) => {
        const reason = errorToDisplayString(e);
        if (closing) set(saveErrorAtom, { reason, closing: true });
        else if (reportable && get(saveErrorAtom)?.reason !== reason) {
          set(saveErrorAtom, { reason });
        }
        throw e;
      });
      if (reportable) set(saveErrorAtom, null);
    } finally {
      set(incrementDbChangeIdAtom);
      // add a little delay so it doesn't go too fast
      setTimeout(() => {
        set(_isSavingAtom, get(_isSavingAtom) - 1);
      }, 500);
    }
  },
);

/** `closing`: the write before a close; if it fails the project stays open and the user is told why. */
export const saveFullProjectAtom = atom(null, async (get, set, closing = false) => {
  if (get(activeProjectFileAtom) === null) return;
  const doc = Object.fromEntries(
    SLICE_KEYS.map((key) => [key, get(SLICES[key].atom as Atom<unknown>)]),
  ) as unknown as ProjectData;
  await set(savePartialProjectAtom, doc, undefined, closing);
});
