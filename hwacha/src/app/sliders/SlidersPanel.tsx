import { useCallback, useMemo, useState } from "react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import styles from "./SlidersPanel.module.css";

import { type SettableVariable } from "@/features/simulation/Simulator";
import { groupVariables, type Category } from "@/features/category";
import {
  getVariableSetDisplayName,
  hasDisplayName,
} from "@/features/simulation/variableNames";

import { variablesAtom, variableSettingssAtom } from "@/globals/model";
import {
  resetSlidersAndSimulateAtom,
  setSliderValuesAndSimulateAtom,
  updateSliderAndSimulateAtom,
  variableSliderStatesAtom,
  type VariableSliderState,
} from "@/globals/slider";
import { parameterScanOptionsAtom } from "@/globals/settings";
import { simulationResultAtom } from "@/globals/simulation";
import { hasActiveProjectAtom } from "@/globals/project";

import VariableSlider from "./VariableSlider";
import CopyToModelButton from "./CopyToModelButton";
import { rangeAround } from "./range";
import SearchBox from "@/components/input/SearchBox";
import Checkbox from "@/components/input/Checkbox";

import EyeIcon from "@/assets/icons/EyeIcon.svg?react";
import ClosedEyeIcon from "@/assets/icons/ClosedEyeIcon.svg?react";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import ResetIcon from "@/assets/icons/ResetIcon.svg?react";
import IconButton from "@/components/IconButton";
import {
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuRoot,
  DropdownMenuTrigger,
} from "@/components/DropdownMenu";
import CheckIcon from "@/assets/icons/CheckIcon.svg?react";
import NoActiveProjectPanel from "../NoActiveProjectPanel";

const SLIDER_CATEGORY_ORDER: Category[] = [
  "Parameters",
  "Boundary Species",
  "ODEs",
  "Floating Species",
];

/** Like Iridium, these get a slider without being ticked first. */
const DEFAULT_ON: Category[] = ["Parameters", "Boundary Species"];

export interface SlidersPanelProps {
  onClose: () => void;
}

