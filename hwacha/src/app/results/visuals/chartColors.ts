import { useEffect, useState } from "react";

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
