/** The project's script folder: saved .py scripts first, then files the scripts wrote. Click to open or preview. */
import { useState } from "react";
import clsx from "clsx";
import IconButton from "@/components/IconButton";
import PlusIcon from "@/assets/icons/PlusIcon.svg?react";
import ResetIcon from "@/assets/icons/ResetIcon.svg?react";
import TrashIcon from "@/assets/icons/TrashIcon.svg?react";
import buttonStyles from "@/components/Button.module.css";
import styles from "./ScriptWorkspace.module.css";

export interface FileEntry { name: string; size: number; modified: number; kind: "script" | "output" }
export interface FilePreview { name: string; text?: string; image?: string; binary?: boolean; tooLarge?: boolean; size?: number }

const size = (b: number) => (b < 1024 ? `${b} B` : b < 1048576 ? `${(b / 1024).toFixed(1)} KB` : `${(b / 1048576).toFixed(1)} MB`);
const when = (s: number) => new Date(s * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });

interface Props {
  files: FileEntry[];
  dir: string;
  active: string;
  onOpen: (f: FileEntry) => void;
  onDelete: (f: FileEntry) => void;
  onNew: () => void;
  onRefresh: () => void;
}

const FileList = ({ files, dir, active, onOpen, onDelete, onNew, onRefresh }: Props) => {
  const [confirm, setConfirm] = useState<string | null>(null);
  const group = (kind: FileEntry["kind"], title: string) => {
    const list = files.filter((f) => f.kind === kind);
    return (
      <>
        <div className={styles.filesGroup}>{title}</div>
        {list.length === 0 && <div className={styles.filesEmpty}>{kind === "script" ? "No saved scripts yet." : "Files your scripts write appear here."}</div>}
        {list.map((f) => (
          <div key={f.name} className={clsx(styles.fileRow, f.name === active && styles.fileActive)}>
            {confirm === f.name ? (
              <span className={styles.fileConfirm}>
                Delete {f.name}?
                <button className={buttonStyles.default} title="Keep the file" autoFocus onClick={() => setConfirm(null)}>Keep</button>
                <button className={buttonStyles.default} title={`Delete ${f.name} permanently`} onClick={() => { setConfirm(null); onDelete(f); }}>Delete</button>
              </span>
            ) : (
              <>
                <button className={styles.fileOpen} title={`${f.kind === "script" ? "Open" : "Preview"} ${f.name} · ${size(f.size)} · ${when(f.modified)}`} onClick={() => onOpen(f)}>
                  <span className={styles.fileName}>{f.name}</span>
                  <span className={styles.fileMeta}>{when(f.modified)}</span>
                </button>
                <IconButton label={`Delete ${f.name}`} size="small" onClick={() => setConfirm(f.name)}>
                  <TrashIcon width="1em" height="1em" />
                </IconButton>
              </>
            )}
          </div>
        ))}
      </>
    );
  };
  return (
    <nav className={styles.files} aria-label="Project files">
      <div className={styles.filesHead}>
        <span>Files</span>
        <IconButton label="New script" size="small" onClick={onNew}><PlusIcon width="1em" height="1em" /></IconButton>
        <IconButton label="Refresh file list" size="small" onClick={onRefresh}><ResetIcon width="1em" height="1em" /></IconButton>
      </div>
      <div className={styles.filesBody}>
        {group("script", "Scripts")}
        {group("output", "Outputs")}
      </div>
      <div className={styles.filesDir} title={dir}>{dir.replace(/^\/Users\/[^/]+/, "~")}</div>
    </nav>
  );
};

export default FileList;
