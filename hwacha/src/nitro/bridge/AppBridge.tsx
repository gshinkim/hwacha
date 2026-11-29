/**
 * App side of the bridge (docs/CONTRACTS.md, "App bridge"): the engine server pushes {bridge, action, args},
 * this runs the action with the same atoms and hooks the buttons use, shows the relevant tab, and replies.
 * Mounted once inside AppContent; renders nothing.
 */
import { useEffect, useRef } from "react";
import { useStore } from "jotai";

import { bridgeSend, nitroCall, startBridge } from "@/nitro/engine";
import { activeProjectFileAtom, metadataAtom, useProjectActions } from "@/globals/project";
import { saveFullProjectAtom } from "@/globals/saving";
import { editorContentAtom, updateEditorContentAtom, setModelAtom, variablesMapAtom } from "@/globals/model";
import { cancelSimulationAtom, computeSteadyStateAtom, runParameterScanAtom, simulateTimeCourseAtom, simulationResultAtom } from "@/globals/simulation";
import { independentVariableAtom, parameterScanOptionsAtom, timeCourseParametersAtom } from "@/globals/settings";
import { availableLeftPanelsAtom, currentBottomPanelAtom, currentLeftPanelAtom } from "@/globals/layout";
import { getInitialSliderState, variableSliderStatesAtom } from "@/globals/slider";
import { editorActionsDispatcherAtom } from "@/globals/editorActions";
import { simulatorAtom } from "@/globals/simulator";
import { themeAtom, themeOptionAtom } from "@/globals/appearance";
import { THEMES } from "@/features/theme";
import { listProjectsRaw } from "@/features/db";
import { migrateMetadata, type ProjectId } from "@/features/savedData";
import { examplePresets, examples, exampleFormattedNames } from "@/features/examples";
import { searchBiomodels } from "@/features/biomodels";
import { convertColumnsToCsv } from "@/features/csv";
import type { SettableVariable, SimulationResult } from "@/features/simulation/Simulator";
import { chatOpenAtom, projectTabAtom, rightTabAtom } from "@/nitro/shell/state";
import { WORKSPACES } from "@/nitro/workspaces/registry";
import { datasetsAtom, problemAtom, progressAtom, runLogAtom, runningAtom, runsAtom, selectedRunAtom, stepAtom, type DatasetEntry } from "@/nitro/calibration/state";
import { buildExperiment } from "@/nitro/calibration/data/dataset";
import { PRESETS, applyPreset, type PresetName } from "@/nitro/calibration/RunStep";
import { editParam } from "@/nitro/calibration/ParamsStep";
import type { FitParameter, FitProgress, FitResult, MappingSuggestion, Method, Objective, ParsedData } from "@/nitro/calibration/types";
import { parseData as parseValData, type Report } from "@/nitro/validation/logic";
import { reportsAtom } from "@/nitro/validation/ValidationWorkspace";
import { pathwayPendingAtom } from "@/nitro/pathway/PathwayWorkspace";
import type { EditResult, PathwayGraph } from "@/nitro/pathway/logic";
import { consoleAtom, proposalAtom, publishedAtom } from "@/nitro/scripts/ScriptWorkspace";
import { toTimeCourse, type ScriptResult } from "@/nitro/scripts/logic";
import { BridgeError, arg, capRows, deleteArgs, dispatch, type Args, type Handler } from "./actions";

const PROJECT_TABS = ["Model", ...WORKSPACES.map((w) => w.tab)];
const RESULTS_TABS = ["Plotting", "Text View", "3D", "Steady State"] as const;
const METHODS: Method[] = ["trf", "lm", "lbfgsb", "nelder", "de", "dual_annealing", "multistart", "hybrid", "ultra"];
const OBJECTIVES: Objective[] = ["sse", "wlsq", "gauss_nll"];
const EXPORT_EXT = { sbml: "xml", python: "py", sedml: "sedml", omex: "omex", antimony: "ant", csv: "csv" } as const;
const MAX_OUTPUT = 20_000;

function bad(msg: string): never {
  throw new BridgeError(msg);
}
const errorOf = (e: unknown) => (e instanceof Error ? e.message : String(e));

