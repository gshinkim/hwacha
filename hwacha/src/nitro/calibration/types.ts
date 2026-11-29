/** Calibration problem and result shapes. Mirrors docs/CONTRACTS.md (calib.*). Shared by all calibration UI files. */
export type Scale = "lin" | "log10";
export type Objective = "sse" | "wlsq" | "gauss_nll";
export type Method = "trf" | "lm" | "lbfgsb" | "nelder" | "de" | "dual_annealing" | "multistart" | "hybrid" | "ultra";

export interface ObservableData { expr: string; values: (number | null)[]; sd: (number | null)[] | null }
export interface Experiment { id: string; conditions: Record<string, number>; time: number[]; observables: Record<string, ObservableData> }
export interface FitParameter { id: string; value: number; lower: number; upper: number; scale: Scale; fit: boolean; boundSource: "heuristic" | "user" }
export interface FitOptions { starts: number; sampler: "lhs" | "sobol" | "random"; seed: number; maxiter: number | null; local: "trf" | "lm" | "lbfgsb" | "nelder" }
export interface CalibrationProblem { experiments: Experiment[]; parameters: FitParameter[]; objective: Objective; method: Method; options: FitOptions }

export interface ParsedData { columns: string[]; rows: (number | null)[][]; layout: "wide" | "long"; timeColumn: string | null; notes: string[] }
export interface MappingSuggestion { column: string; target: string | null; confidence: number; reason: string }
export interface FitProgress { iter: number; best: number; evals: number; start?: number }
export interface FitResult {
  status: "converged" | "maxiter" | "failed" | "cancelled";
  message: string;
  parameters: { id: string; estimate: number; ci95: [number, number] | null; atBound: boolean }[];
  cost: number; rmse: number; aic: number; bic: number;
  nEvals: number; nFailures: number; runtimeSec: number; conditionNumber: number | null;
  starts: { cost: number | null; status: string }[];
  trajectories: Record<string, Record<string, number[]>>;
  residuals: Record<string, Record<string, (number | null)[]>>;
  antimony: string;
}
export interface CalibrationRun { id: number; problem: CalibrationProblem; result: FitResult }
