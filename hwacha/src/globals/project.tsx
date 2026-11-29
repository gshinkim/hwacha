import { useEffect, useRef } from "react";
import { atom, useSetAtom, type Atom } from "jotai";

import {
  migrateMetadata,
  type Metadata,
  type ProjectData,
  type ProjectId,
} from "@/features/savedData";
import {
  closeCurrentProjectRaw,
  deleteProjectRaw,
  listProjectsRaw,
  newProjectRaw,
  openProjectRaw,
} from "@/features/db";
import { convertSbmlToAntimony } from "@/features/antimony";

import { useToast } from "@/components/Toast";
import { errorToDisplayString, uniqueName } from "@/features/formatUtils";

import { independentVariableAtom } from "./settings";
import {
  currentLeftPanelAtom,
  currentRightPanelAtom,
  currentVeryRightPanelAtom,
} from "./layout";
import { loadBiomodelSbml, type BiomodelInfo } from "@/features/biomodels";
import {
  cancelSimulationAtom,
  simulateTimeCourseAtom,
  simulationResultAtom,
} from "./simulation";
import { loadProjectDocumentAtom, saveFullProjectAtom } from "./saving";
import { runningAtom } from "@/nitro/calibration/state";
import { nitroCall } from "@/nitro/engine";
import { useAtom } from "jotai";
import { unwrap } from "jotai/utils";

const dbBroadcastChannel = new BroadcastChannel("indexeddb-changes");

// Increments every time a change is made to the db
// Other atoms should `get` this if they want to re-evaluate when the file system changes.
const _dbChangeIdAtom = atom(0);

export const incrementDbChangeIdAtom = atom(null, (_, set) => {
  set(_dbChangeIdAtom, (prev) => prev + 1);
  dbBroadcastChannel.postMessage(true);
});

/** Increments dbChangeIdAtom everytime it is incremented in another tab. */
export const useDbChangeIdCrossTabSync = () => {
  const setDbChangeIdAtom = useSetAtom(_dbChangeIdAtom);

  useEffect(() => {
    const handler = () => {
      setDbChangeIdAtom((prev) => {
        return prev + 1;
      });
    };

    dbBroadcastChannel.addEventListener("message", handler);

    return () => dbBroadcastChannel.removeEventListener("message", handler);
  }, [setDbChangeIdAtom]);
};

export const activeProjectFileAtom = atom<ProjectId | null>(null);
export const hasActiveProjectAtom = atom(
  (get) => get(activeProjectFileAtom) !== null,
);
export const metadataAtom = atom<Metadata>({
  versionTag: 1,
  name: "No Project",
  created: 0,
  updated: 0,
  icon: {
    color: "blue",
  },
} satisfies Metadata);

const _projectListAtom: Atom<Promise<Map<ProjectId, Metadata>>> = atom(
  async (get) => {
    // do this to update the atom on any file system changes
    get(_dbChangeIdAtom);

    const projects = await listProjectsRaw();
    const migratedProjects: Map<ProjectId, Metadata> = new Map();

    const entries = Array.from(projects.entries());
    entries.sort((a, b) => b[1].updated - a[1].updated);

    for (const [id, metadata] of entries) {
      migratedProjects.set(id, migrateMetadata(metadata));
    }

    return migratedProjects;
  },
);

export type ProjectListState =
  | { state: "loading" }
  | { state: "hasError"; error: unknown }
  | { state: "hasData"; data: Map<ProjectId, Metadata> };

export const projectListAtom: Atom<ProjectListState> = (() => {
  // keeps a cache of the data when it is loading so there's no flash
  const LOADING = { state: "loading" } as const;
  const unwrappedProjectList = unwrap(_projectListAtom, () => LOADING);
  let cached: Map<ProjectId, Metadata> | undefined;
  return atom((get): ProjectListState => {
    try {
      const data = get(unwrappedProjectList);
      if (data === LOADING) {
        if (cached) {
          return { state: "hasData", data: cached };
        } else {
          return LOADING;
        }
      }
      cached = data as unknown as Map<ProjectId, Metadata>;
      return {
        state: "hasData",
        data: data as unknown as Map<ProjectId, Metadata>,
      };
    } catch (error) {
      return { state: "hasError", error };
    }
  });
})();

const _updateGlobalsFromProjectDataAtom = atom(
  null,
  async (_get, set, [id, data]: [ProjectId, ProjectData]) => {
    try {
      await set(loadProjectDocumentAtom, data);
    } catch (e) {
      // the database handle is already held; release it or every later open fails with "already open"
      closeCurrentProjectRaw();
      throw e;
    }
    set(activeProjectFileAtom, id);
  },
);

