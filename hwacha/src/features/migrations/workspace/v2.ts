/**
 * Second versions of two workspace slices: what the user typed or was proposed that v1 kept only in memory.
 */
import type { ScriptsDataV1, ValidationDataV1 } from "./v1";

/** Adds the Data box text. */
export interface ValidationDataV2 extends Omit<ValidationDataV1, "versionTag"> {
  versionTag: 2;
  csv: string;
}

export const migrateValidationDataV1V2 = (data: ValidationDataV1): ValidationDataV2 => ({
  ...data,
  versionTag: 2,
  csv: "",
});

/** Adds the draft's file name and the model change the last run proposed (not yet applied or discarded). */
export interface ScriptsDataV2 extends Omit<ScriptsDataV1, "versionTag"> {
  versionTag: 2;
  fileName: string;
  proposal: string | null;
}

export const migrateScriptsDataV1V2 = (data: ScriptsDataV1): ScriptsDataV2 => ({
  ...data,
  versionTag: 2,
  fileName: "script.py",
  proposal: null,
});

/** Adds the tools the user unticked (stored that way so a tool added to the engine later starts ticked). */
export interface ValidationDataV3 extends Omit<ValidationDataV2, "versionTag"> {
  versionTag: 3;
  unticked: string[];
}

export const migrateValidationDataV2V3 = (data: ValidationDataV2): ValidationDataV3 => ({
  ...data,
  versionTag: 3,
  unticked: [],
});
