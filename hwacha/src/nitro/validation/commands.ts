/** Validate workspace commands: the one run / stop behind its buttons and the app bridge. They own the state below. */
import { atom } from "jotai";
import { nitroCall } from "@/nitro/engine";
import { editorContentAtom } from "@/globals/model";
import { activeProjectFileAtom } from "@/globals/project";
import type { Report, ValData } from "./logic";

// Module-level so a run, its progress and its reports survive closing or switching the workspace.
export const reportsAtom = atom<Report[]>([]);
/** The Data box text; saved with the project (globals/saving.ts) like the reports. */
export const validationCsvAtom = atom("");
/** Tool ids the user unticked; every other tool is ticked. Saved with the project. */
export const untickedToolsAtom = atom<string[]>([]);
export const validationErrorAtom = atom<string | null>(null);
/** "Running tool (2/7)" while a run is in flight, else null. */
export const validationProgressAtom = atom<string | null>(null);
export const validationAbortAtom = atom<AbortController | null>(null);

export interface ValidationRun {
  tools: string[];
  data: ValData | null;
  /** Per-tool options keyed by tool id, e.g. biobit takes target (the series to forecast). */
  options?: Record<string, Record<string, unknown>>;
  signal?: AbortSignal;
  onProgress?: (p: Record<string, unknown>) => void;
}

/**
 * Run validation tools on the editor's model and show the reports. A run whose project was closed or switched
 * meanwhile stores nothing (stored:false), so its reports never land in the next project.
 */
export const runValidationAtom = atom(null, async (get, set, { tools, data, options, signal, onProgress }: ValidationRun) => {
  if (get(validationAbortAtom)) throw new Error("Validation is already running in the Validate tab.");
  const project = get(activeProjectFileAtom);
  const ctl = new AbortController();
  signal?.addEventListener("abort", () => ctl.abort(), { once: true });
  set(validationAbortAtom, ctl);
  set(validationErrorAtom, null);
  set(validationProgressAtom, "Starting…");
  const same = () => get(activeProjectFileAtom) === project;
  try {
    const r = await nitroCall<{ reports: Report[]; cancelled?: boolean }>("val.runAll", { tools, data, options }, {
      model: get(editorContentAtom),
      signal: ctl.signal,
      onProgress: (p) => {
        const { tool, done, total } = p as { tool?: string; done: number; total: number };
        if (same()) set(validationProgressAtom, tool ? `Running ${tool} (${done + 1}/${total})` : `${done}/${total} done`);
        onProgress?.(p as Record<string, unknown>);
      },
    });
    if (!same()) return { ...r, stored: false };
    set(reportsAtom, r.reports);
    if (r.cancelled) set(validationErrorAtom, "Cancelled: showing the tools that finished.");
    return { ...r, stored: true };
  } catch (e) {
    if (same()) set(validationErrorAtom, (e as Error).message);
    throw e;
  } finally {
    set(validationProgressAtom, null);
    set(validationAbortAtom, null);
  }
});

/** Cancel: stops after the current tool; false when nothing runs. */
export const stopValidationAtom = atom(null, (get) => {
  const c = get(validationAbortAtom);
  c?.abort();
  return Boolean(c);
});
