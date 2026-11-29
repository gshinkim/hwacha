import { atom } from "jotai";
import { setModelTextAtom } from "@/nitro/workspaces/modelText";
import { simulateTimeCourseAtom } from "@/globals/simulation";
import { independentVariableAtom, timeCourseParametersAtom } from "@/globals/settings";
import { examplePresets, examples } from "@/features/examples";
import { editorContentAtom } from "@/globals/model";

/**
 * Load a built-in example (Examples panel, example bar, app bridge): its model, its time-course preset, then a time
 * course unless `simulate` is false. `loaded: false` when the model did not load; `simulation` is the run's result.
 * The example replaces the open project's model as one undoable edit, so Cmd+Z in the editor (and the bridge's
 * model.undo) brings the previous model back; `replaced` says a different, non-empty model was overwritten.
 */
export const loadExampleAtom = atom(null, async (get, set, key: string, simulate = true) => {
  const before = get(editorContentAtom);
  if ((await set(setModelTextAtom, examples[key])).type === "failure") return { loaded: false as const };
  const replaced = before.trim() !== "" && before !== examples[key];
  const preset = examplePresets[key];
  if (preset) {
    set(timeCourseParametersAtom, preset.parameters);
    if (preset.independentVariable) set(independentVariableAtom, preset.independentVariable);
  }
  return { loaded: true as const, replaced, simulation: simulate ? await set(simulateTimeCourseAtom) : undefined };
});
