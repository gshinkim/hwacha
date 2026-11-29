/**
 * Controls under the 2D plot, laid out like desktop Iridium's Plotting tab:
 * an axis group (autoscale, min/max, legend) beside an action group (edit, data, export).
 * The two groups sit side by side and wrap under each other when the pane is narrow.
 */
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import clsx from "clsx";

import styles from "./results.module.css";
import buttonStyles from "@/components/Button.module.css";

import Checkbox from "@/components/input/Checkbox";
import NumberBox from "@/components/input/NumberBox";
import DownloadPlotButton from "./downloadButtons/DownloadPlotButton";

import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import PencilIcon from "@/assets/icons/PencilIcon.svg?react";
import LayersIcon from "@/assets/icons/LayersIcon.svg?react";
import TableIcon from "@/assets/icons/TableIcon.svg?react";

import {
  graphSettingsAtom,
  updateGraphSettingsAtom,
} from "@/globals/graphPresets";
import { type GraphSettings } from "@/features/savedData";
import { currentVeryRightPanelAtom } from "@/globals/layout";
import { datasetsAtom } from "@/globals/overlays";
import { rightTabAtom } from "@/nitro/shell/state";
import { simulationResultAtom } from "@/globals/simulation";
import { variableSettingssAtom } from "@/globals/model";
import { independentVariableAtom, paletteAtom } from "@/globals/settings";
import { xAxisTitleAtom, yAxisTitleAtom } from "@/globals/plot";
import { useScanIndependentVariable } from "@/features/simulation/useScanIndependentVariable";
import { generatePlotParameters } from "./generatePlotParameters";

type AxisRange = { min: number; max: number };
const round = (v: number) => Number(v.toPrecision(6));

/** The axis range the plot is drawing right now (autoscaled or not), as Iridium shows it. */
const usePlottedRange = (graphSettings: GraphSettings) => {
  const result = useAtomValue(simulationResultAtom);
  const variableSettingss = useAtomValue(variableSettingssAtom);
  const timeCourseIndependentVariable = useAtomValue(independentVariableAtom);
  const scanIndependentVariable = useScanIndependentVariable();
  const palette = useAtomValue(paletteAtom);
  const xAxisTitle = useAtomValue(xAxisTitleAtom);
  const yAxisTitle = useAtomValue(yAxisTitleAtom);
  const datasets = useAtomValue(datasetsAtom);
  if (!result) return null;
  // ponytail: recomputes the plot options SeriesLineChart already built; share via an atom if it shows in profiles
  const { plotOptions } = generatePlotParameters(
    result,
    graphSettings,
    variableSettingss,
    timeCourseIndependentVariable,
    scanIndependentVariable,
    palette,
    xAxisTitle,
    yAxisTitle,
    datasets,
  );
  const { xAxis, yAxis } = plotOptions as {
    xAxis: AxisRange;
    yAxis: AxisRange;
  };
  return {
    minX: round(xAxis.min),
    maxX: round(xAxis.max),
    minY: round(yAxis.min),
    maxY: round(yAxis.max),
  };
};

const CheckField = ({
  name,
  value,
  onChange,
}: {
  name: string;
  value: boolean;
  onChange: (v: boolean) => void;
}) => (
  <div className={styles.quickField}>
    <Checkbox name={name} value={value} onChange={onChange} />
    <label htmlFor={name}>{name}</label>
  </div>
);

const NumberField = ({
  name,
  value,
  disabled,
  onChange,
  validator,
}: {
  name: string;
  value: number;
  disabled: boolean;
  onChange: (v: number) => void;
  validator: (v: number) => boolean;
}) => (
  <div
    className={styles.quickField}
    title={disabled ? `Turn off autoscale to set ${name}` : undefined}
  >
    <label htmlFor={name}>{name}</label>
    <NumberBox
      className={styles.quickNumber}
      name={name}
      value={value}
      disabled={disabled}
      onChange={onChange}
      validator={validator}
    />
  </div>
);

