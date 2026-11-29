import styles from "./PropertyList.module.css";
import NumberBox, { type NumberBoxProps } from "../input/NumberBox";

export interface NumericPropertyProps {
  name: string;
  value: number;
  onChange: (newValue: number) => void;
  /** true when the typed value is valid, otherwise false or the reason shown next to the field */
  validator?: NumberBoxProps["validator"];
}

const NumericProperty = ({
  name,
  value,
  onChange,
  validator,
}: NumericPropertyProps) => {
  return (
    <div className={styles.property}>
      <label htmlFor={name} className={styles.propertyName}>
        {name}
      </label>

      <NumberBox
        className={styles.propertyInput}
        name={name}
        value={value}
        onChange={onChange}
        validator={validator}
      />
    </div>
  );
};

export default NumericProperty;