/** Every way out of a project (close, new, open another) comes through here, so nothing is left unsaved. */
const _releaseCurrentProjectAtom = atom(null, async (get, set) => {
  if (get(activeProjectFileAtom) === null) return;
  get(runningAtom)?.abort(); // a fit that finished later would land in the next project
  await set(saveFullProjectAtom, true); // throws if it fails: the project stays open, and the user is told why
  closeCurrentProjectRaw();
});

const _createNewProjectAtom = atom(
  null,
  async (
    get,
    set,
    params?: {
      name: string;
      code: string;
      shouldSimulateImmediately?: boolean;
    },
  ) => {
    // Save and release the open project first, or its lock leaks and it can't be deleted until relaunch.
    await set(_releaseCurrentProjectAtom);
    const [id, data] = params
      ? await newProjectRaw(params.name, params.code)
      : await newProjectRaw(uniqueName("Starter Project", [...(await listProjectsRaw()).values()].map((m) => m.name)));

    await set(_updateGlobalsFromProjectDataAtom, [id, data]);

    set(_dbChangeIdAtom, (prev) => prev + 1);

    if (get(currentLeftPanelAtom) === null) {
      set(currentLeftPanelAtom, "Time Course");
    }

    if (params?.shouldSimulateImmediately) {
      void set(simulateTimeCourseAtom);
    }
  },
);

export const _openProjectAtom = atom(null, async (get, set, id: ProjectId) => {
  // a full close, so a failed open below leaves the start screen, not a project with no database handle
  if (get(activeProjectFileAtom) !== null) await set(_closeCurrentProjectAtom);
  const data = await openProjectRaw(id);

  await set(_updateGlobalsFromProjectDataAtom, [id, data]);

  if (data.results.records.length > 0) {
    set(
      simulationResultAtom,
      data.results.records.at(-1)?.simulationResult ?? null,
    );
    set(currentRightPanelAtom, "Results");
  }

  if (get(currentLeftPanelAtom) === null) {
    set(currentLeftPanelAtom, "Time Course");
  }
});

export const _closeCurrentProjectAtom = atom(null, async (_get, set) => {
  await set(_releaseCurrentProjectAtom);
  // view state only: the project's own state is all in the slices, which the next open overwrites
  set(cancelSimulationAtom);
  set(independentVariableAtom, null);
  set(activeProjectFileAtom, null);
  set(currentLeftPanelAtom, null);
  set(currentRightPanelAtom, null);
  set(currentVeryRightPanelAtom, null);
  // the Sliders panel is left as it was: the start screen does not show it, and the next project opens with it
  set(simulationResultAtom, null);
});

const _deleteProjectAtom = atom(null, async (_get, set, id: ProjectId) => {
  await deleteProjectRaw(id);
  set(incrementDbChangeIdAtom);
  // Its Scripts folder too (scripts and the files they wrote). The project itself is already gone, so an engine
  // that is offline only leaves the folder behind; it does not fail the delete.
  await nitroCall("script.deleteProject", { project: String(id) }).catch((e: unknown) =>
    console.error(`Project ${id} deleted, but its script folder was not:`, e),
  );
});

/**
 * `null` means not doing anything.
 */
export type ProjectActionStatus =
  | "creating"
  | "importingFile"
  | "importingBiomodel"
  | "opening"
  | "deleting"
  | null;
const projectActionStatusAtom = atom<ProjectActionStatus>(null);

/**
 * Hook that exposes functions to interact with the file system.
 * These will handle the complete interaction, including reporting any
 * errors to the user.
 */
