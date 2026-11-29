/**
 * App side of the bridge (docs/CONTRACTS.md, "App bridge"): the engine server pushes `{bridge, action, args}`,
 * this runs the action with the same atoms and hooks the buttons use, shows the relevant tab, and replies.
 * Mounted once inside AppContent; renders nothing.
 */
import { useEffect, useRef } from "react";
import { useStore } from "jotai";

import { bridgeSend, nitroCall, startBridge } from "@/nitro/engine";
import { activeProjectFileAtom, metadataAtom, useProjectActions } from "@/globals/project";
import { uniqueName } from "@/features/formatUtils";
import { saveFullProjectAtom } from "@/globals/saving";
import { editorContentAtom, variablesMapAtom } from "@/globals/model";
import { setModelTextAtom, undoModelTextAtom } from "@/nitro/workspaces/modelText";
import { cancelSimulationAtom, computeSteadyStateAtom, runParameterScanAtom, simulateTimeCourseAtom, simulationResultAtom } from "@/globals/simulation";
import { parameterScanOptionsAtom, timeCourseParametersAtom } from "@/globals/settings";
import { availableLeftPanelsAtom, currentBottomPanelAtom, currentLeftPanelAtom } from "@/globals/layout";
import { copySlidersToModelAtom, resetSlidersAndSimulateAtom, setSliderValuesAndSimulateAtom, variableSliderStatesAtom } from "@/globals/slider";
import { editorActionsDispatcherAtom } from "@/globals/editorActions";
import { simulatorAtom } from "@/globals/simulator";
import { themeAtom, themeOptionAtom } from "@/globals/appearance";
import { THEMES } from "@/features/theme";
import { listProjectsRaw } from "@/features/db";
import { migrateMetadata, type ProjectId } from "@/features/savedData";
import { examples, exampleFormattedNames } from "@/features/examples";
import { searchBiomodels } from "@/features/biomodels";
import { fetchExport } from "@/nitro/export/logic";
import { loadExampleAtom } from "@/app/exampleCommands";
import { convertColumnsToCsv } from "@/features/csv";
import type { SimulationResult } from "@/features/simulation/Simulator";
import { chatOpenAtom, projectTabAtom, rightTabAtom } from "@/nitro/shell/state";
import { datasetsAtom, problemAtom, runningAtom, stepAtom } from "@/nitro/calibration/state";
import {
  applyRunAtom, excludeRowAtom, exportRunAtom, importDatasetAtom, removeDatasetAtom, renameDatasetAtom, runFitAtom, setConditionAtom,
  setMappingAtom, setMissingPolicyAtom, suggestParametersAtom, undoTransformAtom,
} from "@/nitro/calibration/commands";
import { buildExperiment, T } from "@/nitro/calibration/data/dataset";
import { applyPreset } from "@/nitro/calibration/RunStep";
import { editParam } from "@/nitro/calibration/ParamsStep";
import type { FitParameter } from "@/nitro/calibration/types";
import { parseData as parseValData } from "@/nitro/validation/logic";
import { runValidationAtom } from "@/nitro/validation/commands";
import { applyPathwayAtom, discardPathwayAtom, pathwayBaseAtom, pathwayPendingAtom, stagePathwayEditAtom } from "@/nitro/pathway/commands";
import type { Op, PathwayGraph } from "@/nitro/pathway/logic";
import { applyProposalAtom, deleteScriptAtom, discardProposalAtom, proposalAtom, runAtom, runScriptAtom, saveScriptAtom } from "@/nitro/scripts/commands";
import { BridgeError, ENUMS, EXPORT_EXT, arg, capRows, deleteArgs, dispatch, type Args, type Handler } from "./actions";

const MAX_OUTPUT = 20_000;

