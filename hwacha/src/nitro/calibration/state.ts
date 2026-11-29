/** Calibration workspace state, shared by DataStep / ParamsStep / RunStep / ResultsStep.
 *  datasets, problem, runs and selectedRun are saved with the project (globals/saving.ts); the rest is per session. */
import { atom } from "jotai";
import type { CalibrationProblem, CalibrationRun, FitProgress, MappingSuggestion, ParsedData } from "./types";

/** One imported dataset per experiment. `original` is never mutated; `transforms` records every visible change. */
export interface DatasetEntry {
  id: string;
  filename: string;
  original: ParsedData;
  transforms: { kind: string; detail: string }[];
  mapping: MappingSuggestion[];
  conditions: Record<string, number>;
}

export const datasetsAtom = atom<DatasetEntry[]>([]);

export const defaultCalibrationProblem: CalibrationProblem = {
  experiments: [],
  parameters: [],
  objective: "sse",
  method: "multistart",
  options: { starts: 20, sampler: "lhs", seed: 0, maxiter: null, local: "trf" },
};

export const problemAtom = atom<CalibrationProblem>(defaultCalibrationProblem);

export const progressAtom = atom<FitProgress[]>([]);
/** Run log; lives here so failures that land while the Run step is unmounted are still shown on return. */
export const runLogAtom = atom<string[]>([]);
export const runningAtom = atom<AbortController | null>(null);
export const runsAtom = atom<CalibrationRun[]>([]);
export const selectedRunAtom = atom<number | null>(null);
export type CalibStep = "Data" | "Parameters" | "Run" | "Results";
export const stepAtom = atom<CalibStep>("Data");