export const useProjectActions = () => {
  const { toast } = useToast();
  const createNewProject = useSetAtom(_createNewProjectAtom);
  const openProject = useSetAtom(_openProjectAtom);
  const closeCurrentProject = useSetAtom(_closeCurrentProjectAtom);
  const deleteProject = useSetAtom(_deleteProjectAtom);
  const [projectActionStatus, setProjectActionStatus] = useAtom(
    projectActionStatusAtom,
  );

  const inputRef = useRef<HTMLInputElement>(null);

  /** @returns true if it succeeds */
  const createNewProjectWrapper = async (params?: {
    name: string;
    code: string;
    shouldSimulateImmediately?: boolean;
  }): Promise<boolean> => {
    if (projectActionStatus) return false;
    setProjectActionStatus("creating");

    try {
      await createNewProject(params);
      return true;
    } catch (err) {
      toast({
        type: "error",
        title: "Failed to create project",
        description: errorToDisplayString(err),
      });
      return false;
    } finally {
      setProjectActionStatus(null);
    }
  };

  /** returns true on success */
  const createNewProjectFromBiomodel = async (
    info: BiomodelInfo,
  ): Promise<boolean> => {
    if (projectActionStatus) return false;
    setProjectActionStatus("importingBiomodel");

    try {
      const sbml = await loadBiomodelSbml(info);
      const antimony = await convertSbmlToAntimony(sbml);
      await createNewProject({
        name: info.name,
        code: antimony,
        shouldSimulateImmediately: true,
      });
      return true;
    } catch (err) {
      toast({
        type: "error",
        title: "Failed to create project",
        description: errorToDisplayString(err),
      });
      return false;
    } finally {
      setProjectActionStatus(null);
    }
  };

  /** @returns true if it closed; false if the save before it failed (saveErrorAtom shows why, the project stays open) */
  const closeCurrentProjectWrapper = async (): Promise<boolean> => {
    try {
      await closeCurrentProject();
      return true;
    } catch {
      return false;
    }
  };

  /** @returns true if it succeeds */
  const openProjectWrapper = async (id: ProjectId): Promise<boolean> => {
    if (projectActionStatus) return false;
    setProjectActionStatus("opening");

    try {
      await openProject(id);
      return true;
    } catch (err) {
      toast({
        type: "error",
        title: "Failed to open project",
        description: errorToDisplayString(err),
      });
      return false;
    } finally {
      setProjectActionStatus(null);
    }
  };

  /** @returns true if it succeeds */
  const deleteProjectWrapper = async (id: ProjectId): Promise<boolean> => {
    if (projectActionStatus) return false;
    setProjectActionStatus("deleting");

    try {
      await deleteProject(id);
      return true;
    } catch (err) {
      toast({
        type: "error",
        title: "Failed to delete project",
        description: errorToDisplayString(err),
      });
      return false;
    } finally {
      setProjectActionStatus(null);
    }
  };

  const handleFileOpen = (event: React.ChangeEvent<HTMLInputElement>) => {
    const files = event.target.files;
    if (files?.length !== 1) {
      toast({
        type: "error",
        title: "File open failed",
        description: "A single file must be selected",
      });
      return;
    }

    const file = files[0];
    const nameWithoutExtension = file.name.split(".")[0];
    const isSbml =
      file.name.toLowerCase().endsWith(".sbml") ||
      file.name.toLowerCase().endsWith(".xml");
    const reader = new FileReader();
    reader.readAsText(file);
    reader.onload = () =>
      void createProjectFromModelText(
        nameWithoutExtension,
        reader.result as string,
        isSbml,
      );
  };

  /**
   * File \> Import File and the app bridge: a new project from Antimony or SBML text (SBML converted first).
   * A failed conversion uses the text as is, unless `strict`, which throws instead (the bridge reports it).
   * @returns true if the project was created
   */
  const createProjectFromModelText = async (
    name: string,
    content: string,
    isSbml: boolean,
    strict = false,
  ): Promise<boolean> => {
    let code = content;
    if (isSbml) {
      try {
        code = await convertSbmlToAntimony(content);
      } catch (e) {
        if (strict) throw e;
        // silently fail and use the content directly
        console.error(e);
      }
    }
    return createNewProjectWrapper({ name, code });
  };

  const promptProjectFromFile = () => {
    if (inputRef.current) {
      inputRef.current.value = "";
      inputRef.current.click();
    }
  };

  /**
   * Render this somewhere so that promptProjectFromFile works.
   */
  const FileInput = () => {
    return (
      <input
        style={{ display: "none" }}
        ref={inputRef}
        type="file"
        onChange={handleFileOpen}
        accept=".ant,.txt,.xml,.sbml"
      />
    );
  };

  return {
    createNewProject: createNewProjectWrapper,
    createNewProjectFromBiomodel: createNewProjectFromBiomodel,
    createProjectFromModelText: createProjectFromModelText,
    openProject: openProjectWrapper,
    deleteProject: deleteProjectWrapper,
    promptProjectFromFile: promptProjectFromFile,
    closeCurrentProject: closeCurrentProjectWrapper,
    projectActionStatus: projectActionStatus,
    FileInput: FileInput,
  };
};
