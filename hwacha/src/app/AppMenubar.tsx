import { useState } from "react";
import { useAtom, useSetAtom, useAtomValue } from "jotai";
import styles from "./AppMenubar.module.css";

import {
  MenubarRoot,
  MenubarMenu,
  MenubarItem,
  MenubarLinkItem,
  MenubarRadioItem,
  MenubarCheckboxItem,
  MenubarRadioGroup,
  MenubarSeparator,
} from "@/components/Menubar";

import {
  currentLeftPanelAtom,
  currentRightPanelAtom,
  currentBottomPanelAtom,
  availableLeftPanelsAtom,
  ALL_LEFT_PANELS,
} from "@/globals/layout";

import { useToast } from "@/components/Toast";
import GlobalSettingsDialog from "./globalSettings/GlobalSettingsDialog";
import AboutDialog from "./AboutDialog";
import CloseProjectButton from "./CloseProjectButton";
import ProjectName from "./ProjectName";

import { nitroCall } from "@/nitro/engine";
import { promptDownloadString } from "@/features/download";
import {
  hasActiveProjectAtom,
  metadataAtom,
  useProjectActions,
} from "@/globals/project";
import { editorContentAtom } from "@/globals/model";
import { setModelTextAtom } from "@/nitro/workspaces/modelText";
import { chatOpenAtom } from "@/nitro/shell/state";
import { timeCourseParametersAtom } from "@/globals/settings";
import {
  appendSimulateBlock,
  exportModel,
  type ExportKind,
} from "@/nitro/export/logic";
import {
  cancelSimulationAtom,
  computeSteadyStateAtom,
  isSimulatingAtom,
  runParameterScanAtom,
  simulateTimeCourseAtom,
} from "@/globals/simulation";
import { simulatorAtom } from "@/globals/simulator";

const RUN_SHORTCUT = /Mac|iPhone|iPad/.test(navigator.platform)
  ? "⌘↵"
  : "Ctrl+Enter";

const RunMenu = () => {
  const isSimulating = useAtomValue(isSimulatingAtom);
  const hasActiveProject = useAtomValue(hasActiveProjectAtom);
  const simulator = useAtomValue(simulatorAtom);
  const cancelSimulaton = useSetAtom(cancelSimulationAtom);
  const simulateTimeCourse = useSetAtom(simulateTimeCourseAtom);
  const computeSteadyState = useSetAtom(computeSteadyStateAtom);
  const runParameterScan = useSetAtom(runParameterScanAtom);
  const setCurrentRightPanel = useSetAtom(currentRightPanelAtom);

  const disabled = isSimulating || !hasActiveProject;
  // ⌘/Ctrl+Enter runs whichever analysis the left panel shows (useIridiumStartup); hint it on that item
  const left = useAtomValue(currentLeftPanelAtom);
  const hint = (panel: string, fallback = false) =>
    left === panel || (fallback && left !== "Steady State" && left !== "Parameter Scan")
      ? RUN_SHORTCUT
      : undefined;

  return (
    <MenubarMenu name="Run">
      <MenubarItem
        name="Simulate Time Course"
        shortcut={hint("Time Course", true)}
        disabled={disabled}
        onSelect={simulateTimeCourse}
      />
      {simulator.capabilities.canRunSteadyState && (
        <MenubarItem
          name="Compute Steady State"
          shortcut={hint("Steady State")}
          disabled={disabled}
          onSelect={computeSteadyState}
        />
      )}
      <MenubarItem
        name="Run Parameter Scan"
        shortcut={hint("Parameter Scan")}
        disabled={disabled}
        onSelect={runParameterScan}
      />

      <MenubarSeparator />

      <MenubarItem
        name="Cancel Simulation"
        disabled={!isSimulating}
        onSelect={cancelSimulaton}
      />

      <MenubarSeparator />

      <MenubarItem
        name="Validate model"
        disabled={!hasActiveProject}
        onSelect={() => setCurrentRightPanel("Validate model")}
      />
    </MenubarMenu>
  );
};

const EXPORTS: [ExportKind, string][] = [
  ["sbml", "SBML"],
  ["python", "Python script (Tellurium Nitro)"],
  ["sedml", "SED-ML"],
  ["omex", "COMBINE archive (.omex)"],
];

/** Desktop Iridium's exports, built by server/features/export.py from the current time course settings. */
const ExportMenu = () => {
  const { toast } = useToast();
  const hasActiveProject = useAtomValue(hasActiveProjectAtom);
  const editorContent = useAtomValue(editorContentAtom);
  const metadata = useAtomValue(metadataAtom);
  const timeCourse = useAtomValue(timeCourseParametersAtom);
  const setModelText = useSetAtom(setModelTextAtom);

  const handleExport = async (kind: ExportKind, label: string) => {
    try {
      await exportModel(kind, editorContent, metadata.name, timeCourse);
    } catch (e) {
      toast({
        type: "error",
        title: `${label} export failed`,
        description: e instanceof Error ? e.message : String(e),
      });
    }
  };

  const handleRecord = async () => {
    const { content, name } = appendSimulateBlock(editorContent, timeCourse);
    const result = await setModelText(content); // undoable
    if (result.type === "failure") {
      toast({
        type: "error",
        title: "Model did not reload",
        description: result.message,
      });
    } else {
      toast({
        type: "success",
        title: `Recorded @simulate ${name}`,
        description: `t = ${timeCourse.startTime} to ${timeCourse.endTime}, ${timeCourse.numberOfPoints} points, appended to the model.`,
      });
    }
  };

  return (
    <MenubarMenu name="Export">
      {EXPORTS.map(([kind, label]) => (
        <MenubarItem
          key={kind}
          name={label}
          disabled={!hasActiveProject}
          onSelect={() => void handleExport(kind, label)}
        />
      ))}
      <MenubarSeparator />
      <MenubarItem
        name="Record experiment (@sim)"
        disabled={!hasActiveProject}
        onSelect={() => void handleRecord()}
      />
    </MenubarMenu>
  );
};

