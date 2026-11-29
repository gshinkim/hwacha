import { useId, useState } from "react";
import styles from "./VariableList.module.css";

import { groupVariables } from "@/features/category";
import { type VariableSettings } from "@/globals/settings";
import { type Variable } from "@/features/simulation/Simulator";

import VariableGroup from "./VariableGroup";
import SearchBox from "@/components/input/SearchBox";
import Select from "@/components/input/Select";
import buttonStyles from "@/components/Button.module.css";

const ALL = "__all__";
// Iridium opens the Y axis on Floating Species; falls back to ALL when the model has none.
const DEFAULT_CATEGORY = "Floating Species";

export interface VariableListProps {
  variables: Variable[];
  variableSettingss: Record<string, VariableSettings>;
  onVariableSettingsChange: (
    variableName: string,
    newSettings: VariableSettings,
  ) => void;
}

// TODO: preserve state when closing/opening in accordion
const VariableList = ({
  variables,
  variableSettingss,
  onVariableSettingsChange,
}: VariableListProps) => {
  const [searchTerm, setSearchTerm] = useState("");
  const [shownCategory, setShownCategory] = useState(DEFAULT_CATEGORY);
  const selectId = useId();

  const groups = groupVariables(variables);
  const category = groups.some(([g]) => g === shownCategory)
    ? shownCategory
    : ALL;

  const filteredVariables = variables.filter(
    (variable) =>
      (category === ALL || variable.category === category) &&
      (variableSettingss[variable.name].displayName
        .toLowerCase()
        .includes(searchTerm.toLowerCase()) ||
        variable.category.toLowerCase().includes(searchTerm.toLowerCase())),
  );

  const setAllVisible = (visible: boolean) => {
    for (const v of filteredVariables) {
      onVariableSettingsChange(v.name, {
        ...variableSettingss[v.name],
        visible,
      });
    }
  };

  return (
    <div className={styles.container}>
      <div className={styles.topbar}>
        <label htmlFor={selectId} className={styles.showLabel}>
          Show
        </label>
        <Select
          name={selectId}
          className={styles.showSelect}
          value={category}
          onChange={setShownCategory}
          options={Object.fromEntries<string>([
            ["All Variables", ALL],
            ...groups.map(([g]): [string, string] => [g, g]),
          ])}
        />
      </div>
      <div className={styles.buttonRow}>
        <button
          className={buttonStyles.default}
          title="Show every listed variable on the plot"
          onClick={() => setAllVisible(true)}
        >
          Select All
        </button>
        <button
          className={buttonStyles.default}
          title="Hide every listed variable from the plot"
          onClick={() => setAllVisible(false)}
        >
          Unselect All
        </button>
      </div>
      <div className={styles.topbar}>
        <SearchBox
          className={styles.searchBox}
          name="variable-search"
          placeholder="Variable Name"
          value={searchTerm}
          onChange={setSearchTerm}
        />
      </div>
      {filteredVariables.length > 0 ? (
        <div className={styles.list}>
          {groupVariables(filteredVariables).map(([group, vars]) => (
            <VariableGroup
              key={group}
              group={group}
              variables={vars}
              variableSettingss={variableSettingss}
              onVariableSettingsChange={onVariableSettingsChange}
              isSearching={searchTerm.length > 0}
              flat={category !== ALL}
            />
          ))}
        </div>
      ) : (
        <div className={styles.nothingFound}>No variables</div>
      )}
    </div>
  );
};

export default VariableList;
