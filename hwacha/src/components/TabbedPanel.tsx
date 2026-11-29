import { useState } from "react";
import { Tabs as RadixTabs } from "radix-ui";
import styles from "./TabbedPanel.module.css";

export interface TabInfo {
  name: string;
  icon?: React.ReactNode;
  render: () => React.ReactNode;
  renderActions?: () => React.ReactNode;
  /** Tabs with a different group from the tab before them start a visually separated group. */
  group?: string;
}

export interface TabbedPanelProps {
  tabs: TabInfo[];
  /** Controlled selection (optional); falls back to the first tab when the value is not a tab. */
  value?: string;
  onValueChange?: (name: string) => void;
  ["data-testid"]?: string;
}

const TabbedPanel = ({
  tabs,
  value,
  onValueChange,
  "data-testid": testId,
}: TabbedPanelProps) => {
  const [ownTab, setOwnTab] = useState(tabs[0].name);
  const tab = value ?? ownTab;
  const setTab = onValueChange ?? setOwnTab;
  const found = tabs.find((t) => t.name === tab);
  // https://react.dev/learn/you-might-not-need-an-effect#adjusting-some-state-when-a-prop-changes
  if (!found && value === undefined) {
    setOwnTab(tabs[0].name);
    return;
  }
  // controlled: show the first tab without writing back, so a parent can keep a remembered choice
  const currentTabInfo = found ?? tabs[0];

  return (
    <div className={styles.panel} data-testid={testId}>
      <RadixTabs.Root
        className={styles.tabRoot}
        value={currentTabInfo.name}
        onValueChange={setTab}
      >
        <div className={styles.topList}>
          <RadixTabs.List className={styles.tabList}>
            {tabs.map((tabInfo, i) => (
              <RadixTabs.Trigger
                key={tabInfo.name}
                className={styles.tabTrigger}
                value={tabInfo.name}
                title={tabInfo.name}
                data-group-start={
                  i > 0 && tabInfo.group !== tabs[i - 1].group ? "" : undefined
                }
              >
                {tabInfo.icon && (
                  <span className={styles.tabIcon}>{tabInfo.icon}</span>
                )}
                {tabInfo.name}
              </RadixTabs.Trigger>
            ))}
          </RadixTabs.List>

          <div className={styles.actionList}>
            {currentTabInfo.renderActions && currentTabInfo.renderActions()}
          </div>
        </div>
      </RadixTabs.Root>

      <div className={styles.body}>{currentTabInfo.render()}</div>
    </div>
  );
};

export default TabbedPanel;
