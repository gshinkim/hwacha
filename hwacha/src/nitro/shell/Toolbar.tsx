/**
 * Iridium's icon toolbar: file actions | analyses | scripts, history, AI, BioModels search at the far right.
 * Every button names itself on hover (IconButton label). Groups are separated, like the desktop app.
 */
import { useAtom, useAtomValue, useSetAtom } from "jotai";

import styles from "./shell.module.css";

import NewDocumentIcon from "@/assets/icons/NewDocumentIcon.svg?react";
import OpenFolderIcon from "@/assets/icons/OpenFolderIcon.svg?react";
import SaveIcon from "@/assets/icons/SaveIcon.svg?react";
import TimeCourseIcon from "@/assets/icons/TimeCourseIcon.svg?react";
import SteadyStateIcon from "@/assets/icons/SteadyStateIcon.svg?react";
import ParameterScanIcon from "@/assets/icons/ParameterScanIcon.svg?react";
import HistoryIcon from "@/assets/icons/HistoryIcon.svg?react";
import RobotIcon from "@/assets/icons/RobotIcon.svg?react";
import PythonIcon from "@/assets/icons/PythonIcon.svg?react";

import IconButton from "@/components/IconButton";
import { type LeftPanel, availableLeftPanelsAtom, currentLeftPanelAtom } from "@/globals/layout";
import { hasActiveProjectAtom, metadataAtom, useProjectActions } from "@/globals/project";
import { editorContentAtom } from "@/globals/model";
import { simulateTimeCourseAtom } from "@/globals/simulation";
import { chatOpenAtom, projectTabAtom } from "./state";
import BiomodelsSearch from "./BiomodelsSearch";
import { promptDownloadString } from "@/features/download";

const Sep = () => <span className={styles.sep} aria-hidden />;

const Toolbar = () => {
  const hasProject = useAtomValue(hasActiveProjectAtom);
  const available = useAtomValue(availableLeftPanelsAtom);
  const [left, setLeft] = useAtom(currentLeftPanelAtom);
  const [chatOpen, setChatOpen] = useAtom(chatOpenAtom);
  const [tab, setTab] = useAtom(projectTabAtom);
  const editorContent = useAtomValue(editorContentAtom);
  const metadata = useAtomValue(metadataAtom);
  const { createNewProject, promptProjectFromFile } = useProjectActions();
  const simulate = useSetAtom(simulateTimeCourseAtom); // a new model plots at once, never the last model's curves

  const panel = (p: LeftPanel, label: string, Icon: typeof TimeCourseIcon) =>
    available.includes(p) && (
      <IconButton label={label} onClick={() => setLeft(left === p ? null : p)} data-state={left === p ? "active" : undefined} aria-pressed={left === p}>
        <Icon width="22" height="22" />
      </IconButton>
    );

  return (
    <div className={styles.toolbar} role="toolbar" aria-label="Main toolbar">
      <IconButton label="New model" onClick={() => void createNewProject().then((ok) => { if (ok) void simulate(); })}>
        <NewDocumentIcon width="22" height="22" />
      </IconButton>
      <IconButton label="Open model file (Antimony or SBML)" onClick={() => promptProjectFromFile()}>
        <OpenFolderIcon width="22" height="22" />
      </IconButton>
      <IconButton
        label="Save model as Antimony"
        disabled={!hasProject}
        onClick={() => promptDownloadString(`${metadata.name}.ant`, editorContent, "ant")}
      >
        <SaveIcon width="22" height="22" />
      </IconButton>
      <Sep />
      {panel("Time Course", "Time course simulation", TimeCourseIcon)}
      {panel("Steady State", "Steady state and control analysis", SteadyStateIcon)}
      {panel("Parameter Scan", "Parameter scan", ParameterScanIcon)}
      <Sep />
      <IconButton
        label={tab === "Scripts" ? "Hide Python scripts" : "Python scripts"}
        onClick={() => setTab(tab === "Scripts" ? "Model" : "Scripts")}
        data-state={tab === "Scripts" ? "active" : undefined}
        aria-pressed={tab === "Scripts"}
      >
        <PythonIcon width="22" height="22" />
      </IconButton>
      {panel("History", "Run history", HistoryIcon)}
      <IconButton
        label={chatOpen ? "Hide AI assistant" : "Show AI assistant"}
        onClick={() => setChatOpen(!chatOpen)}
        data-state={chatOpen ? "active" : undefined}
        aria-pressed={chatOpen}
      >
        <RobotIcon width="22" height="22" />
      </IconButton>
      <div className={styles.grow} />
      <BiomodelsSearch />
    </div>
  );
};

export default Toolbar;
