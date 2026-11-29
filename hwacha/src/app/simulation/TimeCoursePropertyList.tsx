import { type TimeCourseParameters } from "@/features/simulation/Simulator";
import { type EditableTimeCourseParameters } from "@/globals/settings";

import PropertyList from "@/components/property-list/PropertyList";
import NumericProperty from "@/components/property-list/NumericProperty";

export interface TimeCoursePropertyListProps {
  parameters: EditableTimeCourseParameters;
  onParameterChange: (newParameters: EditableTimeCourseParameters) => void;
}

const MAX_PARAMETER_VALUE = 10_000_000;

// why a value is out of range, or null when it is in range; NumberBox shows the reason next to the field
const outOfRange = (value: number) =>
  value < 0
    ? "Must be 0 or more"
    : value > MAX_PARAMETER_VALUE
      ? "Must be at most 10,000,000"
      : null;

const TimeCoursePropertyList = ({
  parameters,
  onParameterChange,
}: TimeCoursePropertyListProps) => {
  const handleChangeFor = (parameter: keyof TimeCourseParameters) => {
    return (newValue: number) => {
      onParameterChange({
        ...parameters,
        [parameter]: newValue,
      });
    };
  };

  return (
    <PropertyList alignment="center">
      <NumericProperty
        name="Start Time"
        value={parameters.startTime}
        onChange={handleChangeFor("startTime")}
        validator={(value) =>
          outOfRange(value) ??
          (value < parameters.endTime ||
            `Must be below End Time (${parameters.endTime})`)
        }
      />
      <NumericProperty
        name="End Time"
        value={parameters.endTime}
        onChange={handleChangeFor("endTime")}
        validator={(value) =>
          outOfRange(value) ??
          (value > parameters.startTime ||
            `Must be above Start Time (${parameters.startTime})`)
        }
      />
      <NumericProperty
        name="Number of Points"
        value={parameters.numberOfPoints}
        onChange={handleChangeFor("numberOfPoints")}
        validator={(value) =>
          !Number.isInteger(value)
            ? "Must be a whole number"
            : value < 2 // the engine needs at least 2 points
              ? "Must be at least 2"
              : (outOfRange(value) ?? true)
        }
      />
    </PropertyList>
  );
};

export default TimeCoursePropertyList;
