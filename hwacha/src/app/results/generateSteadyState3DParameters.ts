import chroma from "chroma-js";
import type { GraphSettings } from "@/features/savedData";
import type {
  SimulationResult,
  SteadyStateResultItem,
} from "@/features/simulation/Simulator";
import type { ECBasicOption } from "echarts/types/dist/shared";
import type { SteadyState3DItem } from "./SteadyState3DPanel";
import { getPaletteGradient, PALETTES } from "@/features/colors";
import { LIGHT_CHART_COLORS, type ChartColors } from "./visuals/chartColors";

/** Iridium's coloring: positive green, negative red, paler toward zero. */
export const SIGN_SCHEME = "Iridium (sign)";

/** Axis names as [x = matrix columns, y = matrix rows]. */
const AXES: Record<SteadyState3DItem, [string, string, string]> = {
  "Concentration Control": ["Reaction", "Species", "C^S"],
  "Flux Control": ["Reaction", "Flux", "C^J"],
  Elasticities: ["Species", "Reaction", "ε"],
  Jacobian: ["Species", "Species", "∂(dS/dt)/∂S"],
};

export const STEADY_STATE_3D_TITLES: Record<SteadyState3DItem, string> = {
  "Concentration Control": "Concentration Control Coefficients (scaled)",
  "Flux Control": "Flux Control Coefficients (scaled)",
  Elasticities: "Elasticities (scaled)",
  Jacobian: "Jacobian (full, unscaled)",
};

export const steadyState3DMatrix = (
  result: SimulationResult,
  item: SteadyState3DItem,
): SteadyStateResultItem | undefined => {
  if (result?.type !== "steadyState") return;
  // prettier-ignore
  return item === "Jacobian" ? result.jacobian :
    item === "Flux Control" ? result.fluxControl :
    item === "Concentration Control" ? result.concentrationControl :
    result.elasticities;
};

const fmt = (n: number) => Number(n.toPrecision(6)).toString();

export const generateSteadyState3DParameters = (
  result: SimulationResult,
  graphSettings: GraphSettings,
  item: SteadyState3DItem,
  opts: { colors?: ChartColors; scheme?: string } = {},
): ECBasicOption | undefined => {
  const data = steadyState3DMatrix(result, item);
  if (!data || data.values.length === 0) return;

  const c = opts.colors ?? {
    ...LIGHT_CHART_COLORS,
    bg: graphSettings.backgroundColor,
  };
  const scheme = opts.scheme ?? SIGN_SCHEME;
  const [x, y, z] = AXES[item];

  const finite = data.values.flat().filter((v) => Number.isFinite(v));
  const dataMin = Math.min(0, ...finite);
  const dataMax = Math.max(0, ...finite);
  const auto = graphSettings.steadyState3d.isAutoScaledZ;
  const min = auto ? dataMin : (graphSettings.steadyState3d.minZ ?? dataMin);
  const max = auto ? dataMax : (graphSettings.steadyState3d.maxZ ?? dataMax);

  // Sign coloring is symmetric around 0 so equal magnitudes get equal saturation.
  const absMax = Math.max(Math.abs(dataMin), Math.abs(dataMax)) || 1;
  const zero = c.dark ? c.fg : c.line;
  const visualMap =
    scheme in PALETTES
      ? {
          min: dataMin,
          max: dataMax,
          inRange: {
            color: getPaletteGradient(scheme as keyof typeof PALETTES),
          },
        }
      : {
          min: -absMax,
          max: absMax,
          inRange: {
            color: [
              c.neg,
              chroma.mix(c.neg, zero, 0.75, "oklab").hex(),
              zero,
              chroma.mix(c.pos, zero, 0.75, "oklab").hex(),
              c.pos,
            ],
          },
        };

  const text = { color: c.fg, fontSize: 11 };
  const axis = (name: string) => ({
    name,
    nameTextStyle: { color: c.fg, fontSize: 12 },
    axisLabel: { ...text, interval: 0 },
    axisLine: { lineStyle: { color: c.fg } },
    axisTick: { lineStyle: { color: c.fg } },
    splitLine: { lineStyle: { color: c.neg, opacity: 0.45 } },
    splitArea: {
      show: true,
      areaStyle: { color: [chroma(c.dim).alpha(0.35).css()] },
    },
    axisPointer: { show: false },
  });

  return {
    backgroundColor: c.bg,
    animation: false,
    title: {
      text: STEADY_STATE_3D_TITLES[item],
      subtext: `rows: ${data.rows.length}    cols: ${data.columns.length}`,
      left: 10,
      top: 6,
      itemGap: 4,
      textStyle: { color: c.fg, fontSize: 13, fontWeight: "normal" },
      subtextStyle: { color: c.fg, fontSize: 11 },
    },
    tooltip: {
      formatter: (p: { value: [number, number, number] }) =>
        `${data.rows[p.value[1]]} / ${data.columns[p.value[0]]}: <b>${fmt(p.value[2])}</b>`,
    },
    visualMap: { show: false, ...visualMap },
    xAxis3D: { ...axis(x), type: "category", data: data.columns },
    yAxis3D: { ...axis(y), type: "category", data: data.rows },
    zAxis3D: { ...axis(z), type: "value", min, max },
    grid3D: {
      top: 24,
      boxWidth: 100,
      boxDepth: Math.max(
        40,
        Math.min(160, (100 * data.rows.length) / data.columns.length),
      ),
      boxHeight: 70,
      viewControl: {
        distance: 270,
        alpha: 22,
        beta: 35,
        rotateMouseButton: "left", panMouseButton: "right", // right-drag moves the view (pan), left-drag rotates
      },
      light: {
        main: { intensity: 1.1, alpha: 40, beta: 30 },
        ambient: { intensity: 0.45 },
      },
    },
    series: [
      {
        type: "bar3D",
        shading: "lambert",
        bevelSize: 0,
        data: data.values.flatMap((row, yi) =>
          row.flatMap((v, xi) => (Number.isFinite(v) ? [[xi, yi, v]] : [])),
        ),
        emphasis: { label: { show: false }, itemStyle: { color: c.fg } },
      },
    ],
  };
};
