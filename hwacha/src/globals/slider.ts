import { atom } from "jotai";
import {
  computeSteadyStateAtom,
  runParameterScanAtom,
  simulateTimeCourseAtom,
  simulationResultAtom,
} from "./simulation";
import { type SettableVariable } from "@/features/simulation/Simulator";
import { editorContentAtom, variablesMapAtom } from "./model";
import { addVariablePresetToModel } from "@/features/editor/presetComments";
import { setModelTextAtom } from "@/nitro/workspaces/modelText";
import { currentBottomPanelAtom } from "./layout";
import { editorActionsDispatcherAtom } from "./editorActions";
import { rangeAround } from "@/app/sliders/range";

export interface VariableSliderState {
  value: number;
  min: number;
  max: number;
}

export const variableSliderStatesAtom = atom<
  Record<string, VariableSliderState>
>({});

export type UpdateVariableSliderValueOptions = {
  variableName: string;
  value: number;
};

export const getInitialSliderState = (
  variable: SettableVariable,
): VariableSliderState => {
  const baseScale = variable.defaultValue || 1;
  let result;
  if (variable.defaultValue >= 0) {
    result = {
      value: variable.defaultValue,
      min: Math.round(100 * (0.1 * baseScale)) / 100,
      max: Math.round(100 * (5 * baseScale)) / 100,
    };
  } else {
    result = {
      value: variable.defaultValue,
      min: Math.round(100 * (5 * baseScale)) / 100,
      max: Math.round(100 * (0.1 * baseScale)) / 100,
    };
  }

  // sometimes the baseScale is so small, min and max get rounded to zero
  if (result.min === result.max) {
    result.max += 1;
  }

  return result;
};

const _setSlidersAndSimulateAtom = atom(
  null,
  (
    get,
    set,
    {
      sliderStates,
    }: {
      sliderStates: Record<string, VariableSliderState>;
    },
  ) => {
    set(variableSliderStatesAtom, sliderStates);

    // Re-run whatever kind of result is showing; callers that need the outcome await it (the app bridge does).
    switch (get(simulationResultAtom)?.type) {
      case "steadyState":
        return set(computeSteadyStateAtom, { delayEnd: true });
      case "parameterScan":
        return set(runParameterScanAtom, { delayEnd: true });
      case "timeCourse":
      default:
        return set(simulateTimeCourseAtom, { delayEnd: true });
    }
  },
);

export const updateSliderAndSimulateAtom = atom(
  null,
  (get, set, { id, value }: { id: string; value: number }) => {
    const sliderStates = get(variableSliderStatesAtom);
    return set(_setSlidersAndSimulateAtom, {
      sliderStates: {
        ...sliderStates,
        [id]: {
          ...sliderStates[id],
          value,
        },
      },
    });
  },
);

export const loadPresetAndSimulateAtom = atom(
  null,
  (get, set, preset: Record<string, number>) => {
    const variablesMap = get(variablesMapAtom);
    const newSliderStates: Record<string, VariableSliderState> = {};

    // patch in new values
    for (const [id, value] of Object.entries(preset)) {
      const variable = variablesMap.get(id);
      if (variable) {
        const state = getInitialSliderState(variable as SettableVariable);
        state.value = value;
        newSliderStates[id] = state;
      }
    }

    return set(_setSlidersAndSimulateAtom, {
      sliderStates: newSliderStates,
    });
  },
);

/**
 * Move sliders to values and re-simulate (the panel's drag / typed value, and the app bridge). A value outside its
 * track re-centres the track instead of clamping. Ids must be settable model values; others are ignored.
 */
export const setSliderValuesAndSimulateAtom = atom(
  null,
  (get, set, values: Record<string, number>) => {
    const vars = get(variablesMapAtom);
    const states = { ...get(variableSliderStatesAtom) };
    for (const [id, value] of Object.entries(values)) {
      const v = vars.get(id);
      if (v?.type !== "settable") continue;
      const base = states[id] ?? rangeAround(v.defaultValue);
      states[id] =
        value < base.min || value > base.max
          ? rangeAround(value)
          : { ...base, value };
    }
    return set(_setSlidersAndSimulateAtom, { sliderStates: states });
  },
);

/** Sliders back to their model values and re-simulate: the given ids, or every slider ("Reset every slider"). */
export const resetSlidersAndSimulateAtom = atom(
  null,
  (get, set, ids?: string[]) =>
    set(_setSlidersAndSimulateAtom, {
      sliderStates: ids
        ? Object.fromEntries(
            Object.entries(get(variableSliderStatesAtom)).filter(
              ([k]) => !ids.includes(k),
            ),
          )
        : {},
    }),
);

/**
 * "Copy Slider Values to Model": the moved sliders as a preset comment in the model (undoable), then the cursor on
 * it. Resolves with the preset and the load result once the model has loaded; null when every slider is at its model
 * value (nothing written).
 */
export const copySlidersToModelAtom = atom(null, async (get, set) => {
  const vars = get(variablesMapAtom);
  const preset: Record<string, number> = {};
  for (const [name, state] of Object.entries(get(variableSliderStatesAtom)))
    if (vars.get(name)) preset[name] = state.value;
  if (!Object.keys(preset).length) return null;
  const [text, { line, column }] = addVariablePresetToModel(get(editorContentAtom), "Unnamed", preset);
  const result = await set(setModelTextAtom, text);
  get(editorActionsDispatcherAtom)?.select(line + 1, column + 1);
  return { preset, result };
});

export const areSlidersActiveAtom = atom((get) => {
  return get(currentBottomPanelAtom) === "Sliders";
});
