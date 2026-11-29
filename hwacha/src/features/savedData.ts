/**
 * Read `DEVINSTRUCTIONS/MIGRATIONS.md` for how this works/how to add your own migrations.
 */

import defaultModel from "@/assets/default.ant?raw";
import {
  defaultParameterScanOptions,
  defaultTimeCourseParameters,
} from "@/globals/settings";
import { getRandomCssGradient } from "./cssGradients";

import type { MetadataV1 } from "./migrations/metadata/v1";

import type { IridiumDataV1 } from "./migrations/iridium/v1";
import {
  migrateIridiumDataV1V2,
  type IridiumDataV2,
} from "./migrations/iridium/v2_simulationParameters";
import {
  migrateIridiumDataV2V3,
  type IridiumDataV3,
} from "./migrations/iridium/v3_graphPresets";
import {
  migrateIridiumDataV3V4,
  type IridiumDataV4,
} from "./migrations/iridium/v4_steadyState3D";
import {
  migrateIridiumDataV4V5,
  type IridiumDataV5,
} from "./migrations/iridium/v5_plotChoices";

import type { ResultsDataV1 } from "./migrations/results/v1";

import type { GraphSettingsV1 } from "./migrations/graphSettings/v1";
import {
  migrateGraphSettingsV1V2,
  type GraphSettingsV2,
} from "./migrations/graphSettings/v2_steadyState3D";

import type {
  CalibrationDataV1,
  OverlaysDataV1,
  PathwayDataV1,
  ScriptsDataV1,
  SlidersDataV1,
  ValidationDataV1,
} from "./migrations/workspace/v1";
import {
  migrateScriptsDataV1V2,
  migrateValidationDataV1V2,
  migrateValidationDataV2V3,
  type ScriptsDataV2,
  type ValidationDataV2,
  type ValidationDataV3,
} from "./migrations/workspace/v2";
import type { ChatDataV1 } from "./migrations/workspace/chat_v1";

import { defaultGraphSettings } from "@/globals/graphPresets";
import { defaultCalibrationProblem } from "@/nitro/calibration/state";
import { EXAMPLES } from "@/nitro/scripts/logic";

// Should be union of every single version
export type UnknownMetadata = MetadataV1;
export type UnknownIridiumData =
  | IridiumDataV1
  | IridiumDataV2
  | IridiumDataV3
  | IridiumDataV4
  | IridiumDataV5;
export type UnknownResultsData = ResultsDataV1;
export type UnknownGraphSettings = GraphSettingsV1 | GraphSettingsV2;
export type UnknownCalibrationData = CalibrationDataV1;
export type UnknownValidationData =
  | ValidationDataV1
  | ValidationDataV2
  | ValidationDataV3;
export type UnknownPathwayData = PathwayDataV1;
export type UnknownOverlaysData = OverlaysDataV1;
export type UnknownSlidersData = SlidersDataV1;
export type UnknownScriptsData = ScriptsDataV1 | ScriptsDataV2;
export type UnknownChatData = ChatDataV1;

// Keep these up-to-date with the latest versions
export type Metadata = MetadataV1;
export type IridiumData = IridiumDataV5;
export type ResultsData = ResultsDataV1;
export type GraphSettings = GraphSettingsV2;
export type CalibrationData = CalibrationDataV1;
export type ValidationData = ValidationDataV3;
export type PathwayData = PathwayDataV1;
export type OverlaysData = OverlaysDataV1;
export type SlidersData = SlidersDataV1;
export type ScriptsData = ScriptsDataV2;
export type ChatData = ChatDataV1;

// https://www.learningtypescript.com/articles/branded-types
export type ProjectId = string & { __brand: "projectId" };

/**
 * One project as stored: each key is one IndexedDB object store (`features/db.ts`) and one slice of app state
 * (`globals/saving.ts`). The workspace slices are missing in projects saved before they existed.
 */
export interface UnknownProjectData {
  metadata: UnknownMetadata;
  iridium: UnknownIridiumData;
  results: UnknownResultsData;
  code: string;
  calibration?: UnknownCalibrationData;
  validation?: UnknownValidationData;
  pathway?: UnknownPathwayData;
  overlays?: UnknownOverlaysData;
  sliders?: UnknownSlidersData;
  scripts?: UnknownScriptsData;
  chat?: UnknownChatData;
}

export interface ProjectData {
  metadata: Metadata;
  iridium: IridiumData;
  results: ResultsData;
  code: string;
  calibration: CalibrationData;
  validation: ValidationData;
  pathway: PathwayData;
  overlays: OverlaysData;
  sliders: SlidersData;
  scripts: ScriptsData;
  chat: ChatData;
}

/**
 * @param metadata - Metadata of any version.
 * @returns The original metadata migrated to the latest version.
 */
export const migrateMetadata = (metadata: UnknownMetadata): Metadata => {
  switch (metadata.versionTag) {
    case 1:
      return metadata;
  }
};

/**
 * @param iridiumData - Iridium data of any version.
 * @returns The original iridium data migrated to the latest version.
 */
export const migrateIridiumData = (
  iridiumData: UnknownIridiumData,
): IridiumData => {
  switch (iridiumData.versionTag) {
    case 1:
      return migrateIridiumData(migrateIridiumDataV1V2(iridiumData));
    case 2:
      return migrateIridiumData(migrateIridiumDataV2V3(iridiumData));
    case 3:
      return migrateIridiumData(migrateIridiumDataV3V4(iridiumData));
    case 4:
      return migrateIridiumData(migrateIridiumDataV4V5(iridiumData));
    case 5:
      // graph settings are versioned on their own; run them too so stale
      // per-project defaults get refreshed on reopen
      return {
        ...iridiumData,
        graphSettings: migrateGraphSettings(iridiumData.graphSettings),
      };
  }
};

