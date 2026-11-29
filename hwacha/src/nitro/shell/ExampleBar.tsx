/** Iridium's bottom "Example Models:" picker. Choosing one loads it, applies its preset and simulates. */
import styles from "./shell.module.css";
import { examples, exampleFormattedNames } from "@/features/examples";
import { useRunExample } from "@/app/ExamplesPanel";

const ExampleBar = () => {
  const { runExample, runningExample } = useRunExample();
  return (
    <label className={styles.exampleBar}>
      <span>Example Models:</span>
      <select
        value=""
        disabled={runningExample !== null}
        title="Load an example model into the editor and simulate it"
        onChange={(e) => e.target.value && void runExample(e.target.value)}
      >
        <option value="">{runningExample ? `Loading ${exampleFormattedNames[runningExample]}…` : "Choose an example…"}</option>
        {Object.keys(examples).map((k) => (
          <option key={k} value={k}>{exampleFormattedNames[k]}</option>
        ))}
      </select>
    </label>
  );
};

export default ExampleBar;