const AppMenubar = () => {
  const { toast } = useToast();

  const editorContent = useAtomValue(editorContentAtom);
  const [metadata, setMetadata] = useAtom(metadataAtom);
  const hasActiveProject = useAtomValue(hasActiveProjectAtom);

  const availableLeftPanels = useAtomValue(availableLeftPanelsAtom);
  const [currentLeftPanel, setCurrentLeftPanel] = useAtom(currentLeftPanelAtom);
  const [currentRightPanel, setCurrentRightPanel] = useAtom(
    currentRightPanelAtom,
  );
  const [currentBottomPanel, setCurrentBottomPanel] = useAtom(
    currentBottomPanelAtom,
  );

  const [chatOpen, setChatOpen] = useAtom(chatOpenAtom);
  const [isSettingsOpen, setSettingsOpen] = useState(false);
  const [isAboutOpen, setAboutOpen] = useState(false);

  const {
    createNewProject,
    promptProjectFromFile,
    closeCurrentProject,
    FileInput,
  } = useProjectActions();

  const handleDownloadAntimony = () => {
    promptDownloadString(`${metadata.name}.ant`, editorContent, "ant");
  };

  const handleDownloadSbml = async () => {
    try {
      const { sbml } = await nitroCall<{ sbml: string }>("export.sbml", {}, { model: editorContent });
      promptDownloadString(`${metadata.name}.xml`, sbml, "xml");
    } catch (e) {
      if (e instanceof Error) {
        toast({
          type: "error",
          title: "Error converting Antimony to SBML",
          description: e.message,
        });
      }
    }
  };

  return (
    <div className={styles.root} data-testid="app-menubar">
      <FileInput />

      {isSettingsOpen && (
        <GlobalSettingsDialog onClose={() => setSettingsOpen(false)} />
      )}

      {isAboutOpen && <AboutDialog onClose={() => setAboutOpen(false)} />}

      <MenubarRoot className={styles.menubarLeft}>
        <MenubarMenu name="File">
          <MenubarItem name="New Project" onSelect={() => createNewProject()} />
          <MenubarItem
            name="Import File..."
            onSelect={() => promptProjectFromFile()}
          />
          <MenubarItem
            name="Download as Antimony"
            onSelect={handleDownloadAntimony}
            disabled={!hasActiveProject}
          />
          <MenubarItem
            name="Download as SBML"
            disabled={!hasActiveProject}
            onSelect={handleDownloadSbml}
          />
          <MenubarSeparator />
          <MenubarItem
            name="Close Project"
            disabled={!hasActiveProject}
            onSelect={closeCurrentProject}
          />
        </MenubarMenu>

        <MenubarMenu name="View">
          <MenubarRadioGroup
            value={currentLeftPanel}
            onValueChange={setCurrentLeftPanel as (newValue: string) => void}
          >
            {ALL_LEFT_PANELS.map((panel) => (
              <MenubarRadioItem
                key={panel}
                value={panel}
                disabled={!availableLeftPanels.includes(panel)}
              >
                {panel}
              </MenubarRadioItem>
            ))}
          </MenubarRadioGroup>

          <MenubarSeparator />

          <MenubarCheckboxItem
            checked={currentBottomPanel === "Sliders"}
            onCheckedChange={(checked) =>
              checked
                ? setCurrentBottomPanel("Sliders")
                : setCurrentBottomPanel(null)
            }
            disabled={!hasActiveProject}
          >
            Sliders
          </MenubarCheckboxItem>

          <MenubarCheckboxItem
            checked={currentRightPanel === "Results"}
            onCheckedChange={(checked) =>
              checked
                ? setCurrentRightPanel("Results")
                : setCurrentRightPanel(null)
            }
          >
            Results
          </MenubarCheckboxItem>

          {/* the AI chat docks under the editor or beside the results (the toolbar's robot button) */}
          <MenubarCheckboxItem checked={chatOpen} onCheckedChange={setChatOpen}>
            Chat
          </MenubarCheckboxItem>

          <MenubarSeparator />

          <MenubarItem name="Settings" onSelect={() => setSettingsOpen(true)} />
        </MenubarMenu>

        <RunMenu />

        <ExportMenu />

        <MenubarMenu name="Help">
          <MenubarLinkItem
            name="Help"
            href="https://github.com/gshinkimchi/hwacha#readme"
          />
          <MenubarLinkItem
            name="Antimony Reference"
            href="https://tellurium.readthedocs.io/en/latest/antimony.html"
          />
          <MenubarLinkItem
            name="GitHub"
            href="https://github.com/gshinkimchi/hwacha"
          />
          <MenubarItem name="About" onSelect={() => setAboutOpen(true)} />
        </MenubarMenu>
      </MenubarRoot>

      <div className={styles.menubarCenter}>
        {hasActiveProject && (
          <ProjectName
            metadata={metadata}
            onNameChange={(newName) =>
              setMetadata({ ...metadata, name: newName })
            }
          />
        )}
      </div>

      <div className={styles.menubarRight}>
        {hasActiveProject && (
          <CloseProjectButton onClose={closeCurrentProject} />
        )}
      </div>
    </div>
  );
};

export default AppMenubar;
