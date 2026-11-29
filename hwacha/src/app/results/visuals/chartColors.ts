import { useEffect, useState } from "react";
import type { GraphSettings } from "@/features/savedData";
import { defaultGraphSettings as D } from "@/globals/graphPresets";

/** Theme colors resolved to rgb() so WebGL/canvas charts can use them. */
export type ChartColors = {
  bg: string;
  fg: string;
  dim: string;
  line: string;
  pos: string;
  neg: string;
  dark: boolean;
};

/** Used for PNG export and when the theme can't be read (tests). */
export const LIGHT_CHART_COLORS: ChartColors = {
  bg: "rgb(255,255,255)",
  fg: "rgb(34,34,34)",
  dim: "rgb(110,110,110)",
  line: "rgb(200,200,200)",
  pos: "rgb(60,150,60)",
  neg: "rgb(200,60,60)",
  dark: false,
};

export const readChartColors = (): ChartColors => {
  const ctx = document
    .createElement("canvas")
    .getContext("2d", { willReadFrequently: true });
  if (!ctx) return LIGHT_CHART_COLORS;
  const css = getComputedStyle(document.documentElement);
  let lum = 1;
  const get = (name: string, fallback: string) => {
    const value = css.getPropertyValue(name).trim();
    ctx.clearRect(0, 0, 1, 1);
    ctx.fillStyle = fallback;
    if (value) ctx.fillStyle = value; // invalid values are ignored by canvas
    ctx.fillRect(0, 0, 1, 1);
    const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
    lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
    return `rgb(${r},${g},${b})`;
  };
  const L = LIGHT_CHART_COLORS;
  const bg = get("--color-layer1-bg", L.bg);
  const dark = lum < 0.5;
  return {
    bg,
    dark,
    fg: get("--color-layer1-fg", L.fg),
    dim: get("--color-disabled-fg", L.dim),
    line: get("--color-layer2-border", L.line),
    pos: get("--color-success", L.pos),
    neg: get("--color-error", L.neg),
  };
};

/** Re-reads colors whenever the app theme (html[data-theme]) changes. */
export const useChartColors = (): ChartColors => {
  const [colors, setColors] = useState(readChartColors);
  useEffect(() => {
    const observer = new MutationObserver(() => setColors(readChartColors()));
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });
    return () => observer.disconnect();
  }, []);
  return colors;
};

/**
 * Swaps colors the user never changed from the light defaults for theme colors,
 * so the 2D plot follows the app theme. Edited colors and presets stay as set.
 */
export const themeGraphSettings = (
  g: GraphSettings,
  c: ChartColors,
): GraphSettings => {
  const t = (v: string, d: string, themed: string) =>
    v.toLowerCase() === d.toLowerCase() ? themed : v;
  return {
    ...g,
    backgroundColor: t(g.backgroundColor, D.backgroundColor, c.bg),
    drawingAreaColor: t(g.drawingAreaColor, D.drawingAreaColor, c.bg),
    titleColor: t(g.titleColor, D.titleColor, c.fg),
    borderColor: t(g.borderColor, D.borderColor, c.fg),
    xAxis: { ...g.xAxis, color: t(g.xAxis.color, D.xAxis.color, c.fg) },
    yAxis: { ...g.yAxis, color: t(g.yAxis.color, D.yAxis.color, c.fg) },
    majorGrid: {
      ...g.majorGrid,
      xColor: t(g.majorGrid.xColor, D.majorGrid.xColor, c.dim),
      yColor: t(g.majorGrid.yColor, D.majorGrid.yColor, c.dim),
    },
    minorGrid: {
      ...g.minorGrid,
      xColor: t(g.minorGrid.xColor, D.minorGrid.xColor, c.line),
      yColor: t(g.minorGrid.yColor, D.minorGrid.yColor, c.line),
    },
    legend: {
      ...g.legend,
      textColor: t(g.legend.textColor, D.legend.textColor, c.fg),
      backgroundColor: t(g.legend.backgroundColor, D.legend.backgroundColor, c.bg),
      borderColor: t(g.legend.borderColor, D.legend.borderColor, c.fg),
    },
  };
};
