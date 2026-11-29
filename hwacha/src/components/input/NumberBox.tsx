import clsx from "clsx";
import { useState, useEffect, useRef } from "react";
import styles from "./NumberBox.module.css";

export interface NumberBoxProps {
  name: string;
  value: number;
  disabled?: boolean;
  onChange: (newValue: number) => void;
  /**
   * Checks the value the user typed. Return true when valid; false (or nothing) to reject it;
   * or a string to reject it and show that string as the reason next to the field.
   */
  validator?: (value: number) => boolean | string | void;
  className?: string;
}

const NumberBox = ({
  name,
  value,
  disabled = false,
  onChange,
  validator,
  className,
}: NumberBoxProps) => {
  // user has a working value, once they end the input, check if its a valid number
  // restore to original value if not
  const [workingValue, setWorkingValue] = useState(value.toString());
  const lastValueRef = useRef(value.toString());
  // why the last entry was rejected; shown beside the field instead of a silent revert (Postel)
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setWorkingValue(value.toString());
  }, [value]);

  const handleFocus = () => {
    lastValueRef.current = workingValue;
  };

  const handleWorkingChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    setWorkingValue(e.target.value);
    setError(null);
  };

  const handleBlur = (e: React.FocusEvent<HTMLInputElement>) => {
    const value = e.target.value;
    const numericValue = +value;
    let reason: string | null = null;
    if (value === "" || Number.isNaN(numericValue)) {
      // type=number reports "1,000" or "abc" as "" with badInput set
      reason = e.target.validity?.badInput
        ? "Not a number (digits only, e.g. 1000 or 1e3)"
        : "Enter a number";
    } else if (validator) {
      const result = validator(numericValue);
      if (typeof result === "string") reason = result;
      else if (!result) reason = "Value out of range";
    }
    if (reason === null) {
      setError(null);
      onChange(numericValue);
    } else {
      setError(`${reason}; kept ${lastValueRef.current}`);
      setWorkingValue(lastValueRef.current);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Enter") {
      (e.target as HTMLInputElement).blur();
    }
  };

  const errorId = `${name}-error`;
  return (
    <>
      <input
        id={name}
        className={clsx(styles.box, className)}
        type="number"
        value={workingValue}
        disabled={disabled}
        aria-invalid={error !== null || undefined}
        aria-describedby={error !== null ? errorId : undefined}
        onFocus={handleFocus}
        onChange={handleWorkingChange}
        onBlur={handleBlur}
        onKeyDown={handleKeyDown}
      />
      {error !== null && (
        <span id={errorId} role="alert" className={styles.error}>
          {error}
        </span>
      )}
    </>
  );
};

export default NumberBox;
