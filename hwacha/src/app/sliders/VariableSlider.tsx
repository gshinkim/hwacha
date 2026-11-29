import { memo } from "react";

import styles from "./SlidersPanel.module.css";

import type { SettableVariable } from "@/features/simulation/Simulator";
import type { VariableSettings } from "@/globals/settings";
import type { VariableSliderState } from "@/globals/slider";

import ResetIcon from "@/assets/icons/ResetIcon.svg?react";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";

import Slider from "@/components/input/Slider";
import NumberBox from "@/components/input/NumberBox";
import { getVariableSetDisplayName } from "@/features/simulation/variableNames";
import IconButton from "@/components/IconButton";
import { fmt, recentred } from "./range";

export interface VariableSliderProps {
  variable: SettableVariable;
  settings: VariableSettings;
  sliderState: VariableSliderState;
  /** false while the slider still shows the untouched model value */
  stored: boolean;
  disabled?: boolean;
  /** Re-simulates. `base` is the state the change starts from. */
  onValueChange: (
    variable: SettableVariable,
    newValue: number,
    base: VariableSliderState,
  ) => void;
  onStateChange: (
    variable: SettableVariable,
    newState: VariableSliderState,
  ) => void;
  onReset: (variable: SettableVariable) => void;
  onRemove: (variable: SettableVariable) => void;
}

const SLIDER_TOTAL_STEPS = 1000;

const VariableSlider = memo(
  ({
    variable,
    settings,
    sliderState,
    stored,
    disabled = false,
    onValueChange,
    onStateChange,
    onReset,
    onRemove,
  }: VariableSliderProps) => {
    const name = getVariableSetDisplayName(variable, settings);
    const changed = sliderState.value !== variable.defaultValue;

    // after a drag or key step ends, re-centre the track if the thumb hit an end
    const commit = () => {
      if (!stored) return;
      const next = recentred(sliderState);
      if (next !== sliderState) onStateChange(variable, next);
    };

    return (
      <div
        className={styles.row}
        title={disabled ? "Being varied by the parameter scan" : undefined}
      >
        <IconButton
          label={`Remove ${name} slider`}
          onClick={() => onRemove(variable)}
          disabled={disabled}
        >
          <CrossIcon width="1em" height="1em" aria-hidden />
        </IconButton>

        <div className={styles.rowMain}>
          <div className={styles.rowLabel}>
            <label
              className={changed ? styles.nameChanged : styles.name}
              htmlFor={`${variable.name}-value`}
            >
              {name} =
            </label>
            <NumberBox
              className={styles.valueBox}
              name={`${variable.name}-value`}
              value={sliderState.value}
              onChange={(v) => onValueChange(variable, v, sliderState)}
              disabled={disabled}
            />
          </div>
          <div className={styles.trackRow}>
            <label className={styles.srOnly} htmlFor={`${variable.name}-min`}>
              {name} slider minimum
            </label>
            <label className={styles.srOnly} htmlFor={`${variable.name}-max`}>
              {name} slider maximum
            </label>
            <NumberBox
              className={styles.rangeBox}
              name={`${variable.name}-min`}
              value={Number(fmt(sliderState.min))}
              onChange={(min) =>
                onStateChange(variable, { ...sliderState, min })
              }
              validator={(v) =>
                v < sliderState.max ||
                `Must be below the maximum (${fmt(sliderState.max)})`
              }
              disabled={disabled}
            />
            <div className={styles.track} onPointerUp={commit} onKeyUp={commit}>
              <Slider
                min={sliderState.min}
                max={sliderState.max}
                step={(sliderState.max - sliderState.min) / SLIDER_TOTAL_STEPS}
                value={sliderState.value}
                onChange={(v) => onValueChange(variable, v, sliderState)}
                disabled={disabled}
                aria-label={variable.name}
              />
            </div>
            <NumberBox
              className={styles.rangeBox}
              name={`${variable.name}-max`}
              value={Number(fmt(sliderState.max))}
              onChange={(max) =>
                onStateChange(variable, { ...sliderState, max })
              }
              validator={(v) =>
                v > sliderState.min ||
                `Must be above the minimum (${fmt(sliderState.min)})`
              }
              disabled={disabled}
            />
          </div>
        </div>

        <IconButton
          label={`Reset ${name} to model value`}
          onClick={() => onReset(variable)}
          disabled={disabled || !changed}
        >
          <ResetIcon width="1em" height="1em" aria-hidden />
        </IconButton>
      </div>
    );
  },
);

export default VariableSlider;
