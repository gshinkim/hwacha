/**
 * Desktop Iridium opens straight into an editor with a small model loaded. Do the same: once the project list is
 * known, reopen the most recently updated project, or create one from the default model. Also binds ⌘/Ctrl+Enter
 * to run the current analysis.
 */
import { useEffect, useRef } from "react";
import { useAtomValue, useSetAtom } from "jotai";
import { activeProjectFileAtom, projectListAtom, useProjectActions } from "@/globals/project";
import { currentLeftPanelAtom } from "@/globals/layout";
import { computeSteadyStateAtom, runParameterScanAtom, simulateTimeCourseAtom } from "@/globals/simulation";

export const useIridiumStartup = () => {
  const active = useAtomValue(activeProjectFileAtom);
  const list = useAtomValue(projectListAtom);
  const { createNewProject, openProject } = useProjectActions();
  const done = useRef(false);

  useEffect(() => {
    if (done.current || active !== null || list.state !== "hasData") return;
    done.current = true;
    const latest = list.data.keys().next().value; // the list is sorted newest-first
    void (latest !== undefined ? openProject(latest) : createNewProject());
  }, [active, list, createNewProject, openProject]);

  const left = useAtomValue(currentLeftPanelAtom);
  const simulate = useSetAtom(simulateTimeCourseAtom);
  const steady = useSetAtom(computeSteadyStateAtom);
  const scan = useSetAtom(runParameterScanAtom);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // a field that handles ⌘↵ itself (the AI chat box sends with it) claims the key with preventDefault
      if (e.key !== "Enter" || !(e.metaKey || e.ctrlKey) || e.defaultPrevented) return;
      e.preventDefault();
      void (left === "Steady State" ? steady() : left === "Parameter Scan" ? scan() : simulate());
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [left, simulate, steady, scan]);
};
