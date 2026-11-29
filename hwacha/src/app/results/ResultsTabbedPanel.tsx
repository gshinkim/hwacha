/**
 * Right-hand pane, laid out like desktop Iridium's tab strip (Plotting | Text View | Steady State ...).
 * Workspaces (Pathway, Calibrate, Validate, Scripts) are project tabs above the editor (nitro/shell/ProjectTabs.tsx).
 */
import { useAtom, useAtomValue } from "jotai";

import styles from "./results.module.css";

import GraphIcon from "@/assets/icons/GraphIcon.svg?react";
import TableIcon from "@/assets/icons/TableIcon.svg?react";
import ThreeDIcon from "@/assets/icons/ThreeDIcon.svg?react";
import SteadyStateIcon from "@/assets/icons/SteadyStateIcon.svg?react";

import TabbedPanel, { type TabInfo } from "@/components/TabbedPanel";
import PlotPanel from "./PlotPanel";
import TablePanel from "./TablePanel";
import Plot3DPanel from "./Plot3DPanel";
import SteadyStateTablePanel from "./SteadyStateTablePanel";
import SteadyState3DPanel from "./SteadyState3DPanel";

import DownloadPlotButton from "./downloadButtons/DownloadPlotButton";
import DownloadTableButton from "./downloadButtons/DownloadTableButton";
import DownloadPlot3DButton from "./downloadButtons/DownloadPlot3DButton";
import DownloadSteadyState3DButton from "./downloadButtons/DownloadSteadyState3DButton";

import { simulationResultAtom } from "@/globals/simulation";
import { hasActiveProjectAtom } from "@/globals/project";
import { rightTabAtom } from "@/nitro/shell/state";

const icon = (Icon: React.ComponentType<{ width: string; height: string }>) => (
  <Icon width="16" height="16" />
);

const Empty = ({ what }: { what: string }) => {
  // Simulate does nothing without a project, so don't point at it then
  const hasActiveProject = useAtomValue(hasActiveProjectAtom);
  return (
    <div className={styles.nothingBody}>
      <p className={styles.nothingLabel}>
        {hasActiveProject
          ? `No ${what} yet. Press Simulate (⌘↵) or Steady State in the toolbar, or Run in Parameter Scan.`
          : "Open or create a project to see results."}
      </p>
    </div>
  );
};

const ResultTabbedPanel = () => {
  const simulationResult = useAtomValue(simulationResultAtom);
  const [tab, setTab] = useAtom(rightTabAtom);

  const results: TabInfo[] =
    simulationResult?.type === "steadyState"
      ? [
          {
            name: "Steady State",
            icon: icon(SteadyStateIcon),
            render: () => <SteadyStateTablePanel />,
          },
          {
            name: "3D",
            icon: icon(ThreeDIcon),
            render: () => <SteadyState3DPanel />,
            renderActions: () => <DownloadSteadyState3DButton />,
          },
        ]
      : [
          {
            name: "Plotting",
            icon: icon(GraphIcon),
            render: () => (simulationResult ? <PlotPanel /> : <Empty what="plot" />),
            renderActions: () => (simulationResult ? <DownloadPlotButton /> : null),
          },
          {
            name: "Text View",
            icon: icon(TableIcon),
            render: () => (simulationResult ? <TablePanel /> : <Empty what="table" />),
            renderActions: () => (simulationResult ? <DownloadTableButton /> : null),
          },
          {
            name: "3D",
            icon: icon(ThreeDIcon),
            render: () => (simulationResult ? <Plot3DPanel /> : <Empty what="3D view" />),
            renderActions: () => (simulationResult ? <DownloadPlot3DButton /> : null),
          },
        ];

  // A steady-state run lands on its own tab, a time course on Plotting.
  const value = results.some((r) => r.name === tab) ? tab : results[0].name;

  return (
    <TabbedPanel
      tabs={results}
      value={value}
      onValueChange={setTab}
      data-testid="results-panel"
    />
  );
};

export default ResultTabbedPanel;
