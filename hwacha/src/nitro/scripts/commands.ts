/**
 * Scripts workspace commands: the one implementation behind its buttons and the app bridge (docs/CONTRACTS.md).
 * They own the workspace state below; components and AppBridge only read it and call these.
 */
import { atom, type Getter } from "jotai";
import { nitroCall } from "@/nitro/engine";
import { editorContentAtom } from "@/globals/model";
import { simulationResultAtom } from "@/globals/simulation";
import { activeProjectFileAtom } from "@/globals/project";
import { setModelTextAtom } from "@/nitro/workspaces/modelText";
import { appendCapped, EXAMPLES, toTimeCourse, type Line, type ScriptResult } from "./logic";

// Module-level so a run, its output and the draft survive closing the workspace.
/** The unsaved draft; saved with the project (globals/saving.ts), so each project has its own. */
export const codeAtom = atom(EXAMPLES[0].code);
/** The name the draft is saved under; saved with the project too. */
export const fileNameAtom = atom("script.py");
export const consoleAtom = atom<Line[]>([]);
export const proposalAtom = atom<string | null>(null);
export const publishedAtom = atom(false);
/** Bumped after a save, delete or run, so an open file list re-reads the folder. */
export const filesChangedAtom = atom(0);
/** The running script's abort; Stop aborts whichever run started it (button or bridge). */
export const runAtom = atom<AbortController | null>(null);

const projectOf = (get: Getter) => String(get(activeProjectFileAtom) ?? "default");
const bump = (n: number) => n + 1;

export interface RunScript {
  code: string;
  name: string;
  /** First console line (the bridge says who asked); default: an empty console. */
  header?: string;
  /** Every output line as it arrives (the bridge streams these to the caller). */
  onLine?: (line: Line) => void;
  /** Aborts like Stop. */
  signal?: AbortSignal;
}

/**
 * Run a script against the editor's model: console, Stop, published table, model proposal, file list.
 * Rejects (after writing the error to the console) when the engine call fails.
 */
export const runScriptAtom = atom(null, async (get, set, { code, name, header, onLine, signal }: RunScript): Promise<ScriptResult> => {
  if (get(runAtom)) throw new Error("A script is already running in the Scripts tab.");
  const ctrl = new AbortController();
  signal?.addEventListener("abort", () => ctrl.abort(), { once: true });
  set(runAtom, ctrl);
  set(consoleAtom, header ? [{ stream: "info", text: header }] : []);
  set(proposalAtom, null);
  set(publishedAtom, false);
  const append = (more: Line[]) => set(consoleAtom, (l) => appendCapped(l, more));
  const t0 = performance.now();
  // Output arrives one message per line; buffer it and flush a few times a second so React keeps up (as RunStep does).
  let buffer: Line[] = [];
  const flush = () => {
    if (buffer.length) {
      const b = buffer;
      buffer = [];
      append(b);
    }
  };
  const timer = setInterval(flush, 200);
  try {
    const r = await nitroCall<ScriptResult>("script.run", { code, project: projectOf(get), name }, {
      model: get(editorContentAtom),
      timeoutMs: 600_000, // the notice promises 600 s; the 60 s default cut off quiet scripts
      signal: ctrl.signal,
      onProgress: (p) => {
        buffer.push(p as Line);
        onLine?.(p as Line);
      },
    });
    flush();
    set(filesChangedAtom, bump); // the run saved the script and may have written output files
    const secs = ((performance.now() - t0) / 1000).toFixed(2);
    append([{ stream: "info", text: `${r.cancelled ? "Stopped" : `Exited with code ${r.exitCode}`} after ${secs} s.\n` }]);
    if (r.publish) {
      set(simulationResultAtom, toTimeCourse(r.publish));
      set(publishedAtom, true);
    }
    if (r.model !== undefined) set(proposalAtom, r.model);
    return r;
  } catch (e) {
    flush();
    append([{ stream: "stderr", text: `${e instanceof Error ? e.message : String(e)}\n` }]);
    throw e;
  } finally {
    clearInterval(timer);
    set(runAtom, null);
  }
});

/** Stop: kills the running script; false when none runs. */
export const stopScriptAtom = atom(null, (get) => {
  const r = get(runAtom);
  r?.abort();
  return Boolean(r);
});

export const saveScriptAtom = atom(null, async (get, set, { name, code }: { name: string; code: string }) => {
  const r = await nitroCall<{ name: string; dir: string }>("script.save", { project: projectOf(get), name, code });
  set(filesChangedAtom, bump);
  return r;
});

/** Permanently delete one file from the project folder. */
export const deleteScriptAtom = atom(null, async (get, set, name: string) => {
  await nitroCall("script.delete", { project: projectOf(get), name });
  set(filesChangedAtom, bump);
});

/** Apply the script's proposed model to the editor; returns the load result, or null when there is no proposal. */
export const applyProposalAtom = atom(null, async (get, set) => {
  const proposal = get(proposalAtom);
  if (proposal === null) return null;
  const r = await set(setModelTextAtom, proposal);
  if (r.type !== "failure") set(proposalAtom, null);
  return r;
});

/** Discard the proposed model; false when there was none. */
export const discardProposalAtom = atom(null, (get, set) => {
  const had = get(proposalAtom) !== null;
  set(proposalAtom, null);
  return had;
});