/**
 * @param resultsData - Results data of any version.
 * @returns The original results data migrated to the latest version.
 */
export const migrateResultsData = (
  resultsData: UnknownResultsData,
): ResultsData => {
  switch (resultsData.versionTag) {
    case 1:
      return resultsData;
  }
};

/**
 * @param graphSettings - Graph settings data of any version.
 * @returns The original results data migrated to the latest version.
 */
export const migrateGraphSettings = (
  graphSettings: UnknownGraphSettings,
): GraphSettings => {
  switch (graphSettings.versionTag) {
    case 1:
      return migrateGraphSettings(migrateGraphSettingsV1V2(graphSettings));
    case 2:
      return isUntouchedWebIridiumLook(graphSettings)
        ? {
            ...graphSettings,
            title: defaultGraphSettings.title,
            drawingAreaColor: defaultGraphSettings.drawingAreaColor,
            majorGrid: defaultGraphSettings.majorGrid,
            legend: {
              ...graphSettings.legend,
              isFloating: defaultGraphSettings.legend.isFloating,
              padding: defaultGraphSettings.legend.padding,
              lineLength: defaultGraphSettings.legend.lineLength,
            },
          }
        : graphSettings;
  }
};

/** Old WebIridium defaults (lavender area, long title, no grid, floating legend) the user never edited. */
const isUntouchedWebIridiumLook = (g: GraphSettings) =>
  g.title === "Transition of substances in chemical reaction" &&
  g.drawingAreaColor.toLowerCase() === "#f1e7f4" &&
  !g.majorGrid.enabled.x &&
  !g.majorGrid.enabled.y;

// Workspace slices: a missing one (project saved before it existed) is empty. Add a version case per migration.
export const migrateCalibrationData = (
  data?: UnknownCalibrationData,
): CalibrationData =>
  data ?? {
    versionTag: 1,
    datasets: [],
    problem: defaultCalibrationProblem,
    runs: [],
    selectedRun: null,
  };

export const migrateValidationData = (
  data: UnknownValidationData = { versionTag: 1, reports: [] },
): ValidationData => {
  switch (data.versionTag) {
    case 1:
      return migrateValidationData(migrateValidationDataV1V2(data));
    case 2:
      return migrateValidationData(migrateValidationDataV2V3(data));
    case 3:
      return data;
  }
};

export const migratePathwayData = (data?: UnknownPathwayData): PathwayData =>
  data ?? { versionTag: 1, pending: null };

export const migrateOverlaysData = (
  data?: UnknownOverlaysData,
): OverlaysData => data ?? { versionTag: 1, datasets: [] };

export const migrateSlidersData = (data?: UnknownSlidersData): SlidersData =>
  data ?? { versionTag: 1, states: {} };

/** The draft used to be one localStorage key shared by every project; older projects start from it so it is kept. */
const LEGACY_SCRIPT_DRAFT_KEY = "nitro.script.code";
const legacyScriptDraft = (): string => {
  try {
    const stored = localStorage.getItem(LEGACY_SCRIPT_DRAFT_KEY);
    if (stored !== null) return JSON.parse(stored) as string;
  } catch {
    // unreadable storage: fall back to the example
  }
  return EXAMPLES[0].code;
};

export const migrateScriptsData = (
  data: UnknownScriptsData = { versionTag: 1, draft: legacyScriptDraft() },
): ScriptsData => {
  switch (data.versionTag) {
    case 1:
      return migrateScriptsData(migrateScriptsDataV1V2(data));
    case 2:
      return data;
  }
};

export const migrateChatData = (data?: UnknownChatData): ChatData =>
  data ?? { versionTag: 1, conversations: [], activeId: null, pathway: [] };

export const migrateProjectData = (data: UnknownProjectData): ProjectData => {
  return {
    code: data.code,
    metadata: migrateMetadata(data.metadata),
    iridium: migrateIridiumData(data.iridium),
    results: migrateResultsData(data.results),
    calibration: migrateCalibrationData(data.calibration),
    validation: migrateValidationData(data.validation),
    pathway: migratePathwayData(data.pathway),
    overlays: migrateOverlaysData(data.overlays),
    sliders: migrateSlidersData(data.sliders),
    scripts: migrateScriptsData(data.scripts),
    chat: migrateChatData(data.chat),
  };
};

export const getNewProjectId = (): ProjectId =>
  crypto.randomUUID() as ProjectId;

export const getNewProjectData = (): ProjectData => {
  return {
    code: defaultModel,
    metadata: {
      versionTag: 1,
      name: "Starter Project",
      created: Date.now(),
      updated: Date.now(),
      icon: {
        color: getRandomCssGradient(),
      },
    },
    iridium: {
      versionTag: 5,
      currentGraphPreset: "Custom",
      graphSettings: defaultGraphSettings,
      variableSettings: {},
      timeCourseParameters: defaultTimeCourseParameters,
      parameterScanOptions: defaultParameterScanOptions,
      independentVariable: null,
      palette: "Custom",
    },
    results: {
      versionTag: 1,
      records: [],
    },
    calibration: migrateCalibrationData(),
    validation: migrateValidationData(),
    pathway: migratePathwayData(),
    overlays: migrateOverlaysData(),
    sliders: migrateSlidersData(),
    scripts: migrateScriptsData({ versionTag: 1, draft: EXAMPLES[0].code }),
    chat: migrateChatData(),
  };
};
