// eslint-disable-next-line
import "allotment/dist/style.css";

import { useEffect, useRef } from "react";
import { useAtom, useAtomValue } from "jotai";
import { Allotment, LayoutPriority } from "allotment";

import styles from "./App.module.css";

import {
  currentLeftPanelAtom,
  currentBottomPanelAtom,
  currentVeryRightPanelAtom,
  currentRightPanelAtom,
} from "@/globals/layout";
import { useAutomaticTheme } from "@/globals/appearance";
import {
  activeProjectFileAtom,
  useDbChangeIdCrossTabSync,
} from "@/globals/project";

import AppErrorWrapperPage from "./AppErrorWrapperPage";
import WorkspaceProvider from "./WorkspaceProvider";
import { WORKSPACES } from "@/nitro/workspaces/registry";
import { chatDockAtom, chatOpenAtom, projectTabAtom } from "@/nitro/shell/state";
import ProjectTabs from "@/nitro/shell/ProjectTabs";
import Toolbar from "@/nitro/shell/Toolbar";
import ExampleBar from "@/nitro/shell/ExampleBar";
import { useIridiumStartup } from "@/nitro/shell/useIridiumStartup";
import AppMenubar from "./AppMenubar";
import AppStatusBar from "./AppStatusBar";
import AppBridge from "@/nitro/bridge/AppBridge";
import { ToastProvider } from "@/components/Toast";
import { TooltipProvider } from "@/components/Tooltip";
import { DatabaseInitializer } from "./DatabaseInitializer";

import TimeCoursePanel from "./simulation/TimeCoursePanel";
import ParameterScanPanel from "./simulation/ParameterScanPanel";
import SteadyStatePanel from "./simulation/SteadyStatePanel";
import OverlaysPanel from "./overlays/OverlaysPanel";

import HistoryPanel from "./HistoryPanel";
import ExamplesPanel from "./ExamplesPanel";

import SlidersPanel from "./sliders/SlidersPanel";

import ResultTabbedPanel from "./results/ResultsTabbedPanel";
import GraphSettingsPanel from "./graphSettings/GraphSettingsPanel";
import ChatPanel from "./ChatPanel";
import StartPanel from "./start/StartPanel";
import useAutoSave from "./useAutoSave";

// Iridium gives the plot pane a bit under half the window.
const getDefaultResultsPanelWidth = () => Math.round(window.innerWidth * 0.42);

const AppProvider = ({ children }: { children: React.ReactNode }) => {
  const didIntialLoadRef = useRef(false);
  return (
    <ToastProvider>
      <TooltipProvider>
        <WorkspaceProvider didInitialLoadRef={didIntialLoadRef}>
          {children}
        </WorkspaceProvider>
      </TooltipProvider>
    </ToastProvider>
  );
};

