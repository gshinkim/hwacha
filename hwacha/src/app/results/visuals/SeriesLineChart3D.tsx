/**
 * This is used for time series and parameter scan
 */

import { useRef, useLayoutEffect, useEffect } from "react";
import { useAtomValue } from "jotai";
import * as echarts from "echarts/core";
import { type ECharts } from "echarts/core";

import styles from "./visuals.module.css";

import { getColumnsFromResult } from "../getColumnsFromResult";
import { getDefaultParameterScanColor } from "@/features/colors";
import { getParameterScanTitle } from "../getParameterScanTitle";
import { DASH_ARRAYS } from "@/features/lineStyle";

import type { SimulationResult } from "@/features/simulation/Simulator";
import {
  getVariableSettingsFrom,
  variableSettingssAtom,
} from "@/globals/model";
import { independentVariableAtom } from "@/globals/settings";
import { useScanIndependentVariable } from "@/features/simulation/useScanIndependentVariable";
import { useChartColors } from "./chartColors";

// if it's too much, the labels get crowded
// just make them hover to see what the value is
const MAX_TITLES_TO_SHOW = 12;

// echarts-gl has no "orthogonal" projection (it wants "orthographic"), so the chart has always rendered
// in perspective at the default camera distance (200) and orthographicSize does nothing. The camera's
// field of view is vertical, so in a pane taller than wide the box and axis labels spill off the sides:
// back the camera off in proportion to keep the same horizontal framing.
const BASE_DISTANCE = 200;
const distanceFor = (el: HTMLElement | null) =>
  el && el.clientWidth > 0
    ? BASE_DISTANCE * Math.max(1, el.clientHeight / el.clientWidth)
    : BASE_DISTANCE;

export interface SeriesLineChart3DProps {
  result: SimulationResult;
}

const SeriesLineChart3D = ({ result }: SeriesLineChart3DProps) => {
  const timeCourseIndependentVariable = useAtomValue(independentVariableAtom);
  const scanIndependentVariable = useScanIndependentVariable();

  const variableSettingss = useAtomValue(variableSettingssAtom);
  const c = useChartColors();

  const containerRef = useRef<HTMLDivElement>(null);
  const chartRef = useRef<ECharts | null>(null);

  // sychronize size
  useLayoutEffect(() => {
    if (!containerRef.current) return;

    const updateSize = () => {
      if (containerRef.current && chartRef.current) {
        chartRef.current.resize();
        // keep the box and its axis labels inside a tall, narrow pane
        chartRef.current.setOption({
          grid3D: { viewControl: { distance: distanceFor(containerRef.current) } },
        });
      }
    };

    updateSize();

    const observer = new ResizeObserver((entries) => {
      if (entries.length > 0) {
        updateSize();
      }
    });

    observer.observe(containerRef.current);

    return () => observer.disconnect();
  }, [containerRef]);

  // sychronize data
  useEffect(() => {
    if (containerRef.current && !chartRef.current) {
      chartRef.current = echarts.init(containerRef.current);
    }

    const [columns, independentVariableName] = getColumnsFromResult(
      result,
      timeCourseIndependentVariable,
      scanIndependentVariable,
    );
    const independentVariableColumn = columns.find(
      (c) => c.variableName === independentVariableName,
    );
    const parameterSettings =
      result.type === "parameterScan"
        ? getVariableSettingsFrom(variableSettingss, result.parameter)
        : null;
    if (!independentVariableColumn) return;

    const series = [];
    const titles = [];

    for (const {
      variableName,
      values,
      parameterValue,
      scanPercent,
    } of columns) {
      if (variableName === independentVariableName) continue;

      const settings = getVariableSettingsFrom(variableSettingss, variableName);
      if (!settings.visible) continue;
      let finalColor: string = settings.color;
      if (result.type === "parameterScan" && result.mode === "timeCourse") {
        finalColor = getDefaultParameterScanColor(settings.color, scanPercent!);
      }

      const title =
        parameterValue !== undefined
          ? getParameterScanTitle(
              settings.displayName,
              parameterSettings!.displayName,
              parameterValue,
            )
          : settings.displayName;

      series.push({
        name: title,
        data: values.map((v, i) => [
          independentVariableColumn.values[i],
          title,
          v,
        ]),
        type: "line3D",
        lineStyle: {
          width: 4 * settings.width,
          color: finalColor,
          type: DASH_ARRAYS[settings.lineStyle],
        },
        itemStyle: {
          color: finalColor,
          opacity: 0,
        },
      });

      titles.push(title);
    }

    const axis = {
      nameTextStyle: { color: c.fg, fontSize: 12 },
      axisLabel: { color: c.fg, fontSize: 11 },
      axisLine: { lineStyle: { color: c.fg } },
      axisTick: { lineStyle: { color: c.fg } },
      splitLine: { lineStyle: { color: c.line } },
      axisPointer: { show: false },
    };

    chartRef.current?.clear();
    chartRef.current?.setOption(
      {
        backgroundColor: c.bg,
        title: {
          text: "Transition of substances in chemical reaction",
          left: 10,
          top: 8,
          textStyle: { color: c.fg, fontSize: 14, fontWeight: "normal" },
        },
        tooltip: {},
        animation: false,
        xAxis3D: {
          ...axis,
          name: independentVariableName,
          type: "value",
        },
        yAxis3D: {
          ...axis,
          name: "Variable",
          type: "category",
          data: titles,
          axisLabel: {
            ...axis.axisLabel,
            show: titles.length <= MAX_TITLES_TO_SHOW,
            interval: 0,
          },
        },
        zAxis3D: {
          ...axis,
          name: "Concentrations",
          type: "value",
        },
        grid3D: {
          top: 20,
          viewControl: {
            projection: "orthogonal",
        rotateMouseButton: "left", panMouseButton: "right", // right-drag moves the view (pan), left-drag rotates
            orthographicSize: 230,
            distance: distanceFor(containerRef.current),
            maxDistance: 1000, // default cap is 400, too close for a very tall pane
          },
        },
        series: series,
      },
      false,
    );
  }, [
    result,
    variableSettingss,
    scanIndependentVariable,
    timeCourseIndependentVariable,
    c,
  ]);

  useEffect(
    () => () => {
      chartRef.current?.dispose();
      chartRef.current = null;
    },
    [],
  );

  return <div className={styles.seriesLineChart3D} ref={containerRef}
      onContextMenu={(e) => e.preventDefault()} />;
};

export default SeriesLineChart3D;
