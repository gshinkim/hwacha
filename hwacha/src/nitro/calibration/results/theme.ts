/** Theme-derived chart colors and shared axis styling for the Results step. */
import { useMemo, useSyncExternalStore } from "react";
import type { EChartsCoreOption } from "echarts/core";

export interface ThemeColors { fg: string; dim: string; grid: string; bg: string; error: string; accent: string }

// echarts cannot parse oklch(); let the browser resolve the variable to rgb via a 1px canvas.
const resolve = (name: string, fallback: string): string => {
  const raw = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  if (!raw) return fallback;
  const ctx = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  if (!ctx) return fallback;
  ctx.fillStyle = raw;
  ctx.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
  return `rgba(${r},${g},${b},${(a / 255).toFixed(3)})`;
};

// Track the applied <html data-theme>, not themeAtom: setTheme writes the attribute in a parent
// useEffect, which runs after this hook renders, so keying on the atom would resolve stale vars.
const subscribeTheme = (cb: () => void) => {
  const mo = new MutationObserver(cb);
  mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => mo.disconnect();
};
const getTheme = () => document.documentElement.dataset.theme;

export const useThemeColors = (): ThemeColors => {
  const theme = useSyncExternalStore(subscribeTheme, getTheme);
  return useMemo(
    () => ({
      fg: resolve("--color-layer1-fg", "#222"),
      dim: resolve("--color-layer1-fg-dim", "#666"),
      grid: resolve("--color-layer1-border", "#ccc"),
      bg: resolve("--color-layer1-bg", "#fff"),
      error: resolve("--color-error", "#c33"),
      accent: resolve("--color-accent", "#2a8a8f"),
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [theme],
  );
};

/** Shared axis/grid/tooltip styling. */
export const baseOption = (c: ThemeColors, xName: string, yName: string, yLog = false): EChartsCoreOption => {
  const axis = (name: string) => ({
    name,
    nameLocation: "middle",
    nameGap: 26,
    nameTextStyle: { color: c.dim, fontSize: 11 },
    axisLine: { lineStyle: { color: c.dim } },
    axisLabel: { color: c.dim, fontSize: 10 },
    splitLine: { show: true, lineStyle: { color: c.grid, width: 0.5 } },
    scale: true,
  });
  return {
    animation: false,
    backgroundColor: "transparent",
    textStyle: { color: c.fg },
    grid: { left: 56, right: 12, top: 26, bottom: 36 },
    tooltip: { trigger: "item", backgroundColor: c.bg, borderColor: c.grid, textStyle: { color: c.fg, fontSize: 11 } },
    legend: { top: 0, textStyle: { color: c.fg, fontSize: 10 }, itemHeight: 8, itemWidth: 14 },
    xAxis: { type: "value", ...axis(xName) },
    yAxis: { type: yLog ? "log" : "value", ...axis(yName), nameGap: 44 },
  };
};
