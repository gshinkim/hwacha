/** echarts option builders for fitted trajectories, residuals and the multistart waterfall. */
import type { EChartsCoreOption } from "echarts/core";
import { getDefaultColorForIndex } from "@/features/colors";
import type { CalibrationRun, Experiment } from "../types";
import { baseOption, type ThemeColors } from "./theme";

type Pt = [number, number | null];

/** Fitted curve (line) vs data (points) with ±1 sd error bars drawn as broken line segments. */
export const fitOption = (c: ThemeColors, run: CalibrationRun, exp: Experiment): EChartsCoreOption => {
  const traj = run.result.trajectories[exp.id] ?? {};
  const t = traj.time ?? [];
  const series: object[] = [];
  const exprs = Object.values(exp.observables).map((d) => d.expr);
  Object.entries(exp.observables).forEach(([obs, d], i) => {
    const color = getDefaultColorForIndex(i);
    const fit = traj[obs];
    // legend shows what was fitted ("A"), not the sanitised column id ("A__mM_"), unless two columns share it
    const name = exprs.indexOf(d.expr) === exprs.lastIndexOf(d.expr) ? d.expr : obs;
    if (fit) series.push({ name, type: "line", showSymbol: false, color, lineStyle: { width: 1.5 }, data: fit.map((v, k): Pt => [t[k], v]) });
    series.push({
      name, type: "scatter", symbolSize: 5, color,
      data: d.values.map((v, k): Pt => [exp.time[k], v]).filter((p) => p[1] !== null),
    });
    if (d.sd) {
      const bars: Pt[] = [];
      d.values.forEach((v, k) => {
        const sd = d.sd![k];
        if (v === null || sd === null || !(sd > 0)) return;
        bars.push([exp.time[k], v - sd], [exp.time[k], v + sd], [exp.time[k], null]);
      });
      if (bars.length) series.push({ name, type: "line", showSymbol: false, silent: true, color, lineStyle: { width: 1, opacity: 0.7 }, connectNulls: false, data: bars });
    }
  });
  return { ...baseOption(c, "time", "value"), series };
};

/** Residuals (as returned by the engine, i.e. in objective units) vs time, all experiments. */
export const residualOption = (c: ThemeColors, run: CalibrationRun): EChartsCoreOption => {
  const series: object[] = [];
  let tMin = Infinity, tMax = -Infinity, i = 0;
  for (const exp of run.problem.experiments) {
    for (const [obs, r] of Object.entries(run.result.residuals[exp.id] ?? {})) {
      const data = r.map((v, k): Pt => [exp.time[k], v]).filter((p) => p[1] !== null && Number.isFinite(p[1]));
      for (const [x] of data) { tMin = Math.min(tMin, x); tMax = Math.max(tMax, x); }
      series.push({ name: `${exp.id}: ${obs}`, type: "scatter", symbolSize: 5, color: getDefaultColorForIndex(i++), data });
    }
  }
  if (Number.isFinite(tMin)) series.push({ name: "zero", type: "line", silent: true, showSymbol: false, color: c.dim, lineStyle: { type: "dashed", width: 1 }, data: [[tMin, 0], [tMax, 0]] });
  const opt = baseOption(c, "time", "residual") as { legend: object };
  return { ...opt, legend: { ...opt.legend, data: series.map((s) => (s as { name: string }).name).filter((n) => n !== "zero") }, series };
};

/** Sorted final costs of each start. A flat plateau at the low end suggests the optimum was found repeatedly. */
export const waterfallOption = (c: ThemeColors, costs: number[]): EChartsCoreOption => {
  const log = costs.length > 0 && costs.every((v) => v > 0);
  return {
    ...baseOption(c, "start (sorted by cost)", "final cost", log),
    legend: { show: false },
    series: [{ name: "cost", type: "line", step: false, symbolSize: 5, color: getDefaultColorForIndex(0), data: costs.map((v, k) => [k + 1, v]) }],
  };
};
