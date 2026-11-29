/** Calibrate to data: Data | Parameters | Run | Results, bound to stepAtom so any step can move the user on. */
import { Tabs } from "radix-ui";
import { useAtom, useAtomValue } from "jotai";
import IconButton from "@/components/IconButton";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import CheckIcon from "@/assets/icons/CheckIcon.svg?react";
import tabStyles from "@/components/TabbedPanel.module.css";
import styles from "./CalibrationWorkspace.module.css";
import { datasetsAtom, problemAtom, runsAtom, stepAtom, type CalibStep } from "./state";
import DataStep from "./DataStep";
import ParamsStep from "./ParamsStep";
import RunStep from "./RunStep";
import ResultsStep from "./ResultsStep";

const STEPS: { name: CalibStep; hint: string; Component: React.ComponentType }[] = [
  { name: "Data", hint: "Import measurements and map columns to model observables", Component: DataStep },
  { name: "Parameters", hint: "Choose which parameters to fit and their bounds", Component: ParamsStep },
  { name: "Run", hint: "Pick an optimizer budget and run the fit", Component: RunStep },
  { name: "Results", hint: "Estimates, fit quality and diagnostics", Component: ResultsStep },
];

/** A step is done once what it produces exists; derived from the saved state, nothing new is stored.
 *  Results is the destination, so it never shows a mark. */
export const stepDone = (
  step: CalibStep,
  s: { datasets: unknown[]; fitted: number; runs: unknown[] },
): boolean =>
  step === "Data" ? s.datasets.length > 0 : step === "Parameters" ? s.fitted > 0 : step === "Run" ? s.runs.length > 0 : false;

const CalibrationWorkspace = ({ onClose }: { onClose: () => void }) => {
  const [step, setStep] = useAtom(stepAtom);
  const progress = {
    datasets: useAtomValue(datasetsAtom),
    fitted: useAtomValue(problemAtom).parameters.filter((p) => p.fit).length,
    runs: useAtomValue(runsAtom),
  };
  const Active = STEPS.find((s) => s.name === step)?.Component ?? DataStep;

  return (
    <div className={styles.workspace}>
      <Tabs.Root className={tabStyles.tabRoot} value={step} onValueChange={(v) => setStep(v as CalibStep)}>
        <div className={tabStyles.topList}>
          <span className={styles.title}>Calibrate to data</span>
          <Tabs.List className={tabStyles.tabList} aria-label="Calibration steps">
            {STEPS.map((s, i) => {
              const done = stepDone(s.name, progress);
              return (
                <Tabs.Trigger
                  key={s.name}
                  value={s.name}
                  className={tabStyles.tabTrigger}
                  title={done ? `${s.hint} (done)` : s.hint}
                  data-done={done || undefined}
                >
                  <span className={styles.stepNumber} aria-hidden>{i + 1}</span>
                  {s.name}
                  {done && <CheckIcon className={styles.stepDone} width="0.9em" height="0.9em" aria-label="done" />}
                </Tabs.Trigger>
              );
            })}
          </Tabs.List>
          <div className={tabStyles.actionList}>
            <IconButton label="Close calibration" onClick={onClose}>
              <CrossIcon width="1em" height="1em" />
            </IconButton>
          </div>
        </div>
      </Tabs.Root>
      <div className={styles.body}>
        <Active />
      </div>
    </div>
  );
};

export default CalibrationWorkspace;