const PlotQuickActionsPanel = () => {
  const graphSettings = useAtomValue(graphSettingsAtom);
  const updateGraphSettings = useSetAtom(updateGraphSettingsAtom);
  const [datasets, setDatasets] = useAtom(datasetsAtom);
  const setRightTab = useSetAtom(rightTabAtom);

  const [currentVeryRightPanel, setCurrentVeryRightPanel] = useAtom(
    currentVeryRightPanelAtom,
  );

  const isPlotSettingsOpen = currentVeryRightPanel === "Plot Settings";
  const isOverlaysOpen = currentVeryRightPanel === "Overlays";

  const set =
    <K extends keyof GraphSettings>(setting: K) =>
    (newValue: GraphSettings[K]) =>
      updateGraphSettings({ ...graphSettings, [setting]: newValue });

  const plotted = usePlottedRange(graphSettings);
  const shown = {
    ...graphSettings,
    ...(graphSettings.isAutoscaledX &&
      plotted && { minX: plotted.minX, maxX: plotted.maxX }),
    ...(graphSettings.isAutoscaledY &&
      plotted && { minY: plotted.minY, maxY: plotted.maxY }),
  };
  // unticking autoscale freezes the axis where it is now instead of jumping to stale stored limits
  const setAutoscale = (axis: "X" | "Y") => (isAutoscaled: boolean) =>
    updateGraphSettings({
      ...graphSettings,
      [`isAutoscaled${axis}`]: isAutoscaled,
      ...(!isAutoscaled &&
        plotted && {
          [`min${axis}`]: plotted[`min${axis}`],
          [`max${axis}`]: plotted[`max${axis}`],
        }),
    });

  const button = clsx(buttonStyles.default, styles.quickActionsButton);

  return (
    <div className={styles.quickActionsContainer}>
      <div className={styles.quickAxes}>
        <CheckField
          name="Autoscale X"
          value={graphSettings.isAutoscaledX}
          onChange={setAutoscale("X")}
        />
        <CheckField
          name="Autoscale Y"
          value={graphSettings.isAutoscaledY}
          onChange={setAutoscale("Y")}
        />
        <NumberField
          name="X Minimum"
          value={shown.minX}
          disabled={graphSettings.isAutoscaledX}
          onChange={set("minX")}
          validator={(v) => v < graphSettings.maxX}
        />
        <NumberField
          name="Y Minimum"
          value={shown.minY}
          disabled={graphSettings.isAutoscaledY}
          onChange={set("minY")}
          validator={(v) => v < graphSettings.maxY}
        />
        <NumberField
          name="X Maximum"
          value={shown.maxX}
          disabled={graphSettings.isAutoscaledX}
          onChange={set("maxX")}
          validator={(v) => v > graphSettings.minX}
        />
        <NumberField
          name="Y Maximum"
          value={shown.maxY}
          disabled={graphSettings.isAutoscaledY}
          onChange={set("maxY")}
          validator={(v) => v > graphSettings.minY}
        />
        <CheckField
          name="Show Legend"
          value={graphSettings.legend.visible}
          onChange={(visible) =>
            set("legend")({ ...graphSettings.legend, visible })
          }
        />
        <span title="Drag the legend anywhere on the plot so it never covers a curve. Exports keep the boxed legend.">
          <CheckField
            name="Movable legend"
            value={graphSettings.legend.isFloating}
            onChange={(isFloating) =>
              set("legend")({ ...graphSettings.legend, isFloating })
            }
          />
        </span>
      </div>

      <div className={styles.quickButtons}>
        <button
          className={button}
          onClick={() =>
            setCurrentVeryRightPanel(
              isPlotSettingsOpen ? null : "Plot Settings",
            )
          }
        >
          {isPlotSettingsOpen ? (
            <CrossIcon width="1em" height="1em" />
          ) : (
            <PencilIcon width="1em" height="1em" />
          )}
          {isPlotSettingsOpen ? "Close Settings" : "Edit Graph"}
        </button>
        <button
          className={button}
          title="Load experimental data (CSV) to overlay on the plot"
          onClick={() =>
            setCurrentVeryRightPanel(isOverlaysOpen ? null : "Overlays")
          }
        >
          {isOverlaysOpen ? (
            <CrossIcon width="1em" height="1em" />
          ) : (
            <LayersIcon width="1em" height="1em" />
          )}
          {isOverlaysOpen ? "Close Overlay Data" : "Load Experimental Data"}
        </button>
        <button
          className={button}
          title="Show the simulation results as a table (Text View)"
          onClick={() => setRightTab("Text View")}
        >
          <TableIcon width="1em" height="1em" />
          Show Raw Data
        </button>
        <button
          className={button}
          disabled={datasets.length === 0}
          title={
            datasets.length === 0
              ? "No experimental data loaded"
              : "Remove all experimental data from the plot"
          }
          onClick={() => setDatasets([])}
        >
          <CrossIcon width="1em" height="1em" />
          Clear Experimental Data
        </button>
        <div className={styles.quickField}>
          <DownloadPlotButton />
          <span>Export PNG / SVG / PDF</span>
        </div>
      </div>
    </div>
  );
};

export default PlotQuickActionsPanel;
