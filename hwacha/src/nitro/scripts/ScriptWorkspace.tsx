import { useEffect, useRef, useState } from "react";
import { atom, useAtom, useAtomValue, useSetAtom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import * as monaco from "monaco-editor";
import IconButton from "@/components/IconButton";
import buttonStyles from "@/components/Button.module.css";
import tabStyles from "@/components/TabbedPanel.module.css";
import { useToast } from "@/components/Toast";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import { nitroCall } from "@/nitro/engine";
import { editorContentAtom, updateEditorContentAtom } from "@/globals/model";
import { editorFontSizeAtom } from "@/globals/appearance";
import { simulationResultAtom } from "@/globals/simulation";
import { currentRightPanelAtom } from "@/globals/layout";
import { promptDownloadString } from "@/features/download";
import { activeProjectFileAtom } from "@/globals/project";
import FileList, { type FileEntry, type FilePreview } from "./FileList";
import { appendCapped, EXAMPLES, toTimeCourse, type Line, type ScriptResult } from "./logic";
import styles from "./ScriptWorkspace.module.css";

// Module-level so a run, its output and the draft survive closing the workspace.
const codeAtom = atomWithStorage("nitro.script.code", EXAMPLES[0].code);
export const consoleAtom = atom<Line[]>([]);
export const proposalAtom = atom<string | null>(null);
export const publishedAtom = atom(false);
const runAtom = atom<AbortController | null>(null);
const fileNameAtom = atom("script.py");

/** "analysis" -> "analysis.py"; strips path parts so a name can never leave the project folder. */
const asPy = (name: string) => {
  const base = name.trim().split(/[\\/]/).pop()!.replace(/^\.+/, "") || "script";
  return base.endsWith(".py") ? base : `${base}.py`;
};

const ScriptWorkspace = ({ onClose }: { onClose: () => void }) => {
  const [code, setCode] = useAtom(codeAtom);
  const [lines, setLines] = useAtom(consoleAtom);
  const [proposal, setProposal] = useAtom(proposalAtom);
  const [published, setPublished] = useAtom(publishedAtom);
  const [running, setRunning] = useAtom(runAtom);
  const model = useAtomValue(editorContentAtom);
  const fontSize = useAtomValue(editorFontSizeAtom);
  const setResult = useSetAtom(simulationResultAtom);
  const setRightPanel = useSetAtom(currentRightPanelAtom);
  const updateEditorContent = useSetAtom(updateEditorContentAtom);
  const { toast } = useToast();
  const [fileName, setFileName] = useAtom(fileNameAtom);
  const project = String(useAtomValue(activeProjectFileAtom) ?? "default");
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [dir, setDir] = useState("");
  const [preview, setPreview] = useState<FilePreview | null>(null);
  const [saved, setSaved] = useState(true);
  const hostRef = useRef<HTMLDivElement>(null);
  const editorRef = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const consoleRef = useRef<HTMLPreElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!hostRef.current) return;
    const editor = monaco.editor.create(hostRef.current, {
      value: code,
      language: "python",
      automaticLayout: true,
      minimap: { enabled: false },
      padding: { top: 4 },
      fontSize,
    });
    editor.onDidChangeModelContent(() => {
      setCode(editor.getValue());
      setSaved(false);
    });
    editorRef.current = editor;
    return () => editor.dispose();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => editorRef.current?.updateOptions({ fontSize }), [fontSize]);
  useEffect(() => {
    consoleRef.current?.scrollTo(0, consoleRef.current.scrollHeight);
  }, [lines]);

  const setEditorText = (text: string) => editorRef.current?.setValue(text);

  const refresh = async () => {
    try {
      const r = await nitroCall<{ dir: string; files: FileEntry[] }>("script.files", { project });
      setFiles(r.files);
      setDir(r.dir);
    } catch (e) {
      toast({ type: "error", title: "Could not list project files", description: e instanceof Error ? e.message : String(e) });
    }
  };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void refresh(), [project]);

  const saveToProject = async () => {
    const name = asPy(fileName);
    setFileName(name);
    try {
      await nitroCall("script.save", { project, name, code: editorRef.current?.getValue() ?? code });
      setSaved(true);
      await refresh();
    } catch (e) {
      toast({ type: "error", title: "Not saved", description: e instanceof Error ? e.message : String(e) });
    }
  };

  const openFile = async (f: FileEntry) => {
    try {
      const r = await nitroCall<FilePreview>("script.read", { project, name: f.name });
      if (f.kind === "script" && r.text !== undefined) {
        setEditorText(r.text);
        setFileName(f.name);
        setSaved(true);
        setPreview(null);
      } else {
        setPreview(r);
      }
    } catch (e) {
      toast({ type: "error", title: `Could not open ${f.name}`, description: e instanceof Error ? e.message : String(e) });
    }
  };

  const deleteFile = async (f: FileEntry) => {
    await nitroCall("script.delete", { project, name: f.name });
    if (preview?.name === f.name) setPreview(null);
    await refresh();
  };

  const newScript = () => {
    const taken = new Set(files.map((f) => f.name));
    let n = 1;
    while (taken.has(`script${n}.py`)) n++;
    setFileName(`script${n}.py`);
    setEditorText(EXAMPLES[0].code);
    setPreview(null);
  };

  const append = (more: Line[]) => setLines((l) => appendCapped(l, more));

  const run = async () => {
    const ctrl = new AbortController();
    setRunning(ctrl);
    setLines([]);
    setProposal(null);
    setPublished(false);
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
      const name = asPy(fileName);
      setFileName(name);
      const r = await nitroCall<ScriptResult>("script.run", { code: editorRef.current?.getValue() ?? code, project, name }, {
        model,
        signal: ctrl.signal,
        onProgress: (p) => buffer.push(p as Line),
      });
      flush();
      setSaved(true);
      void refresh(); // the run saved the script and may have written output files
      const secs = ((performance.now() - t0) / 1000).toFixed(2);
      const status = r.cancelled ? "Stopped" : `Exited with code ${r.exitCode}`;
      append([{ stream: "info", text: `${status} after ${secs} s.\n` }]);
      if (r.publish) {
        setResult(toTimeCourse(r.publish));
        setPublished(true);
      }
      if (r.model !== undefined) setProposal(r.model);
    } catch (e) {
      flush();
      append([{ stream: "stderr", text: `${e instanceof Error ? e.message : String(e)}\n` }]);
    } finally {
      clearInterval(timer);
      setRunning(null);
    }
  };

  const apply = async () => {
    if (proposal === null) return;
    const r = await updateEditorContent({ content: proposal, skipDebounce: true });
    if (r.type === "failure") toast({ type: "error", title: "Model not applied", description: "The proposed Antimony did not load." });
    else setProposal(null);
  };

  const load = async (file: File | undefined) => {
    if (!file) return;
    setEditorText(await file.text());
    setFileName(asPy(file.name));
    setPreview(null);
  };

  return (
    <div className={styles.workspace}>
      <div className={tabStyles.topList}>
        <span className={styles.title}>Python scripts</span>
        <div className={styles.toolbar}>
          <select
            className={styles.select}
            aria-label="Examples"
            title="Replace the script with an example"
            value=""
            onChange={(e) => {
              const ex = EXAMPLES.find((x) => x.name === e.target.value);
              if (ex) setEditorText(ex.code);
            }}
          >
            <option value="" disabled>Examples…</option>
            {EXAMPLES.map((ex) => <option key={ex.name} value={ex.name}>{ex.name}</option>)}
          </select>
          <button className={buttonStyles.default} title="Import a .py file from your computer into the editor" onClick={() => fileRef.current?.click()}>Import…</button>
          <input ref={fileRef} type="file" accept=".py,text/x-python,text/plain" hidden
            onChange={(e) => { void load(e.target.files?.[0]); e.target.value = ""; }} />
          <input
            className={styles.name}
            aria-label="Script file name"
            title="File name in this project's folder"
            value={fileName}
            onChange={(e) => setFileName(e.target.value)}
            onBlur={() => setFileName(asPy(fileName))}
          />
          <button className={buttonStyles.default} title={`Save to this project as ${asPy(fileName)}${saved ? "" : " (unsaved changes)"}`}
            onClick={() => void saveToProject()}>{saved ? "Save" : "Save •"}</button>
          <button className={buttonStyles.default} title={`Download a copy of ${asPy(fileName)}`}
            onClick={() => promptDownloadString(asPy(fileName), editorRef.current?.getValue() ?? code, "text/x-python")}>Download</button>
          {running ? (
            <button className={buttonStyles.default} title="Kill the running script" onClick={() => running.abort()}>Stop</button>
          ) : (
            <button className={buttonStyles.primary} title="Run the script against the editor's current model" onClick={() => void run()}>Run</button>
          )}
        </div>
        <div className={tabStyles.actionList}>
          <IconButton label="Close Python scripts" onClick={onClose}>
            <CrossIcon width="1em" height="1em" />
          </IconButton>
        </div>
      </div>
      <div className={styles.notice}>
        Scripts run as a local <code>python3 -I</code> process with your user privileges (files, network); only run code you trust.
        Preloaded: <code>te</code>, <code>np</code>, <code>rr</code> (the editor's model), <code>publish(table, columns=None)</code> to plot in Results,{" "}
        <code>apply_model(antimony=None)</code> to propose a model. Timeout 600 s.
      </div>
      <div className={styles.split}>
        <FileList
          files={files}
          dir={dir}
          active={preview?.name ?? asPy(fileName)}
          onOpen={(f) => void openFile(f)}
          onDelete={(f) => void deleteFile(f)}
          onNew={newScript}
          onRefresh={() => void refresh()}
        />
        <div className={styles.main}>
          {preview && (
            <div className={styles.preview}>
              <div className={styles.previewHead}>
                <span>{preview.name}</span>
                <button className={buttonStyles.default} title="Back to the script editor" onClick={() => setPreview(null)}>Back to script</button>
              </div>
              {preview.image ? (
                <img className={styles.previewImage} src={preview.image} alt={preview.name} />
              ) : preview.text !== undefined ? (
                <pre className={styles.previewText}>{preview.text}</pre>
              ) : (
                <p className={styles.info}>{preview.tooLarge ? "Too large to preview here" : "Binary file; no preview"}. It is in {dir}.</p>
              )}
            </div>
          )}
          <div ref={hostRef} className={styles.editor} hidden={Boolean(preview)} />
      {(published || proposal !== null) && (
        <div className={styles.banner}>
          {published && (
            <button className={buttonStyles.default} title="Show the published table in the Results panel (closes this workspace)"
              onClick={() => setRightPanel("Results")}>Show in Results</button>
          )}
          {proposal !== null && (
            <>
              <span>Script proposed a model ({proposal.split("\n").length} lines).</span>
              <button className={buttonStyles.primary} title="Replace the editor's Antimony with the script's proposal" onClick={() => void apply()}>Apply</button>
              <button className={buttonStyles.default} title="Discard the proposed model" onClick={() => setProposal(null)}>Discard</button>
            </>
          )}
        </div>
      )}
          <pre ref={consoleRef} className={styles.console} aria-label="Script output">
        {lines.length === 0 && <span className={styles.info}>{running ? "Running…" : "Output appears here."}</span>}
        {lines.map((l, i) => <span key={i} className={styles[l.stream]}>{l.text}</span>)}
      </pre>
        </div>
      </div>
    </div>
  );
};

export default ScriptWorkspace;
