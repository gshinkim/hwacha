// TODO: unit test

import clsx from "clsx";
import { useState } from "react";
import { useSetAtom } from "jotai";

import styles from "./ExamplesPanel.module.css";
import buttonStyles from "@/components/Button.module.css";

import {
  exampleFormattedNames,
  examples,
} from "@/features/examples";

import PlayIcon from "@/assets/icons/PlayIcon.svg?react";

import PanelTitle from "../components/PanelTitle";
import PulseLoader from "@/components/PulseLoader";

import { loadExampleAtom } from "./exampleCommands";
import { undoModelTextAtom } from "@/nitro/workspaces/modelText";
import { useToast } from "@/components/Toast";

const ExampleButton = ({
  name,
  running,
  onRun,
}: {
  name: string;
  running: boolean;
  onRun: () => void;
}) => {
  return (
    <button
      className={clsx(
        buttonStyles.default,
        styles.item,
        running && styles.running,
      )}
      disabled={running}
      onClick={onRun}
    >
      <span className={styles.itemText}>{exampleFormattedNames[name]}</span>
      <div className={styles.itemIcon} aria-hidden>
        {running ? (
          <PulseLoader size="0.3em" />
        ) : (
          <PlayIcon width="1em" height="1em" />
        )}
      </div>
    </button>
  );
};

export interface ExamplesPanelProps {
  visible: boolean;
}

/** Load an example into the editor, apply its preset and simulate (shared with the Example Models bar). */
export const useRunExample = () => {
  const loadExample = useSetAtom(loadExampleAtom);
  const undoModelText = useSetAtom(undoModelTextAtom);

  const { toast } = useToast();
  const [runningExample, setRunningExample] = useState<string | null>(null);

  const handleRun = async (example: string) => {
    setRunningExample(example);

    const r = await loadExample(example);

    if (!r.loaded) {
      toast({
        type: "error",
        title: "Example Failed to Load",
        description: "Something happened while loading the model.",
      });

      // only set running to null if another one did not override
      setRunningExample((old) => {
        if (old === example) {
          return null;
        } else {
          return old;
        }
      });
    } else {
      if (r.replaced)
        toast({
          type: "info",
          title: `Loaded ${exampleFormattedNames[example]}`,
          description: "It replaced this project's model. Undo here, or ⌘Z in the model editor, brings your model back.",
          action: { label: "Undo", onClick: () => void undoModelText() },
        });
      const timeCourseResult = r.simulation!;
      if (timeCourseResult.type === "success") {
        setRunningExample(null);
      } else if (timeCourseResult.type === "failure") {
        toast({
          type: "error",
          title: "Example Simulation Error",
          description: timeCourseResult.message,
        });
        setRunningExample(null);
      }
    }
  };

  return { runExample: handleRun, runningExample };
};

const ExamplesPanel = ({ visible }: ExamplesPanelProps) => {
  const { runExample: handleRun, runningExample } = useRunExample();

  if (!visible) {
    return null;
  } else {
    return (
      <div className={styles.panel}>
        <PanelTitle title="Examples" />

        <div className={styles.list}>
          {Object.keys(examples).map((example) => (
            <ExampleButton
              key={example}
              name={example}
              running={example === runningExample}
              onRun={() => void handleRun(example)}
            />
          ))}
        </div>
      </div>
    );
  }
};

export default ExamplesPanel;
