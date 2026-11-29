import { useEffect, useRef, useState } from "react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import * as monaco from "monaco-editor";
import IconButton from "@/components/IconButton";
import buttonStyles from "@/components/Button.module.css";
import tabStyles from "@/components/TabbedPanel.module.css";
import { useToast } from "@/components/Toast";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import { nitroCall } from "@/nitro/engine";
import { editorFontSizeAtom } from "@/globals/appearance";
import { currentRightPanelAtom } from "@/globals/layout";
import { promptDownloadString } from "@/features/download";
import { activeProjectFileAtom } from "@/globals/project";
import FileList, { type FileEntry, type FilePreview } from "./FileList";
import { EXAMPLES } from "./logic";
import {
  applyProposalAtom, codeAtom, consoleAtom, deleteScriptAtom, discardProposalAtom, fileNameAtom, filesChangedAtom, proposalAtom,
  publishedAtom, runAtom, runScriptAtom, saveScriptAtom, stopScriptAtom,
} from "./commands";
import styles from "./ScriptWorkspace.module.css";

// The state lives in ./commands (shared with the app bridge); re-exported for globals/saving.ts and tests.
export { codeAtom, consoleAtom, fileNameAtom, filesChangedAtom, proposalAtom, publishedAtom, runAtom } from "./commands";

/** "analysis" -\> "analysis.py"; strips path parts so a name can never leave the project folder. */
const asPy = (name: string) => {
  const base = name.trim().split(/[\\/]/).pop()!.replace(/^\.+/, "") || "script";
  return base.endsWith(".py") ? base : `${base}.py`;
};

const ScriptWorkspace = ({ onClose }: { onClose: () => void }) => {
  const [code, setCode] = useAtom(codeAtom);
  const lines = useAtomValue(consoleAtom);
  const proposal = useAtomValue(proposalAtom);
  const published = useAtomValue(publishedAtom);
  const running = useAtomValue(runAtom);
  const fontSize = useAtomValue(editorFontSizeAtom);
  const setRightPanel = useSetAtom(currentRightPanelAtom);
  const runScript = useSetAtom(runScriptAtom);
  const stopScript = useSetAtom(stopScriptAtom);
  const saveScript = useSetAtom(saveScriptAtom);
  const deleteScript = useSetAtom(deleteScriptAtom);
  const applyProposal = useSetAtom(applyProposalAtom);
  const discardProposal = useSetAtom(discardProposalAtom);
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

  const listFiles = () => nitroCall<{ dir: string; files: FileEntry[] }>("script.files", { project });
  const showFiles = (r: { dir: string; files: FileEntry[] }) => {
    setFiles(r.files);
    setDir(r.dir);
  };
  const showListError = (e: unknown) =>
    toast({ type: "error", title: "Could not list project files", description: e instanceof Error ? e.message : String(e) });
  /** the Refresh button: always reports */
  const refresh = () => listFiles().then(showFiles, showListError);
  const filesChanged = useAtomValue(filesChangedAtom);
  // Automatic refresh: a listing that a newer one has replaced (project switched, files changed again, or
  // StrictMode's dev-only remount) is dropped, result and error alike, so one failure shows one toast.
  useEffect(() => {
    let current = true;
    listFiles().then(
      (r) => current && showFiles(r),
      (e) => current && showListError(e),
    );
    return () => {
      current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [project, filesChanged]);

  const saveToProject = async () => {
    const name = asPy(fileName);
    setFileName(name);
    try {
      await saveScript({ name, code: editorRef.current?.getValue() ?? code }); // refreshes the list
      setSaved(true);
      return true;
    } catch (e) {
      toast({ type: "error", title: "Not saved", description: e instanceof Error ? e.message : String(e) });
      return false;
    }
  };
  /** Before the editor text is replaced: unsaved edits are saved under their name first, never dropped. */
  const keepEdits = async () => saved || (await saveToProject());

  const openFile = async (f: FileEntry) => {
    if (f.kind === "script" && !(await keepEdits())) return;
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
    await deleteScript(f.name); // refreshes the list
    if (preview?.name === f.name) setPreview(null);
  };

  const newScript = async () => {
    if (!(await keepEdits())) return;
    const taken = new Set(files.map((f) => f.name));
    let n = 1;
    while (taken.has(`script${n}.py`)) n++;
    setFileName(`script${n}.py`);
    setEditorText(EXAMPLES[0].code);
    setPreview(null);
  };

  const run = async () => {
    const name = asPy(fileName);
    setFileName(name);
    try {
      await runScript({ code: editorRef.current?.getValue() ?? code, name });
      setSaved(true); // the run saved the script
    } catch {
      // the command already wrote the error to the console
    }
  };

  const apply = async () => {
    const r = await applyProposal();
    if (r?.type === "failure") toast({ type: "error", title: "Model not applied", description: "The proposed Antimony did not load." });
  };

  const load = async (file: File | undefined) => {
    if (!file || !(await keepEdits())) return;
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
            title="Replace the script with an example (unsaved edits are saved first)"
            value=""
            onChange={async (e) => {
              const ex = EXAMPLES.find((x) => x.name === e.target.value);
              if (ex && (await keepEdits())) setEditorText(ex.code);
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
            <button className={buttonStyles.default} title="Kill the running script" onClick={() => stopScript()}>Stop</button>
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
          onNew={() => void newScript()}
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
              <button className={buttonStyles.default} title="Discard the proposed model" onClick={() => discardProposal()}>Discard</button>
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