const bad: (msg: string) => never = (msg) => {
  throw new BridgeError(msg);
};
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

    const exampleKey = (name: string) =>
      Object.keys(examples).find((k) => k === name || exampleFormattedNames[k].toLowerCase() === name.toLowerCase()) ??
      bad(`No example named "${name}". Use examples.list.`);
    const showTimeCourse = () => {
      set(projectTabAtom, "Model");
      showLeft("Time Course");
      set(rightTabAtom, "Plotting");
    };
    const timeCourse = async () => {
      showTimeCourse();
      simOk(await set(simulateTimeCourseAtom), "Time course");
    };
    /** The Examples panel's Run: model, preset, then a time course. */
    const runExample = async (key: string, simulate = true) => {
      if (simulate) showTimeCourse();
      const r = await set(loadExampleAtom, key, simulate);
      if (!r.loaded) bad(`Example "${key}" failed to load.`);
      if (r.simulation) simOk(r.simulation, "Time course");
      return r.replaced;
    };

    const afterCreate = async (ok: boolean, simulate: boolean) => {
      if (!ok) bad("Could not create the project (another project action was running, or it failed; the app shows the reason).");
      set(projectTabAtom, "Model");
      if (simulate) await timeCourse();
      return projectResult();
    };
    const createProject = async (name: string | undefined, code: string | undefined, simulate: boolean) => {
      const ok = await live.current.createNewProject(code === undefined ? undefined : { name: name ?? uniqueName("Untitled", (await projects()).map((p) => p.name)), code });
      if (ok && code === undefined && name) set(metadataAtom, { ...get(metadataAtom), name }); // File > New, then rename
      return afterCreate(ok, simulate);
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

    /** Whether the new model text compiled, in model.set's `{ok, errors?}` shape. */
    const loaded = (r: { type: string; message?: string }) => (r.type === "failure" ? { ok: false, errors: [r.message] } : { ok: r.type === "success" });
    /** Show the sliders and the result tab, then run a slider command (it re-runs whatever result is showing). */
    const resimulate = async (run: () => Promise<{ type: string; message?: string }>) => {
      set(currentBottomPanelAtom, "Sliders"); // sliders only drive the simulation while the panel is open
      set(projectTabAtom, "Model");
      set(rightTabAtom, get(simulationResultAtom)?.type === "steadyState" ? "Steady State" : "Plotting");
      simOk(await run(), "Re-simulation");
    };
    const sliderValues = () => Object.fromEntries(Object.entries(get(variableSliderStatesAtom)).map(([k, s]) => [k, s.value]));
    const stringList = (v: unknown, k: string) =>
      v === undefined ? undefined : Array.isArray(v) && v.every((s) => typeof s === "string") ? v : bad(`Argument "${k}" must be a list of names.`);


    const handlers: Record<string, Handler> = {
      "app.status": () => Promise.resolve(status()),

      "projects.list": async () => ({ projects: await projects() }),

      "projects.create": async (a) => {
        const name = arg.str(a, "name");
        const antimony = arg.str(a, "antimony");
        const example = arg.str(a, "example");
        const biomodelsId = arg.str(a, "biomodelsId");
        const sbml = arg.str(a, "sbml");
        const simulate = arg.bool(a, "simulate") ?? true;
        if ([antimony, example, biomodelsId, sbml].filter((x) => x !== undefined).length > 1) bad("Give at most one of antimony, sbml, example, biomodelsId.");
        if (biomodelsId !== undefined) return openBiomodel(biomodelsId);
        if (example !== undefined) {
          const key = exampleKey(example);
          await createProject(name ?? exampleFormattedNames[key], examples[key], false);
          await runExample(key, simulate);
          return projectResult();
        }
        if (sbml !== undefined) {
          let ok: boolean;
          try {
            ok = await live.current.createProjectFromModelText(name ?? "Imported model", sbml, true, true); // File > Import File
          } catch (e) {
            bad(`Could not convert the SBML: ${errorOf(e)}`);
          }
          return afterCreate(ok!, simulate);
        }
        return createProject(name, antimony, simulate);
      },

      "projects.open": async (a) => {
        const id = arg.str(a, "id");
        const name = arg.str(a, "name");
        if (!id && !name) bad("Give id or name.");
        const list = await projects();
        const p = list.find((x) => (id ? x.id === id : x.name.toLowerCase() === name!.toLowerCase())) ?? bad(`No project ${id ? `with id "${id}"` : `named "${name}"`}. Use projects.list.`);
        if (!(await live.current.openProject(p.id))) bad(`Could not open "${p.name}" (the app shows the reason).`);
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
        if (get(activeProjectFileAtom) === id && !(await live.current.closeCurrentProject())) bad("The project could not be saved, so it is still open (the app shows why).");
        if (!(await live.current.deleteProject(id as ProjectId))) bad("Delete failed (the app shows the reason).");
        return { deleted: id };
      },

      "projects.close": async () => {
        needProject();
        const closed = projectResult();
        // File > Close Project: saves first, nothing is deleted
        if (!(await live.current.closeCurrentProject())) bad("The project could not be saved, so it is still open (the app shows why).");
        return { closed };
      },

      "model.get": () => Promise.resolve({ antimony: model() }),

      "model.set": async (a) => {
        const antimony = arg.str(a, "antimony", true)!;
        needProject();
        set(projectTabAtom, "Model");
        const r = await set(setModelTextAtom, antimony); // one undoable edit, like typing it
        return loaded(r);
      },

      "model.undo": async (a) => {
        needProject();
        const redo = arg.bool(a, "redo") ?? false;
        if (!get(editorActionsDispatcherAtom)) bad("The model editor is not ready.");
        set(projectTabAtom, "Model");
        const r = (await set(undoModelTextAtom, redo)) ?? bad(`Nothing to ${redo ? "redo" : "undo"} in the model editor.`);
        return { antimony: r.antimony, ...loaded(r.result) };
      },

      "examples.list": () => Promise.resolve({ examples: Object.keys(examples).map((k) => exampleFormattedNames[k]) }),

      "examples.load": async (a) => {
        const key = exampleKey(arg.str(a, "name", true)!);
        if (get(activeProjectFileAtom) === null) await createProject(exampleFormattedNames[key], examples[key], false);
        const replaced = await runExample(key);
        // one undoable edit, like model.set: say so, so an AI can put the user's model back
        return { name: exampleFormattedNames[key], ...(replaced && { note: "Replaced the open project's model; model.undo brings it back." }) };
      },

      "biomodels.search": async (a) => ({
        results: (await searchBiomodels(arg.str(a, "query", true)!, 20)).map((b) => ({ id: b.id, name: b.name })),
      }),

      "biomodels.open": async (a) => openBiomodel(arg.str(a, "id", true)!),

      "ui.show": (a) => {
        const projectTab = arg.oneOf(a, "projectTab", ENUMS.projectTabs);
        const resultsTab = arg.oneOf(a, "resultsTab", ENUMS.resultsTabs);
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
        return Promise.resolve(status());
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
          const want = new Set(selections);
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
        const mode = arg.oneOf(a, "mode", ENUMS.simModes, true)!;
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
        for (const [id, value] of Object.entries(values as Record<string, unknown>)) {
          if (typeof value !== "number" || !Number.isFinite(value)) bad(`Slider value for "${id}" must be a finite number.`);
          if (vars.get(id)?.type !== "settable") bad(`"${id}" is not a settable model value, so it has no slider.`);
        }
        await resimulate(() => set(setSliderValuesAndSimulateAtom, values as Record<string, number>)); // like dragging them
        return { values: sliderValues(), plotted: true };
      },

      "sliders.reset": async (a) => {
        needProject();
        const ids = stringList(a.ids, "ids");
        const vars = get(variablesMapAtom);
        const bogus = (ids ?? []).filter((id) => vars.get(id)?.type !== "settable");
        if (bogus.length) bad(`Not settable model values, so they have no slider: ${bogus.join(", ")}.`);
        // Reset all = the panel's "Reset every slider"; per id = that slider back to its model value.
        await resimulate(() => set(resetSlidersAndSimulateAtom, ids));
        return { values: sliderValues(), plotted: true };
      },

      "sliders.copyToModel": async () => {
        needProject();
        set(projectTabAtom, "Model");
        const r = (await set(copySlidersToModelAtom)) ?? bad("Every slider is at its model value. Move one first (sliders.set)."); // the button; undoable
        return { antimony: model(), ...loaded(r.result) };
      },

      "calibrate.import": async (a) => {
        needProject();
        const csv = arg.str(a, "csv", true)!;
        const filename = arg.str(a, "name") ?? "data.csv";
        set(projectTabAtom, "Calibrate");
        set(stepAtom, "Data");
        const entry = await set(importDatasetAtom, { filename, payload: { text: csv } }); // the Data step's Paste / Import
        const exp = buildExperiment(entry);
        return {
          experiment: { id: exp.id, timePoints: exp.time.length, observables: Object.fromEntries(Object.entries(exp.observables).map(([k, o]) => [k, o.expr])), notes: entry.original.notes },
          mapping: entry.mapping,
        };
      },

      "calibrate.data": (a) => {
        needProject();
        set(projectTabAtom, "Calibrate");
        set(stepAtom, "Data");
        const listing = () => ({
          experiments: get(datasetsAtom).map((d) => ({
            id: d.id, filename: d.filename, timePoints: buildExperiment(d).time.length,
            mapping: d.mapping.map(({ column, target }) => ({ column, target })), conditions: d.conditions,
            transforms: d.transforms.map((t) => t.detail),
          })),
        });
        const remove = arg.bool(a, "remove") ?? false;
        const undo = arg.bool(a, "undo") ?? false;
        const rename = arg.str(a, "rename");
        const missing = arg.oneOf(a, "missing", [T.keepGaps, T.dropMissingRows] as const);
        const { mapping, conditions, exclude } = a;
        const isMap = (v: unknown) => v !== undefined && (v === null || typeof v !== "object" || Array.isArray(v));
        if (isMap(mapping)) bad('Argument "mapping" must be an object like {"S1_obs": "S1"} (null unmaps a column).');
        if (isMap(conditions)) bad('Argument "conditions" must be an object like {"init([S1])": 5} (null removes an override).');
        if (exclude !== undefined && !(Array.isArray(exclude) && exclude.every((i) => Number.isInteger(i)))) bad('Argument "exclude" must be a list of row numbers (0-based).');
        const edits = [mapping, conditions, exclude, missing, rename].some((v) => v !== undefined) || undo;
        const id = arg.str(a, "id");
        if (id === undefined) {
          if (remove || edits) bad('Give "id" of the experiment to change.');
          return Promise.resolve(listing());
        }
        if (!get(datasetsAtom).some((d) => d.id === id)) bad(`No experiment "${id}". Experiments: ${get(datasetsAtom).map((d) => d.id).join(", ") || "none"}.`);
        if (remove) {
          if (edits) bad("remove cannot be combined with other changes.");
          deleteArgs(a, "id", `experiment "${id}"`); // the imported data is gone (import it again to undo)
          set(removeDatasetAtom, id); // Remove experiment
          return Promise.resolve({ removed: id, ...listing() });
        }
        // All or nothing, like one form: the same commands the Data step's controls call, rolled back on any error.
        const before = { datasets: get(datasetsAtom), problem: get(problemAtom) };
        try {
          if (undo && !set(undoTransformAtom, id)) bad(`Experiment ${id} has no transform to undo.`); // the Transforms Undo
          for (const [col, target] of Object.entries((mapping ?? {}) as Args)) {
            if (target !== null && typeof target !== "string") bad(`Mapping for "${col}" must be a model id or expression, or null.`);
            set(setMappingAtom, id, col, target, "set by the AI assistant");
          }
          for (const [k, v] of Object.entries((conditions ?? {}) as Args)) {
            if (v !== null && typeof v !== "number") bad(`Condition "${k}" must be a finite number, or null to remove it.`);
            set(setConditionAtom, id, k, v);
          }
          for (const i of (exclude ?? []) as number[]) set(excludeRowAtom, id, i);
          if (missing) set(setMissingPolicyAtom, id, missing);
          if (rename !== undefined) set(renameDatasetAtom, id, rename);
        } catch (e) {
          set(datasetsAtom, before.datasets);
          set(problemAtom, before.problem);
          throw e;
        }
        return Promise.resolve(listing());
      },

      "calibrate.parameters": async (a) => {
        needProject();
        set(projectTabAtom, "Calibrate");
        set(stepAtom, "Parameters");
        const reset = arg.bool(a, "reset") ?? false;
        if (reset && a.parameters !== undefined) bad("Give reset or parameters, not both.");
        if (reset || get(problemAtom).parameters.length === 0) await set(suggestParametersAtom); // reset = "Reset to suggested"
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
        const preset = arg.oneOf(a, "preset", ENUMS.presets);
        const method = arg.oneOf(a, "method", ENUMS.methods);
        const objective = arg.oneOf(a, "objective", ENUMS.objectives);
        if (get(runningAtom)) bad("A fit is already running in the Calibrate tab.");
        set(projectTabAtom, "Calibrate");
        if (get(problemAtom).parameters.length === 0) await set(suggestParametersAtom);
        let problem = get(problemAtom);
        if (preset) problem = applyPreset(problem, preset);
        if (method) problem = { ...problem, method };
        if (objective) problem = { ...problem, objective };
        set(problemAtom, problem);
        if (!problem.experiments.length) bad("No data imported. Use calibrate.import first.");
        if (!problem.parameters.some((p) => p.fit)) bad("No parameter is selected for fitting. Use calibrate.parameters.");
        set(stepAtom, "Run");
        // The Run step's own run: its chart, log and Cancel button follow this fit too.
        const run = await set(runFitAtom, {
          keepObjective: objective !== undefined, // an objective the caller chose is kept even with sd columns
          note: "requested by the AI assistant",
          signal,
          onProgress: (p) => progress(p as unknown as Record<string, unknown>),
        });
        const { trajectories: _t, ...result } = run.result;
        return { run: run.id, objective: run.problem.objective, ...result };
      },

      "calibrate.apply": async (a) => {
        needProject();
        const id = arg.int(a, "run", 0);
        set(projectTabAtom, "Model");
        const { result: r } = await set(applyRunAtom, id); // Apply to model; undoable with model.undo
        if (r.type === "failure") bad(`Applied, but the model failed to load: ${r.message}`);
        return { antimony: model() };
      },

      "calibrate.export": async (a) => {
        needProject();
        const kind = arg.oneOf(a, "kind", ["json", "trajectories", "script"] as const, true)!;
        set(projectTabAtom, "Calibrate");
        set(stepAtom, "Results");
        return set(exportRunAtom, kind, arg.int(a, "run", 0)); // the Results step's Export buttons, without the download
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
        const unknown = (tools ?? []).filter((t) => !all.includes(t));
        if (unknown.length) bad(`Unknown validation tools: ${unknown.join(", ")}. Installed: ${all.join(", ")}.`);
        tools ??= all;
        // The Validate tab's own run: its progress line and Cancel button show during an AI run too.
        const r = await set(runValidationAtom, { tools: tools as string[], data, signal, onProgress: progress });
        if (!r.stored) bad("The project was closed or switched while validation ran, so its reports were not stored.");
        return { reports: r.reports, ...(r.cancelled ? { cancelled: true } : {}) };
      },

      "pathway.graph": async () => {
        needProject();
        set(projectTabAtom, "Pathway");
        const base = get(pathwayBaseAtom);
        return nitroCall<PathwayGraph>("pathway.graph", { antimony: base }, { model: base });
      },

      "pathway.edit": async (a) => {
        needProject();
        if (!Array.isArray(a.ops) || !a.ops.length) bad('Argument "ops" must be a non-empty list of edit operations.');
        set(projectTabAtom, "Pathway");
        // Pending in the Pathway tab, exactly like an edit made on the board: nothing reaches the editor until Apply.
        const r = await set(stagePathwayEditAtom, { ops: a.ops as Op[], source: "ai" });
        return { diff: r.diff, validation: r.validation };
      },

      "pathway.apply": async () => {
        needProject();
        if (!get(pathwayPendingAtom)) bad("No pending pathway edit. Use pathway.edit first.");
        set(projectTabAtom, "Model");
        const r = (await set(applyPathwayAtom))!; // the Pathway tab's Apply; undoable with model.undo
        if (r.type === "failure") bad(`Applied, but the model failed to load: ${r.message}`);
        return { antimony: model() };
      },

      "pathway.discard": () => {
        needProject();
        if (!get(pathwayPendingAtom)) bad("No pending pathway edit to discard.");
        set(projectTabAtom, "Pathway");
        set(discardPathwayAtom); // the Pathway tab's Discard button
        return Promise.resolve({ discarded: true });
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
        return set(saveScriptAtom, { name, code });
      },

      "scripts.delete": async (a) => {
        needProject();
        const name = deleteArgs(a, "name", "this file");
        const { files } = await nitroCall<{ files: { name: string }[] }>("script.files", { project: String(get(activeProjectFileAtom)) });
        if (!files.some((f) => f.name === name)) bad(`No file "${name}" in this project. Files: ${files.map((f) => f.name).join(", ") || "none"}.`);
        set(projectTabAtom, "Scripts");
        await set(deleteScriptAtom, name);
        return { deleted: name };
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
        if (get(runAtom)) bad("A script is already running in the Scripts tab.");
        set(projectTabAtom, "Scripts");
        let output = "";
        const r = await set(runScriptAtom, {
          code, name, signal,
          header: `Running ${name} (requested by the AI assistant)\n`,
          onLine: (line) => {
            if (output.length < MAX_OUTPUT) output += line.text;
            progress(line);
          },
        });
        if (r.publish) set(rightTabAtom, "Plotting");
        // A model the script proposes waits for the user's Apply button in the Scripts tab (or scripts.proposal).
        return {
          exitCode: r.exitCode,
          cancelled: r.cancelled,
          output: output.length > MAX_OUTPUT ? `${output.slice(0, MAX_OUTPUT)}\n… output truncated at ${MAX_OUTPUT} characters` : output,
          ...(r.publish ? { published: { columns: r.publish.columns, ...capRows(r.publish.rows) } } : {}),
          ...(r.model !== undefined
            ? { modelProposal: "The script proposed a new model; it waits for the user's Apply in the Scripts tab (or pass proposedAntimony to model.set).", proposedAntimony: r.model }
            : {}),
        };
      },

      "scripts.proposal": async (a) => {
        needProject();
        const decision = arg.oneOf(a, "decision", ["apply", "discard"] as const, true)!;
        if (get(proposalAtom) === null) bad("There is no proposed model from a script. Run one that calls apply_model() first.");
        set(projectTabAtom, "Scripts");
        if (decision === "discard") return { discarded: set(discardProposalAtom) };
        const r = (await set(applyProposalAtom))!; // the Scripts tab's Apply
        if (r.type === "failure") bad(`The proposed model did not load: ${r.message}`);
        return { antimony: model() };
      },

      export: async (a) => {
        needProject();
        const kind = arg.oneOf(a, "kind", ENUMS.exportKinds, true)!;
        const filename = `${get(metadataAtom).name}.${EXPORT_EXT[kind]}`;
        if (kind === "antimony") return { filename, text: model() };
        if (kind === "csv") return { filename, text: convertColumnsToCsv(tableOf(get(simulationResultAtom))) };
        const { data } = await fetchExport(kind, model(), get(metadataAtom).name, get(timeCourseParametersAtom)); // the Export menu
        return kind === "omex" ? { filename, base64: data } : { filename, text: data };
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