const AppContent = () => {
  const currentLeftPanel = useAtomValue(currentLeftPanelAtom);
  const [currentRightPanel, setCurrentRightPanel] = useAtom(currentRightPanelAtom);
  const [currentBottomPanel, setCurrentBottomPanel] = useAtom(currentBottomPanelAtom);
  const [currentVeryRightPanel, setCurrentVeryRightPanel] = useAtom(currentVeryRightPanelAtom);
  const [projectTab, setProjectTab] = useAtom(projectTabAtom);
  const [chatOpen, setChatOpen] = useAtom(chatOpenAtom);
  const [chatDock, setChatDock] = useAtom(chatDockAtom);
  // Pathway carries its own chat that knows the selected nodes; never show two chats at once.
  const bottomChat = chatOpen && chatDock === "bottom" && projectTab !== "Pathway";
  const chat = (dock: "bottom" | "side") => (
    <ChatPanel
      visible
      dock={dock}
      onToggleDock={() => setChatDock(dock === "bottom" ? "side" : "bottom")}
      onHide={() => setChatOpen(false)}
    />
  );
  const activeProjectFile = useAtomValue(activeProjectFileAtom);
  useIridiumStartup();

  // Older code (menus, pathway editor) asks for a workspace through currentRightPanelAtom: route it to the project tabs.
  useEffect(() => {
    const w = WORKSPACES.find((x) => x.name === currentRightPanel);
    if (w) {
      setProjectTab(w.tab);
      setCurrentRightPanel("Results");
    }
  }, [currentRightPanel, setCurrentRightPanel, setProjectTab]);

  return (
    <div className={styles.app}>
      <AppBridge />
      <AppMenubar />
      <Toolbar />

      <div className={styles.appMain}>
        <div className={styles.allotmentContainer}>
          <Allotment>
            <Allotment.Pane
              minSize={280}
              priority={LayoutPriority.Low}
              preferredSize={320}
              visible={currentLeftPanel !== null}
            >
              <TimeCoursePanel visible={currentLeftPanel === "Time Course"} />
              <ParameterScanPanel visible={currentLeftPanel === "Parameter Scan"} />
              <SteadyStatePanel visible={currentLeftPanel === "Steady State"} />
              <HistoryPanel visible={currentLeftPanel === "History"} />
              <ExamplesPanel visible={currentLeftPanel === "Examples"} />
            </Allotment.Pane>

            <Allotment.Pane minSize={320} priority={LayoutPriority.High}>
              <Allotment vertical>
                <Allotment.Pane priority={LayoutPriority.High}>
                  {activeProjectFile === null ? (
                    <StartPanel />
                  ) : (
                    // keyed so editors that copy state on mount (scripts, pathway) remount per project
                    <ProjectTabs key={activeProjectFile} />
                  )}
                </Allotment.Pane>
                {/* hidden on the start screen but not closed, so the next project opens with it as the user left it */}
                <Allotment.Pane visible={Boolean(currentBottomPanel) && activeProjectFile !== null} preferredSize={170} minSize={90}>
                  {currentBottomPanel === "Sliders" && activeProjectFile !== null && (
                    <SlidersPanel onClose={() => setCurrentBottomPanel(null)} />
                  )}
                </Allotment.Pane>
                {/* AI chat under the editor, like an IDE composer; "Move chat beside the results" docks it right */}
                <Allotment.Pane
                  visible={bottomChat}
                  preferredSize={190}
                  minSize={140}
                >
                  {bottomChat && chat("bottom")}
                </Allotment.Pane>
              </Allotment>
            </Allotment.Pane>

            <Allotment.Pane
              minSize={360}
              preferredSize={getDefaultResultsPanelWidth()}
              priority={LayoutPriority.Normal}
            >
              <ResultTabbedPanel />
            </Allotment.Pane>

            <Allotment.Pane visible={chatOpen && chatDock === "side"} preferredSize={380} minSize={300} priority={LayoutPriority.Low}>
              {chatOpen && chatDock === "side" && chat("side")}
            </Allotment.Pane>

            <Allotment.Pane
              visible={Boolean(currentVeryRightPanel)}
              preferredSize={450}
              priority={LayoutPriority.Low}
            >
              {currentVeryRightPanel === "Plot Settings" && (
                <GraphSettingsPanel onClose={() => setCurrentVeryRightPanel(null)} />
              )}
              {currentVeryRightPanel === "Overlays" && (
                <OverlaysPanel onClose={() => setCurrentVeryRightPanel(null)} />
              )}
            </Allotment.Pane>
          </Allotment>
        </div>
      </div>

      <div className={styles.footer}>
        <ExampleBar />
        <AppStatusBar />
      </div>
    </div>
  );
};

const AppWithHooks = () => {
  useDbChangeIdCrossTabSync();
  useAutomaticTheme();
  useAutoSave();

  return (
    <DatabaseInitializer>
      <AppContent />
    </DatabaseInitializer>
  );
};

const App = () => {
  return (
    <AppErrorWrapperPage>
      <AppProvider>
        <AppWithHooks />
      </AppProvider>
    </AppErrorWrapperPage>
  );
};

// this is exported for testing
export { AppContent };
export default App;
