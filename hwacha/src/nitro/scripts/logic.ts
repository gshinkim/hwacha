import type { TimeCourseResult } from "@/features/simulation/Simulator";

export interface ScriptResult {
  exitCode: number | null;
  cancelled: boolean;
  publish?: { columns: string[]; rows: (number | null)[][] };
  model?: string;
}

export type Line = { stream: "stdout" | "stderr" | "info"; text: string };

export const MAX_CONSOLE_LINES = 5000;
const TRUNCATED: Line = { stream: "info", text: "… earlier output truncated\n" };

/** Append to the console, keeping the newest lines; the oldest are replaced by one truncation marker. */
export const appendCapped = (lines: Line[], add: Line[], max = MAX_CONSOLE_LINES): Line[] => {
  const all = lines.concat(add);
  // Slicing from >= 1 always drops index 0, so an old marker never repeats.
  return all.length <= max ? all : [TRUNCATED, ...all.slice(all.length - max + 1)];
};

/** publish() table -\> Results panel time course; first column is the x axis. null (NaN/Inf) stays a gap. */
export const toTimeCourse = ({ columns, rows }: NonNullable<ScriptResult["publish"]>): TimeCourseResult => ({
  type: "timeCourse",
  columns: columns.map((title, i) => ({ title, values: rows.map((r) => r[i] ?? NaN) })),
});

export const EXAMPLES: { name: string; code: string }[] = [
  {
    name: "Simulate and plot",
    code: `# rr is the editor's model (tellurium_nitro RoadRunner); te and np are imported.
res = rr.simulate(0, 50, 201)
print("final state:", dict(zip(res.colnames, res[-1])))
publish(res)  # first column (time) is the x axis in Results
`,
  },
  {
    name: "Parameter scan loop",
    code: `p = rr.getGlobalParameterIds()[0]
species = list(rr.getFloatingSpeciesIds())
base = rr.getValue(p)
rows = []
for v in np.linspace(0.1 * base, 2 * base, 20):
    rr.resetAll()
    rr.setValue(p, v)
    res = rr.simulate(0, 50, 101)
    rows.append([v] + [rr.getValue(f"[{s}]") for s in species])
    print(f"{p} = {v:.4g}")
publish(np.array(rows), columns=[p] + [s + " at t=50" for s in species])
`,
  },
  {
    name: "Steady state + MCA",
    code: `rr.resetAll()
print("steady-state residual:", rr.steadyState())
for s in rr.getFloatingSpeciesIds():
    print(f"  [{s}] = {rr.getValue(f'[{s}]'):.6g}")
print("eigenvalues:", rr.getFullEigenValues())
print("scaled concentration control coefficients:")
print(rr.getScaledConcentrationControlCoefficientMatrix())
print("scaled flux control coefficients:")
print(rr.getScaledFluxControlCoefficientMatrix())
apply_model()  # propose the model with steady-state values; press Apply to use it
`,
  },
];
