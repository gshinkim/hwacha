import styles from "./NoActiveProjectPanel.module.css";

// With no project open the start screen (My Projects) is always in the centre pane and owns
// the one "New Project" button; side panels only point at it instead of repeating it.
const NoActiveProjectPanel = () => {
  return (
    <div className={styles.panel}>
      <p className={styles.text}>No project open.</p>
      <p className={styles.text}>Open or create one under My Projects.</p>
    </div>
  );
};

export default NoActiveProjectPanel;
