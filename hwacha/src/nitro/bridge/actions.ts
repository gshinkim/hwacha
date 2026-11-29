/** Pure part of the app bridge (docs/CONTRACTS.md, "App bridge"): argument checks, row capping, dispatch. */
import catalogue from "../../../../server/app_actions.json";
import type { Method, Objective } from "@/nitro/calibration/types";
import type { PresetName } from "@/nitro/calibration/RunStep";

/** The static action catalogue (server/app_actions.json): server/mcp_server.py builds the app_* tools from it. */
export const CATALOGUE = catalogue;
const enumOf = <T extends string = string>(name: keyof typeof catalogue.defs) => (catalogue.defs[name] as { enum: string[] }).enum as T[];
/** Allowed values the bridge checks, the same lists the MCP tool schemas advertise. */
export const ENUMS = {
  projectTabs: enumOf("projectTabs"),
  resultsTabs: enumOf("resultsTabs"),
  methods: enumOf<Method>("methods"),
  objectives: enumOf<Objective>("objectives"),
  presets: enumOf<PresetName>("presets"),
  simModes: enumOf<"timeCourse" | "steadyState">("simModes"),
  exportKinds: enumOf<"sbml" | "antimony" | "python" | "sedml" | "omex" | "csv">("exportKinds"),
};
export const EXPORT_EXT: Record<(typeof ENUMS.exportKinds)[number], string> = { sbml: "xml", python: "py", sedml: "sedml", omex: "omex", antimony: "ant", csv: "csv" };

export type Args = Record<string, unknown>;
export type Handler = (args: Args, progress: (p: Record<string, unknown>) => void, signal: AbortSignal) => Promise<unknown>;
export type BridgeReply = { ok: true; result: unknown } | { ok: false; error: string };

/** Thrown for anything the caller got wrong; its message goes back to the AI as is. */
export class BridgeError extends Error {}

const fail = (msg: string): never => {
  throw new BridgeError(msg);
};

export const MAX_ROWS = 2000;

/** Argument readers: `undefined` when absent and optional, a BridgeError naming the argument when wrong. */
export const arg = {
  str(a: Args, k: string, required = false): string | undefined {
    const v = a[k];
    if (v === undefined || v === null) return required ? fail(`Missing argument "${k}" (text).`) : undefined;
    if (typeof v !== "string") return fail(`Argument "${k}" must be text.`);
    if (required && !v.trim()) fail(`Argument "${k}" must not be empty.`);
    return v;
  },
  num(a: Args, k: string, required = false): number | undefined {
    const v = a[k];
    if (v === undefined || v === null) return required ? fail(`Missing argument "${k}" (number).`) : undefined;
    if (typeof v !== "number" || !Number.isFinite(v)) return fail(`Argument "${k}" must be a finite number.`);
    return v;
  },
  int(a: Args, k: string, min: number, required = false): number | undefined {
    const v = arg.num(a, k, required);
    if (v !== undefined && (!Number.isInteger(v) || v < min)) fail(`Argument "${k}" must be a whole number >= ${min}.`);
    return v;
  },
  bool(a: Args, k: string): boolean | undefined {
    const v = a[k];
    if (v === undefined || v === null) return undefined;
    if (typeof v !== "boolean") fail(`Argument "${k}" must be true or false.`);
    return v as boolean;
  },
  oneOf<T extends string>(a: Args, k: string, options: readonly T[], required = false): T | undefined {
    const v = arg.str(a, k, required);
    if (v !== undefined && !options.includes(v as T)) fail(`Argument "${k}" must be one of: ${options.join(", ")}.`);
    return v as T | undefined;
  },
};

/** Irreversible removals (projects.delete, scripts.delete, calibrate.data remove): refuse unless the caller passed confirm:true. */
export const deleteArgs = (a: Args, key = "id", what = "this project") => {
  const id = arg.str(a, key, true)!;
  if (a.confirm !== true) fail(`Refusing to delete: pass confirm:true to delete ${what}. It cannot be undone.`);
  return id;
};

/** Evenly spaced rows (first and last kept) so a reply stays small; says how many there were. */
export const capRows = <T>(rows: T[], max = MAX_ROWS): { rows: T[]; downsampled?: string } => {
  if (rows.length <= max) return { rows };
  const out: T[] = [];
  for (let i = 0; i < max; i++) out.push(rows[Math.round((i * (rows.length - 1)) / (max - 1))]);
  return { rows: out, downsampled: `${rows.length} rows downsampled to ${max} evenly spaced rows` };
};

/** Run one pushed action. Unknown actions and every thrown error become `{ok:false, error}`. */
export const dispatch = async (
  handlers: Record<string, Handler>,
  action: string,
  args: unknown,
  progress: (p: Record<string, unknown>) => void = () => {},
  signal: AbortSignal = new AbortController().signal,
): Promise<BridgeReply> => {
  const h = Object.hasOwn(handlers, action) ? handlers[action] : undefined;
  if (!h) return { ok: false, error: `Unknown action "${action}". Known: ${Object.keys(handlers).join(", ")}.` };
  if (args !== undefined && (typeof args !== "object" || args === null || Array.isArray(args)))
    return { ok: false, error: "args must be an object." };
  if (signal.aborted) return { ok: false, error: `${action} was cancelled before it started.` };
  try {
    return { ok: true, result: (await h((args ?? {}) as Args, progress, signal)) ?? {} };
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : String(e) };
  }
};
