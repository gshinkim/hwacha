/**
 * The project's own tabs, like file tabs above an editor: Model | Pathway | Calibrate | Validate | Scripts.
 * Everything that works on this model lives here, in the wide centre column; results stay on the right.
 */
import { useAtom, useAtomValue } from "jotai";
import clsx from "clsx";
import styles from "./projectTabs.module.css";
import NotebookIcon from "@/assets/icons/NotebookIcon.svg?react";
import EditorPanel from "@/app/EditorPanel";
import { metadataAtom } from "@/globals/project";
import { WORKSPACES } from "@/nitro/workspaces/registry";
import { projectTabAtom } from "./state";

const ProjectTabs = () => {
  const [tab, setTab] = useAtom(projectTabAtom);
  const metadata = useAtomValue(metadataAtom);
  const ws = WORKSPACES.find((w) => w.tab === tab);
  const tabs = [
    // the project name lives in the title bar (ProjectName); this tab is the source view, not a closable file
    { id: "Model", label: "Model", title: `Model source (${metadata.name}.ant, Antimony)`, Icon: NotebookIcon },
    ...WORKSPACES.map((w) => ({ id: w.tab, label: w.tab, title: w.name, Icon: w.icon })),
  ];

  return (
    <div className={styles.root}>
      <div className={styles.strip} role="tablist" aria-label="Project">
        {tabs.map(({ id, label, title, Icon }) => (
          <button
            key={id}
            role="tab"
            aria-selected={tab === id || (id === "Model" && !ws)}
            className={clsx(styles.tab, (tab === id || (id === "Model" && !ws)) && styles.active)}
            title={title}
            onClick={() => setTab(id)}
          >
            <Icon width="15" height="15" aria-hidden />
            <span>{label}</span>
          </button>
        )).flatMap((el, i) => (i === 0 ? [el, <span key="sep" className={styles.sep} aria-hidden />] : [el]))}
      </div>
      <div className={styles.body}>
        {/* the editor stays mounted so its undo history and cursor survive tab switches */}
        <div className={styles.page} hidden={Boolean(ws)}>
          <EditorPanel />
        </div>
        {ws && <ws.Component onClose={() => setTab("Model")} />}
      </div>
    </div>
  );
};

export default ProjectTabs;
