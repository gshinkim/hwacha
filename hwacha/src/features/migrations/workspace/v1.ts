/**
 * First saved versions of the workspace slices. Before these existed the state lived only in memory, so a project
 * without a slice's store entry migrates to that slice's empty value (see `features/savedData.ts`).
 */
import type { Dataset } from "@/globals/overlays";
import type { VariableSliderState } from "@/globals/slider";
import type { DatasetEntry } from "@/nitro/calibration/state";
import type {
  CalibrationProblem,
  CalibrationRun,
} from "@/nitro/calibration/types";
import type { Report as ValidationReport } from "@/nitro/validation/logic";
import type { Report as PathwayReport } from "@/nitro/pathway/logic";

/** Imported data with its mapping and transforms, the fit setup, and every finished fit (trajectories included). */
export interface CalibrationDataV1 {
  versionTag: 1;
  datasets: DatasetEntry[];
  problem: CalibrationProblem;
  runs: CalibrationRun[];
  selectedRun: number | null;
}

export interface ValidationDataV1 {
  versionTag: 1;
  reports: ValidationReport[];
}

/** The unapplied pathway edit. Node positions of applied edits live in the model text (`@layout`). */
export interface PathwayDataV1 {
  versionTag: 1;
  pending: {
    antimony: string;
    validation: PathwayReport | null;
    source: "edit" | "ai";
  } | null;
}

/** CSV datasets overlaid on the plot. */
export interface OverlaysDataV1 {
  versionTag: 1;
  datasets: Dataset[];
}

export interface SlidersDataV1 {
  versionTag: 1;
  states: Record<string, VariableSliderState>;
}

/** The Python editor's unsaved draft. Saved `.py` files are in the project folder on the engine side. */
export interface ScriptsDataV1 {
  versionTag: 1;
  draft: string;
}