const SlidersPanel = ({ onClose }: SlidersPanelProps) => {
  const variables = useAtomValue(variablesAtom);
  const variableSettingss = useAtomValue(variableSettingssAtom);
  const [states, setStates] = useAtom(variableSliderStatesAtom);
  const updateSliderAndSimulate = useSetAtom(updateSliderAndSimulateAtom);
  const resetSlidersAndSimulate = useSetAtom(resetSlidersAndSimulateAtom);
  const setSliderValuesAndSimulate = useSetAtom(setSliderValuesAndSimulateAtom);
  const parameterScanOptions = useAtomValue(parameterScanOptionsAtom);
  const simulationResult = useAtomValue(simulationResultAtom);
  const hasActiveProject = useAtomValue(hasActiveProjectAtom);

  const [searchTerm, setSearchTerm] = useState("");
  const [showingInactive, setShowingInactive] = useState(true);
  const [filterType, setFilterType] = useState<"all" | "displayNamed">("all");
  // default-on sliders the user removed with ×; cleared by Reset
  const [hidden, setHidden] = useState<Set<string>>(new Set());

  const settable = useMemo(
    () => variables.filter((v): v is SettableVariable => v.type === "settable"),
    [variables],
  );

  // stored state, or the virtual default-on state (not stored until moved,
  // so editing the model never leaves a stale override behind)
  const shownStates = useMemo(() => {
    const out: Record<string, VariableSliderState> = {};
    for (const v of settable) {
      if (states[v.name]) out[v.name] = states[v.name];
      else if (DEFAULT_ON.includes(v.category) && !hidden.has(v.name))
        out[v.name] = rangeAround(v.defaultValue);
    }
    return out;
  }, [settable, states, hidden]);

  const term = searchTerm.toLowerCase();
  const filtered = settable
    .filter((v) => {
      const s = variableSettingss[v.name];
      return (
        s.displayName.toLowerCase().includes(term) ||
        v.name.toLowerCase().includes(term) ||
        v.category.toLowerCase().includes(term)
      );
    })
    .filter(
      (v) =>
        filterType !== "displayNamed" ||
        hasDisplayName(v, variableSettingss[v.name]),
    );
  const listGroups = groupVariables(
    filtered.filter((v) => showingInactive || shownStates[v.name]),
    SLIDER_CATEGORY_ORDER,
  );
  const rows = groupVariables(
    filtered.filter((v) => shownStates[v.name]),
    SLIDER_CATEGORY_ORDER,
  ).flatMap(([, vs]) => vs);
  const shownCount = Object.keys(shownStates).length;

  const handleValueChange = useCallback(
    (variable: SettableVariable, value: number, base: VariableSliderState) => {
      // the shown track (possibly the virtual default-on one) is the base; outside it the command re-centres
      setStates((old) => ({ ...old, [variable.name]: old[variable.name] ?? base }));
      void setSliderValuesAndSimulate({ [variable.name]: value });
    },
    [setStates, setSliderValuesAndSimulate],
  );

  const handleStateChange = useCallback(
    (variable: SettableVariable, newState: VariableSliderState) =>
      setStates((old) => ({ ...old, [variable.name]: newState })),
    [setStates],
  );

  const handleReset = useCallback(
    (variable: SettableVariable) => {
      setStates((old) => ({
        ...old,
        [variable.name]: rangeAround(variable.defaultValue),
      }));
      void updateSliderAndSimulate({
        id: variable.name,
        value: variable.defaultValue,
      });
    },
    [setStates, updateSliderAndSimulate],
  );

  const setShown = useCallback(
    (vs: SettableVariable[], on: boolean) => {
      // back to the model value (one re-simulation), then the override is gone
      const moved = vs.filter((v) => states[v.name]).map((v) => v.name);
      if (!on && moved.length) void resetSlidersAndSimulate(moved);
      setStates((old) => {
        const next = { ...old };
        for (const v of vs) {
          if (!on) delete next[v.name];
          else if (!DEFAULT_ON.includes(v.category) && !next[v.name])
            next[v.name] = rangeAround(v.defaultValue);
        }
        return next;
      });
      setHidden((old) => {
        const next = new Set(old);
        for (const v of vs) {
          if (on) next.delete(v.name);
          else if (DEFAULT_ON.includes(v.category)) next.add(v.name);
        }
        return next;
      });
    },
    [states, setStates, resetSlidersAndSimulate],
  );

  const handleRemove = useCallback(
    (variable: SettableVariable) => setShown([variable], false),
    [setShown],
  );

  if (!hasActiveProject) {
    return <NoActiveProjectPanel />;
  }

  const isScanned = (v: SettableVariable) =>
    simulationResult?.type === "parameterScan" &&
    parameterScanOptions.varyingParameter === v.name;

  return (
    <div className={styles.panel} data-testid="sliders-panel">
      <aside className={styles.picker}>
        <div className={styles.pickerTop}>
          <SearchBox
            className={styles.searchBox}
            name="slider-variable-search"
            placeholder="Filter parameters…"
            value={searchTerm}
            onChange={setSearchTerm}
          />
          <DropdownMenuRoot>
            <DropdownMenuTrigger>
              <IconButton label="Which names to list">
                {showingInactive && filterType === "all" ? (
                  <EyeIcon width="1em" height="1em" aria-hidden />
                ) : (
                  <ClosedEyeIcon width="1em" height="1em" aria-hidden />
                )}
              </IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem
                name="Show names without a slider"
                icon={
                  showingInactive ? (
                    <CheckIcon width="1em" height="1em" />
                  ) : (
                    <span />
                  )
                }
                onSelect={() => setShowingInactive(!showingInactive)}
              />
              <DropdownMenuItem
                name="Only names with a display name"
                icon={
                  filterType === "displayNamed" ? (
                    <CheckIcon width="1em" height="1em" />
                  ) : (
                    <span />
                  )
                }
                onSelect={() =>
                  setFilterType(filterType === "all" ? "displayNamed" : "all")
                }
              />
            </DropdownMenuContent>
          </DropdownMenuRoot>
        </div>

        <div className={styles.list}>
          {listGroups.length === 0 && (
            <p className={styles.empty}>No matches</p>
          )}
          {listGroups.map(([group, vs]) => {
            const on = vs.filter((v) => shownStates[v.name]).length;
            return (
              <div key={group} className={styles.listGroup}>
                <div className={styles.listItem}>
                  <Checkbox
                    name={`slider-group-${group}`}
                    value={
                      on === 0
                        ? false
                        : on === vs.length
                          ? true
                          : "indeterminate"
                    }
                    onChange={(c) => setShown(vs, c)}
                  />
                  <label
                    className={styles.groupLabel}
                    htmlFor={`slider-group-${group}`}
                    title={`Show or hide every ${group} slider`}
                  >
                    {group}
                  </label>
                </div>
                {vs.map((v) => (
                  <div key={v.name} className={styles.listItem}>
                    <Checkbox
                      name={`slider-pick-${v.name}`}
                      value={Boolean(shownStates[v.name])}
                      onChange={(c) => setShown([v], c)}
                      disabled={isScanned(v)}
                    />
                    <label htmlFor={`slider-pick-${v.name}`}>
                      {getVariableSetDisplayName(v, variableSettingss[v.name])}
                    </label>
                  </div>
                ))}
              </div>
            );
          })}
        </div>

        <div className={styles.pickerActions}>
          <CopyToModelButton />
          <IconButton
            label="Reset every slider to its model value"
            onClick={() => {
              setHidden(new Set());
              void resetSlidersAndSimulate();
            }}
          >
            <ResetIcon width="1em" height="1em" aria-hidden />
          </IconButton>
        </div>
      </aside>

      <section className={styles.sliders}>
        <header className={styles.slidersTop}>
          <span className={styles.count}>
            {rows.length === shownCount
              ? `${shownCount} sliders`
              : `${rows.length} of ${shownCount} sliders`}
          </span>
          <IconButton label="Close" onClick={onClose}>
            <CrossIcon width="1em" height="1em" aria-hidden />
          </IconButton>
        </header>
        <div className={styles.rows}>
          {rows.length === 0 ? (
            <p className={styles.empty}>
              {shownCount === 0
                ? "No sliders. Tick a name on the left to add one."
                : "No sliders match the filter."}
            </p>
          ) : (
            rows.map((v) => (
              <VariableSlider
                key={v.name}
                variable={v}
                settings={variableSettingss[v.name]}
                sliderState={shownStates[v.name]}
                stored={Boolean(states[v.name])}
                disabled={isScanned(v)}
                onValueChange={handleValueChange}
                onStateChange={handleStateChange}
                onReset={handleReset}
                onRemove={handleRemove}
              />
            ))
          )}
        </div>
      </section>
    </div>
  );
};

export default SlidersPanel;
