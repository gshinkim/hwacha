import {
  type ProjectId,
  type ProjectData,
  getNewProjectId,
  getNewProjectData,
  type Metadata,
} from "@/features/savedData";
import {
  getMockDatabaseOpen,
  getMockProject,
  getMockProjects,
  getMockSaveError,
  removeMockProject,
  setMockDatabaseOpen,
  setMockProject,
} from "@/testing-utils/mockDatabase";

export const openMainDb = () =>
  Promise.resolve({
    close() {},
  });

export const ensureMigrateDbFromOpfs = () => Promise.resolve();

export const listProjectsRaw = async () => {
  const projects = await getMockProjects();
  const result: Map<string, Metadata> = new Map();
  for (const [id, project] of projects) {
    result.set(id, project.metadata);
  }
  return result;
};

export const openProjectRaw = async (id: ProjectId) => {
  // like the real one: one project at a time
  if (getMockDatabaseOpen() !== undefined) {
    throw new Error("Another project is already open.");
  }
  const project = await getMockProject(id);

  if (!project) {
    throw new Error("Project has been deleted.");
  }

  setMockDatabaseOpen(id);
  return project;
};

export const closeCurrentProjectRaw = () => {
  setMockDatabaseOpen(undefined);
};

export const newProjectRaw = async (name?: string, code?: string) => {
  const id = getNewProjectId();
  const data = getNewProjectData();
  // like the real one
  if (name !== undefined) data.metadata.name = name;
  if (code !== undefined) data.code = code;
  await setMockProject(id, data);
  setMockDatabaseOpen(id);
  return [id, data];
};

export const saveProjectRaw = async (
  data: Partial<ProjectData>,
  id: ProjectId,
) => {
  if (getMockDatabaseOpen() !== id) throw new Error("Project is not open.");
  const failure = getMockSaveError();
  if (failure) throw failure;
  await setMockProject(id, {
    ...(await getMockProject(id)),
    ...data,
  } as ProjectData);
};

export const deleteProjectRaw = async (id: ProjectId) => {
  await removeMockProject(id);
};
