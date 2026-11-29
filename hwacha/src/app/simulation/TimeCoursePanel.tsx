import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useState } from "react";

import { timeCourseParametersAtom } from "@/globals/settings";

import { useToast } from "@/components/Toast";
import CancellableButton from "@/components/CancellableButton";
import PlayIcon from "@/assets/icons//PlayIcon.svg?react";

import styles from "./simulation.module.css";

import UncontrolledVariableList from "@/app/simulation/variable-list/UncontrolledVariableList";
import IndependentVariableSelector from "@/app/simulation/IndependentVariableSelector";
import TimeCoursePropertyList from "./TimeCoursePropertyList";
import SimulationPanel, { GroupBox } from "./SimulationPanel";

import {
  simulateTimeCourseAtom,
  cancelSimulationAtom,
  isSimulatingAtom,
} from "@/globals/simulation";
import { modelStatusAtom } from "@/globals/model";
import BooleanProperty from "@/components/property-list/BooleanProperty";
import PropertyList from "@/components/property-list/PropertyList";
import NumericProperty from "@/components/property-list/NumericProperty";
import { simulatorAtom } from "@/globals/simulator";

export interface TimeCoursePanelProps {
  visible: boolean;
}

export const TimeCoursePanel = ({ visible }: TimeCoursePanelProps) => {
  const { toast } = useToast();
  const isSimulating = useAtomValue(isSimulatingAtom);
  const modelStatus = useAtomValue(modelStatusAtom);
  const simulateTimeCourse = useSetAtom(simulateTimeCourseAtom);
  const cancelSimulation = useSetAtom(cancelSimulationAtom);
  const [timeCourseParameters, setTimeCourseParameters] = useAtom(
    timeCourseParametersAtom,
  );

  const [resetInitialConditions, setResetInitialConditions] = useState(true);
  const canRunStochastic =
    useAtomValue(simulatorAtom).capabilities.canRunStochastic;
  const stochastic = timeCourseParameters.stochastic;

  const handleSimulateClick = async () => {
    const result = await simulateTimeCourse({ resetInitialConditions });
    if (result.type === "failure") {
      toast({
        type: "error",
        title: "Time Course Error",
        description: result.message,
      });
    }
  };

  const handleCancelClick = () => {
    cancelSimulation();
  };

  return (
    <SimulationPanel
      title="Time Course Simulation"
      visible={visible}
      data-testid="timeCoursePanel"
    >
      <GroupBox title="Simulation Parameters">
        <TimeCoursePropertyList
          parameters={timeCourseParameters}
          onParameterChange={setTimeCourseParameters}
        />
      </GroupBox>

      <CancellableButton
        icon={<PlayIcon />}
        disabled={modelStatus.type === "loading"}
        isLoading={isSimulating}
        onClick={handleSimulateClick}
        canCancel={isSimulating}
        onCancel={handleCancelClick}
      >
        Simulate
      </CancellableButton>

      <div className={styles.options}>
        <BooleanProperty
          name="Always reset initial conditions"
          value={resetInitialConditions}
          onChange={setResetInitialConditions}
          asideMode
        />

        {canRunStochastic && (
          <BooleanProperty
            name="Stochastic (Gillespie)"
            value={Boolean(stochastic)}
            onChange={(on) =>
              setTimeCourseParameters({
                ...timeCourseParameters,
                stochastic: on ? { seed: 0, replicates: 1 } : undefined,
              })
            }
            asideMode
          />
        )}
      </div>

      {canRunStochastic && stochastic && (
        <GroupBox title="Stochastic">
          <PropertyList alignment="center">
            <NumericProperty
              name="Seed"
              value={stochastic.seed}
              onChange={(seed) =>
                setTimeCourseParameters({
                  ...timeCourseParameters,
                  stochastic: { ...stochastic, seed },
                })
              }
              validator={(v) =>
                (Number.isInteger(v) && v >= 0) ||
                "Must be a whole number, 0 or more"
              }
            />
            <NumericProperty
              name="Replicates (mean ± sd)"
              value={stochastic.replicates}
              onChange={(replicates) =>
                setTimeCourseParameters({
                  ...timeCourseParameters,
                  stochastic: { ...stochastic, replicates },
                })
              }
              validator={(v) =>
                (Number.isInteger(v) && v >= 1 && v <= 1000) ||
                "Must be a whole number, 1 to 1000"
              }
            />
          </PropertyList>
        </GroupBox>
      )}

      <GroupBox title="X Axis">
        <IndependentVariableSelector />
      </GroupBox>

      <GroupBox title="Y Axis" grow>
        <UncontrolledVariableList />
      </GroupBox>
    </SimulationPanel>
  );
};

export default TimeCoursePanel;