const AppBridge = () => {
  const store = useStore();
  const projectActions = useProjectActions();
  // Hook functions close over render-time state; handlers always read the latest render's.
  const live = useRef(projectActions);
  live.current = projectActions;

  useEffect(() => {
    const get = store.get;
    const set = store.set;
    const model = () => get(editorContentAtom);

    const needProject = () => {
      if (get(activeProjectFileAtom) === null) bad("No project is open. Create or open one first (projects.create or projects.open).");
    };
    const status = () => {
      const id = get(activeProjectFileAtom);
      return {
        project: id === null ? null : { id, name: get(metadataAtom).name },
        projectTab: get(projectTabAtom),
        resultsTab: get(rightTabAtom),
        leftPanel: get(currentLeftPanelAtom),
        theme: get(themeAtom),
        engine: "connected",
      };
    };
    const showLeft = (panel: string) => {
      if (!get(availableLeftPanelsAtom).includes(panel)) bad(`The "${panel}" panel is not available with the current simulator.`);
      set(currentLeftPanelAtom, panel);
    };
    const simOk = (r: { type: string; message?: string }, what: string) => {
      if (r.type === "cancel") bad(`${what} was cancelled.`);
      if (r.type === "failure") bad(`${what} failed: ${r.message}`);
    };
    const projects = async () =>
      [...(await listProjectsRaw()).entries()]
        .map(([id, m]) => ({ id, name: migrateMetadata(m).name, updated: migrateMetadata(m).updated }))
        .sort((a, b) => b.updated - a.updated);
    const projectResult = () => ({ id: get(activeProjectFileAtom), name: get(metadataAtom).name });

    /** Same steps as useRunExample: load, apply its preset, simulate. */
    const exampleKey = (name: string) =>
      Object.keys(examples).find((k) => k === name || exampleFormattedNames[k].toLowerCase() === name.toLowerCase()) ??
      bad(`No example named "${name}". Use examples.list.`);
    const runExample = async (key: string, simulate = true) => {
      if (!(await set(setModelAtom, { name: exampleFormattedNames[key], content: examples[key] }))) bad(`Example "${key}" failed to load.`);
      const preset = examplePresets[key];
      if (preset) {
        set(timeCourseParametersAtom, preset.parameters);
        if (preset.independentVariable) set(independentVariableAtom, preset.independentVariable);
      }
      if (simulate) await timeCourse();
    };

    const timeCourse = async () => {
      set(projectTabAtom, "Model");
      showLeft("Time Course");
      set(rightTabAtom, "Plotting");
      simOk(await set(simulateTimeCourseAtom), "Time course");
    };

    const createProject = async (name: string | undefined, code: string | undefined, simulate: boolean) => {
      const ok = await live.current.createNewProject(code === undefined ? undefined : { name: name ?? "Untitled", code });
      if (!ok) bad("Could not create the project (another project action was running, or it failed; the app shows the reason).");
      if (code === undefined && name) set(metadataAtom, { ...get(metadataAtom), name }); // File > New, then rename
      set(projectTabAtom, "Model");
      if (simulate) await timeCourse();
      return projectResult();
    };

    const openBiomodel = async (id: string) => {
      const info = (await searchBiomodels(id, 50)).find((b) => b.id.toLowerCase() === id.toLowerCase()) ?? bad(`No BioModels entry with id "${id}".`);
      if (!(await live.current.createNewProjectFromBiomodel(info))) bad(`Could not open ${info.id} (download or SBML conversion failed; the app shows the reason).`);
      set(projectTabAtom, "Model");
      set(rightTabAtom, "Plotting");
      return { ...projectResult(), biomodelsId: info.id };
    };

    const tableOf = (r: SimulationResult | null) => {
      if (r?.type !== "timeCourse") bad("There is no time course result to read.");
      return r.columns;
    };

    // ---------- calibration (same atoms and server calls as DataStep / ParamsStep / RunStep) ----------
    const suggestParams = async () => {
      const r = await nitroCall<{ parameters: FitParameter[] }>("calib.suggestParameters", {}, { model: model() });
      set(problemAtom, { ...get(problemAtom), parameters: r.parameters });
    };
    const fitSummary = ({ trajectories: _t, ...rest }: FitResult) => rest;

    const handlers: Record<string, Handler> = {
      "app.status": async () => status(),

      "projects.list": async () => ({ projects: await projects() }),

      "projects.create": async (a) => {
        const name = arg.str(a, "name");
        const antimony = arg.str(a, "antimony");
        const example = arg.str(a, "example");
        const biomodelsId = arg.str(a, "biomodelsId");
        const simulate = arg.bool(a, "simulate") ?? true;
        if ([antimony, example, biomodelsId].filter((x) => x !== undefined).length > 1) bad("Give at most one of antimony, example, biomodelsId.");
        if (biomodelsId !== undefined) return openBiomodel(biomodelsId);
        if (example !== undefined) {
          const key = exampleKey(example);
          await createProject(name ?? exampleFormattedNames[key], examples[key], false);
          await runExample(key, simulate);
          return projectResult();
        }
        return createProject(name, antimony, simulate);
      },

      "projects.open": async (a) => {
        const id = arg.str(a, "id");
        const name = arg.str(a, "name");
        if (!id && !name) bad("Give id or name.");
        const list = await projects();
        const p = list.find((x) => (id ? x.id === id : x.name.toLowerCase() === name!.toLowerCase())) ?? bad(`No project ${id ? `with id "${id}"` : `named "${name}"`}. Use projects.list.`);
        if (!(await live.current.openProject(p.id as ProjectId))) bad(`Could not open "${p.name}" (the app shows the reason).`);
        set(projectTabAtom, "Model");
        return projectResult();
      },

      "projects.rename": async (a) => {
        const name = arg.str(a, "name", true)!.trim();
        needProject();
        set(metadataAtom, { ...get(metadataAtom), name });
        await set(saveFullProjectAtom);
        return projectResult();
      },

      "projects.delete": async (a) => {
        const id = deleteArgs(a);
        if (!(await projects()).some((p) => p.id === id)) bad(`No project with id "${id}".`);
        if (get(activeProjectFileAtom) === id) await live.current.closeCurrentProject();
        if (!(await live.current.deleteProject(id as ProjectId))) bad("Delete failed (the app shows the reason).");
        return { deleted: id };
      },

      "model.get": async () => ({ antimony: model() }),

      "model.set": async (a) => {
        const antimony = arg.str(a, "antimony", true)!;
        needProject();
        set(projectTabAtom, "Model");
        get(editorActionsDispatcherAtom)?.setText(antimony); // undoable; no editor mounted -> the atom alone sets it
        const r = await set(updateEditorContentAtom, { content: antimony, skipDebounce: true });
        return r.type === "failure" ? { ok: false, errors: [r.message] } : { ok: r.type === "success" };
      },

      "examples.list": async () => ({ examples: Object.keys(examples).map((k) => exampleFormattedNames[k]) }),

      "examples.load": async (a) => {
        const key = exampleKey(arg.str(a, "name", true)!);
        if (get(activeProjectFileAtom) === null) await createProject(exampleFormattedNames[key], examples[key], false);
        await runExample(key);
        return { name: exampleFormattedNames[key] };
      },

      "biomodels.search": async (a) => ({
        results: (await searchBiomodels(arg.str(a, "query", true)!, 20)).map((b) => ({ id: b.id, name: b.name })),
      }),

      "biomodels.open": async (a) => openBiomodel(arg.str(a, "id", true)!),

      "ui.show": async (a) => {
        const projectTab = arg.oneOf(a, "projectTab", PROJECT_TABS);
        const resultsTab = arg.oneOf(a, "resultsTab", RESULTS_TABS);
        const leftPanel = arg.str(a, "leftPanel");
        const sliders = arg.bool(a, "sliders");
        const chat = arg.bool(a, "chat");
        const theme = arg.oneOf(a, "theme", [...THEMES, "Automatic", "System"]);
        if (projectTab) {
          if (projectTab !== "Model") needProject();
          set(projectTabAtom, projectTab);
        }
        if (resultsTab) set(rightTabAtom, resultsTab);
        if (leftPanel) showLeft(leftPanel);
        if (sliders !== undefined) set(currentBottomPanelAtom, sliders ? "Sliders" : null);
        if (chat !== undefined) set(chatOpenAtom, chat);
        if (theme) set(themeOptionAtom, theme === "System" ? "Automatic" : theme);
        return status();
      },

      "sim.timeCourse": async (a) => {
        needProject();
        const prev = get(timeCourseParametersAtom);
        const startTime = arg.num(a, "start") ?? prev.startTime;
        const endTime = arg.num(a, "end") ?? prev.endTime;
        const numberOfPoints = arg.int(a, "points", 2) ?? prev.numberOfPoints;
        const stochastic = arg.bool(a, "stochastic");
        const seed = arg.int(a, "seed", 0);
        const replicates = arg.int(a, "replicates", 1);
        const selections = a.selections;
        if (selections !== undefined && !(Array.isArray(selections) && selections.every((s) => typeof s === "string"))) bad('Argument "selections" must be a list of names.');
        if (!(endTime > startTime)) bad("end must be greater than start.");
        if (stochastic && !get(simulatorAtom).capabilities.canRunStochastic) bad("The current simulator cannot run stochastic simulations.");
        const st =
          stochastic === false ? undefined
          : stochastic || prev.stochastic ? { seed: seed ?? prev.stochastic?.seed ?? 0, replicates: replicates ?? prev.stochastic?.replicates ?? 1 }
          : undefined;
        // Written into the Time Course form, as if typed there.
        set(timeCourseParametersAtom, { ...prev, startTime, endTime, numberOfPoints, stochastic: st });
        await timeCourse();
        let cols = tableOf(get(simulationResultAtom));
        if (selections) {
          const want = new Set(selections as string[]);
          const missing = [...want].filter((s) => !cols.some((c) => c.title === s));
          if (missing.length) bad(`Not in the result: ${missing.join(", ")}. Columns are: ${cols.map((c) => c.title).join(", ")}.`);
          cols = cols.filter((c, i) => i === 0 || want.has(c.title));
        }
        const rows = (cols[0]?.values ?? []).map((_, i) => cols.map((c) => c.values[i]));
        return { columns: cols.map((c) => c.title), ...capRows(rows), plotted: true };
      },

      "sim.steadyState": async () => {
        needProject();
        set(projectTabAtom, "Model");
        showLeft("Steady State");
        simOk(await set(computeSteadyStateAtom), "Steady state");
        set(rightTabAtom, "Steady State");
        const r = get(simulationResultAtom);
        if (r?.type !== "steadyState") bad("Steady state produced no result.");
        const { concentrations, eigenValues, fluxControl, concentrationControl, elasticities, jacobian } = r;
        return { concentrations, eigenValues, fluxControl, concentrationControl, elasticities, jacobian };
      },

      "sim.scan": async (a) => {
        needProject();
        const parameter = arg.str(a, "parameter", true)!;
        const min = arg.num(a, "start", true)!;
        const max = arg.num(a, "end", true)!;
        const numberOfValues = arg.int(a, "points", 1, true)!;
        const log = arg.bool(a, "log") ?? false;
        const mode = arg.oneOf(a, "mode", ["timeCourse", "steadyState"] as const, true)!;
        const measure = arg.str(a, "measure");
        if (numberOfValues > 200) bad("points must be at most 200 scan values.");
        if (log && !(min > 0 && max > 0)) bad("A log scan needs start and end > 0.");
        const v = get(variablesMapAtom).get(parameter);
        if (v?.type !== "settable") bad(`"${parameter}" is not a settable model value.`);
        set(parameterScanOptionsAtom, {
          ...get(parameterScanOptionsAtom),
          mode, varyingParameter: parameter, min, max, numberOfValues, useLogarithmicDistribution: log, useNumberList: false,
        });
        set(projectTabAtom, "Model");
        showLeft("Parameter Scan");
        set(rightTabAtom, "Plotting");
        simOk(await set(runParameterScanAtom), "Parameter scan");
        const r = get(simulationResultAtom);
        if (r?.type !== "parameterScan") bad("Parameter scan produced no result.");
        if (r.mode === "steadyState") {
          const names = r.scans[0]?.concentrations.map((c) => c.name) ?? [];
          if (measure && !names.includes(measure)) bad(`"${measure}" is not a steady-state concentration. Options: ${names.join(", ")}.`);
          const keep = measure ? [measure] : names;
          const rows = r.scans.map((s) => [s.parameterValue, ...keep.map((n) => s.concentrations.find((c) => c.name === n)?.value ?? null)]);
          return { columns: [parameter, ...keep], ...capRows(rows) };
        }
        // Time-course scan, long format: one row per (scan value, time point).
        const titles = r.scans[0]?.columns.map((c) => c.title) ?? [];
        if (measure && !titles.includes(measure)) bad(`"${measure}" is not in the result. Columns are: ${titles.join(", ")}.`);
        const keep = titles.filter((t, i) => i === 0 || !measure || t === measure);
        const rows = r.scans.flatMap((s) =>
          (s.columns[0]?.values ?? []).map((_, i) => [s.parameterValue, ...keep.map((t) => s.columns.find((c) => c.title === t)?.values[i] ?? null)]),
        );
        return { columns: [parameter, ...keep], ...capRows(rows) };
      },

      "sliders.set": async (a) => {
        needProject();
        const values = a.values;
        if (!values || typeof values !== "object" || Array.isArray(values)) bad('Argument "values" must be an object like {"k1": 0.5}.');
        const vars = get(variablesMapAtom);
        const states = { ...get(variableSliderStatesAtom) };
        for (const [id, value] of Object.entries(values as Record<string, unknown>)) {
          if (typeof value !== "number" || !Number.isFinite(value)) bad(`Slider value for "${id}" must be a finite number.`);
          const v = vars.get(id);
          if (v?.type !== "settable") bad(`"${id}" is not a settable model value, so it has no slider.`);
          const s = states[id] ?? getInitialSliderState(v as SettableVariable);
          const n = value as number;
          states[id] = { ...s, value: n, min: Math.min(s.min, n), max: Math.max(s.max, n) };
        }
        // Sliders only drive the simulation while the panel is open (areSlidersActiveAtom).
        set(currentBottomPanelAtom, "Sliders");
        set(variableSliderStatesAtom, states);
        set(projectTabAtom, "Model");
        set(rightTabAtom, get(simulationResultAtom)?.type === "steadyState" ? "Steady State" : "Plotting");
        // Same choice as slider.ts _setSlidersAndSimulateAtom: re-run whatever kind of result is showing.
        const kind = get(simulationResultAtom)?.type;
        const r = kind === "steadyState" ? await set(computeSteadyStateAtom) : kind === "parameterScan" ? await set(runParameterScanAtom) : await set(simulateTimeCourseAtom);
        simOk(r, "Re-simulation");
        return { values: Object.fromEntries(Object.entries(states).map(([k, s]) => [k, s.value])), plotted: true };
      },

      "sliders.copyToModel": async () => {
        needProject();
        const vars = get(variablesMapAtom);
        const preset = Object.fromEntries(Object.entries(get(variableSliderStatesAtom)).filter(([k]) => vars.has(k)).map(([k, s]) => [k, s.value]));
        if (!Object.keys(preset).length) bad("Every slider is at its model value. Move one first (sliders.set).");
        const dispatcher = get(editorActionsDispatcherAtom) ?? bad("The model editor is not ready.");
        set(projectTabAtom, "Model");
        const before = model();
        dispatcher.addPresetAsComment("Unnamed", preset); // same as the "Copy Slider Values to Model" button
        // ponytail: the editor pushes its text through a 200 ms debounce; poll up to 2 s for it to land.
        for (let i = 0; i < 20 && model() === before; i++) await new Promise((r) => setTimeout(r, 100));
        if (model() === before) bad("The editor did not report the change in time; check the Model tab.");
        return { antimony: model() };
      },

      "calibrate.import": async (a) => {
        needProject();
        const csv = arg.str(a, "csv", true)!;
        const filename = arg.str(a, "name") ?? "data.csv";
        set(projectTabAtom, "Calibrate");
        set(stepAtom, "Data");
        const parsed = await nitroCall<ParsedData>("calib.parseData", { filename, text: csv }, { model: model() });
        let mapping: MappingSuggestion[];
        try {
          const res = await nitroCall<{ mappings: MappingSuggestion[] }>("calib.suggestMapping", { columns: parsed.columns }, { model: model() });
          const byCol = new Map(res.mappings.map((m) => [m.column, m]));
          mapping = parsed.columns.map((c) => byCol.get(c) ?? { column: c, target: null, confidence: 0, reason: "no suggestion" });
        } catch (e) {
          mapping = parsed.columns.map((c) => ({ column: c, target: null, confidence: 0, reason: `suggestion unavailable: ${errorOf(e)}` }));
        }
        // Same commit as DataStep's commitDatasetsAtom: datasets and problem.experiments never drift.
        const prev = get(datasetsAtom);
        let n = prev.length + 1;
        while (prev.some((d) => d.id === `exp${n}`)) n++;
        const entry: DatasetEntry = { id: `exp${n}`, filename, original: parsed, transforms: [], mapping, conditions: {} };
        const next = [...prev, entry];
        set(datasetsAtom, next);
        set(problemAtom, { ...get(problemAtom), experiments: next.map(buildExperiment) });
        const exp = buildExperiment(entry);
        return {
          experiment: { id: exp.id, timePoints: exp.time.length, observables: Object.fromEntries(Object.entries(exp.observables).map(([k, o]) => [k, o.expr])), notes: parsed.notes },
          mapping,
        };
      },

      "calibrate.parameters": async (a) => {
        needProject();
        set(projectTabAtom, "Calibrate");
        set(stepAtom, "Parameters");
        if (get(problemAtom).parameters.length === 0) await suggestParams();
        const patches = a.parameters;
        if (patches !== undefined) {
          if (!Array.isArray(patches)) bad('Argument "parameters" must be a list.');
          let params = get(problemAtom).parameters;
          for (const p of patches as Args[]) {
            if (!p || typeof p !== "object") bad('Each entry of "parameters" must be an object like {"id": "k1", "fit": true}.');
            const id = arg.str(p, "id", true)!;
            if (!params.some((q) => q.id === id)) bad(`"${id}" is not a fittable parameter. Options: ${params.map((q) => q.id).join(", ")}.`);
            const patch: Partial<FitParameter> = {};
            const fit = arg.bool(p, "fit");
            const lower = arg.num(p, "lower");
            const upper = arg.num(p, "upper");
            const value = arg.num(p, "value");
            const scale = arg.oneOf(p, "scale", ["lin", "log10"] as const);
            if (fit !== undefined) patch.fit = fit;
            if (lower !== undefined) patch.lower = lower;
            if (upper !== undefined) patch.upper = upper;
            if (value !== undefined) patch.value = value;
            if (scale) patch.scale = scale;
            params = params.map((q) => (q.id === id ? editParam(q, patch) : q));
          }
          set(problemAtom, { ...get(problemAtom), parameters: params });
        }
        return { parameters: get(problemAtom).parameters };
      },

      "calibrate.run": async (a, progress, signal) => {
        needProject();
        const preset = arg.oneOf(a, "preset", Object.keys(PRESETS) as PresetName[]);
        const method = arg.oneOf(a, "method", METHODS);
        const objective = arg.oneOf(a, "objective", OBJECTIVES);
        if (get(runningAtom)) bad("A fit is already running in the Calibrate tab.");
        set(projectTabAtom, "Calibrate");
        if (get(problemAtom).parameters.length === 0) await suggestParams();
        let problem = get(problemAtom);
        if (preset) problem = applyPreset(problem, preset);
        if (method) problem = { ...problem, method };
        if (objective) problem = { ...problem, objective };
        set(problemAtom, problem);
        if (!problem.experiments.length) bad("No data imported. Use calibrate.import first.");
        const nFit = problem.parameters.filter((p) => p.fit).length;
        if (!nFit) bad("No parameter is selected for fitting. Use calibrate.parameters.");
        set(stepAtom, "Run");
        const controller = new AbortController();
        set(runningAtom, controller); // the Run step's Cancel button aborts this fit too
        signal.addEventListener("abort", () => controller.abort(), { once: true });
        set(progressAtom, []);
        set(runLogAtom, []);
        const say = (line: string) => set(runLogAtom, (l) => [...l, `${new Date().toLocaleTimeString()}  ${line}`]);
        let buffer: FitProgress[] = [];
        const flush = () => {
          if (buffer.length) {
            const b = buffer;
            buffer = [];
            set(progressAtom, (p) => [...p, ...b]);
            progress(b.at(-1) as unknown as Record<string, unknown>);
          }
        };
        const timer = setInterval(flush, 200);
        try {
          const v = await nitroCall<{ ok: boolean; errors: string[]; warnings: string[] }>("calib.validate", { problem }, { model: model() });
          v.warnings.forEach((w) => say(`warning: ${w}`));
          if (!v.ok) {
            v.errors.forEach((e) => say(`error: ${e}`));
            bad(`Fit not started: ${v.errors.join("; ")}`);
          }
          // RunStep's rule: per-point SDs in the data make weighted least squares the objective unless one was chosen.
          const hasSd = problem.experiments.some((e) => Object.values(e.observables).some((o) => o.sd?.some((x) => x != null && x > 0)));
          const fitProblem = hasSd && problem.objective === "sse" && !objective ? { ...problem, objective: "wlsq" as const } : problem;
          if (fitProblem !== problem) {
            set(problemAtom, fitProblem);
            say("Your data has standard deviations, so the fit uses weighted least squares (choose another objective under Advanced).");
          }
          say(`Started ${fitProblem.method}, ${nFit} parameters, objective ${fitProblem.objective} (requested by the AI assistant).`);
          const result = await nitroCall<FitResult>("calib.fit", { problem: fitProblem }, { model: model(), signal: controller.signal, onProgress: (p) => buffer.push(p as FitProgress) });
          flush();
          set(progressAtom, (p) => [...p, { iter: (p.at(-1)?.iter ?? 0) + 1, best: result.cost, evals: result.nEvals }]);
          say(`${result.status}: ${result.message} (cost ${result.cost}, ${result.nEvals} evaluations, ${result.nFailures} failed simulations, ${result.runtimeSec.toFixed(1)} s)`);
          const id = get(runsAtom).length;
          set(runsAtom, (runs) => [...runs, { id, problem: fitProblem, result }]);
          set(selectedRunAtom, id);
          set(stepAtom, "Results");
          return { run: id, objective: fitProblem.objective, ...fitSummary(result) };
        } catch (e) {
          flush();
          if (!(e instanceof BridgeError)) say(`Failed: ${errorOf(e)}`);
          throw e;
        } finally {
          clearInterval(timer);
          set(runningAtom, null);
        }
      },

      "calibrate.apply": async (a) => {
        needProject();
        const runs = get(runsAtom);
        const id = arg.int(a, "run", 0) ?? get(selectedRunAtom) ?? runs.at(-1)?.id;
        const run = runs.find((r) => r.id === id) ?? bad(runs.length ? `No run #${id}. Runs: ${runs.map((r) => r.id).join(", ")}.` : "No calibration run yet. Use calibrate.run.");
        if (run.result.status === "failed" || !run.result.antimony) bad(`Run #${run.id} failed or returned no fitted model, so there is nothing to apply.`);
        set(projectTabAtom, "Model");
        const r = await set(updateEditorContentAtom, { content: run.result.antimony });
        if (r.type === "failure") bad(`Applied, but the model failed to load: ${r.message}`);
        return { antimony: model() };
      },

      "validate.run": async (a, progress, signal) => {
        needProject();
        let tools = a.tools;
        if (tools !== undefined && !(Array.isArray(tools) && tools.every((t) => typeof t === "string"))) bad('Argument "tools" must be a list of tool ids.');
        const csv = arg.str(a, "csv");
        let data = null;
        try {
          data = csv?.trim() ? parseValData(csv) : null;
        } catch (e) {
          bad(`Could not read csv: ${errorOf(e)}`);
        }
        set(projectTabAtom, "Validate");
        const all = (await nitroCall<{ tools: { id: string }[] }>("val.tools", {})).tools.map((t) => t.id);
        const unknown = ((tools as string[] | undefined) ?? []).filter((t) => !all.includes(t));
        if (unknown.length) bad(`Unknown validation tools: ${unknown.join(", ")}. Installed: ${all.join(", ")}.`);
        tools ??= all;
        const r = await nitroCall<{ reports: Report[]; cancelled?: boolean }>("val.runAll", { tools, data }, {
          model: model(),
          signal,
          onProgress: (p) => progress(p as Record<string, unknown>),
        });
        set(reportsAtom, r.reports);
        return { reports: r.reports, ...(r.cancelled ? { cancelled: true } : {}) };
      },

      "pathway.graph": async () => {
        needProject();
        set(projectTabAtom, "Pathway");
        const base = get(pathwayPendingAtom)?.antimony ?? model();
        return nitroCall<PathwayGraph>("pathway.graph", { antimony: base }, { model: base });
      },

      "pathway.edit": async (a) => {
        needProject();
        if (!Array.isArray(a.ops) || !a.ops.length) bad('Argument "ops" must be a non-empty list of edit operations.');
        set(projectTabAtom, "Pathway");
        const base = get(pathwayPendingAtom)?.antimony ?? model();
        const r = await nitroCall<EditResult>("pathway.edit", { antimony: base, ops: a.ops }, { model: base });
        // Pending in the Pathway tab, exactly like an edit made on the board: nothing reaches the editor until Apply.
        set(pathwayPendingAtom, { antimony: r.antimony, validation: r.validation ?? null, source: "ai" });
        return { diff: r.diff, validation: r.validation };
      },

      "pathway.apply": async () => {
        needProject();
        const pending = get(pathwayPendingAtom) ?? bad("No pending pathway edit. Use pathway.edit first.");
        set(projectTabAtom, "Model");
        const r = await set(updateEditorContentAtom, { content: pending.antimony });
        set(pathwayPendingAtom, null);
        if (r.type === "failure") bad(`Applied, but the model failed to load: ${r.message}`);
        return { antimony: model() };
      },

      "scripts.list": async () => {
        needProject();
        set(projectTabAtom, "Scripts");
        return nitroCall("script.files", { project: String(get(activeProjectFileAtom)) });
      },

      "scripts.save": async (a) => {
        needProject();
        const name = arg.str(a, "name", true)!;
        const code = arg.str(a, "code", true)!;
        set(projectTabAtom, "Scripts");
        return nitroCall("script.save", { project: String(get(activeProjectFileAtom)), name, code });
      },

      "scripts.read": async (a) => {
        needProject();
        set(projectTabAtom, "Scripts");
        return nitroCall("script.read", { project: String(get(activeProjectFileAtom)), name: arg.str(a, "name", true)! });
      },

      "scripts.run": async (a, progress, signal) => {
        needProject();
        const project = String(get(activeProjectFileAtom));
        let name = arg.str(a, "name");
        let code = arg.str(a, "code");
        if (code === undefined) {
          if (!name) bad("Give code, or the name of a saved script.");
          const f = await nitroCall<{ text?: string }>("script.read", { project, name });
          code = f.text ?? bad(`"${name}" is not a readable text file.`);
        }
        name ??= "ai_script.py";
        set(projectTabAtom, "Scripts");
        set(consoleAtom, [{ stream: "info", text: `Running ${name} (requested by the AI assistant)\n` }]);
        set(proposalAtom, null);
        set(publishedAtom, false);
        let output = "";
        const r = await nitroCall<ScriptResult>("script.run", { code, project, name }, {
          model: model(),
          timeoutMs: 600_000,
          signal,
          onProgress: (p) => {
            const line = p as { stream: "stdout" | "stderr"; text: string };
            set(consoleAtom, (l) => [...l, line]);
            if (output.length < MAX_OUTPUT) output += line.text;
            progress(line);
          },
        });
        set(consoleAtom, (l) => [...l, { stream: "info", text: r.cancelled ? "Stopped.\n" : `Exited with code ${r.exitCode}.\n` }]);
        if (r.publish) {
          set(simulationResultAtom, toTimeCourse(r.publish));
          set(publishedAtom, true);
          set(rightTabAtom, "Plotting");
        }
        // A model the script proposes waits for the user's Apply button in the Scripts tab.
        if (r.model !== undefined) set(proposalAtom, r.model);
        return {
          exitCode: r.exitCode,
          cancelled: r.cancelled,
          output: output.length > MAX_OUTPUT ? `${output.slice(0, MAX_OUTPUT)}\n… output truncated at ${MAX_OUTPUT} characters` : output,
          ...(r.publish ? { published: { columns: r.publish.columns, ...capRows(r.publish.rows) } } : {}),
          ...(r.model !== undefined ? { modelProposal: "The script proposed a new model; it waits for the user's Apply in the Scripts tab." } : {}),
        };
      },

      export: async (a) => {
        needProject();
        const kind = arg.oneOf(a, "kind", Object.keys(EXPORT_EXT) as (keyof typeof EXPORT_EXT)[], true)!;
        const filename = `${get(metadataAtom).name}.${EXPORT_EXT[kind]}`;
        if (kind === "antimony") return { filename, text: model() };
        if (kind === "csv") return { filename, text: convertColumnsToCsv(tableOf(get(simulationResultAtom))) };
        // Same handlers and payload as the Export menu (nitro/export/logic.ts exportModel).
        const out = await nitroCall<Record<string, string>>(`export.${kind}`, get(timeCourseParametersAtom), { model: model() });
        return kind === "omex" ? { filename, base64: out.omex } : { filename, text: out[kind] };
      },
    };

    // One action at a time, like one person at one keyboard.
    let queue: Promise<unknown> = Promise.resolve();
    const running = new Map<number, AbortController>(); // callId -> abort for {bridge, cancel}
    return startBridge((push) => {
      const call = push.bridge;
      if ("cancel" in push) return running.get(call)?.abort();
      const controller = new AbortController();
      running.set(call, controller);
      queue = queue.then(async () => {
        // Simulations have their own cancel (the Cancel button's atom); calibrate/validate/scripts use the signal.
        const stopSim = () => set(cancelSimulationAtom);
        controller.signal.addEventListener("abort", stopSim);
        const reply = await dispatch(handlers, push.action, push.args, (p) => bridgeSend("bridge.progress", { call, progress: p }), controller.signal);
        controller.signal.removeEventListener("abort", stopSim);
        running.delete(call);
        bridgeSend("bridge.reply", { call, ...reply });
      });
    });
  }, [store]);

  return null;
};

export default AppBridge;
