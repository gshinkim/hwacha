/**
 * Handles interacting with IndexedDB database.
 */

import {
  openDB,
  type IDBPDatabase,
  type IDBPTransaction,
  type OpenDBCallbacks,
} from "idb";
import {
  type ProjectId,
  type Metadata,
  type UnknownMetadata,
  type UnknownProjectData,
  type ProjectData,
  migrateMetadata,
  migrateProjectData,
  getNewProjectId,
  getNewProjectData,
} from "./savedData";
import { getAllProjects } from "./fileSystem";

const MAIN_DB_NAME = "main";
const METADATA_STORE = "metadata";
const IRIDIUM_STORE = "iridium";
const RESULTS_STORE = "results";
const CODE_STORE = "code";
/** One object store per key of ProjectData, keyed by project id. */
const PROJECT_STORES = Object.keys(getNewProjectData()) as (keyof ProjectData)[];

const MIGRATED_FLAG = "migratedFromOpfs";

let mainDb: IDBPDatabase | undefined;
let projectHandle:
  | {
      id: ProjectId;
      release: () => void;
    }
  | undefined;

// Whenever you need to add a new object store/modify schema, add a migration here.
const schemaMigrations: ((
  db: IDBPDatabase,
  tx: IDBPTransaction<unknown, string[], "versionchange">,
) => void)[] = [
  // version 1
  (db, _tx) => {
    db.createObjectStore(METADATA_STORE);
    db.createObjectStore(IRIDIUM_STORE);
    db.createObjectStore(RESULTS_STORE);
    db.createObjectStore(CODE_STORE);
  },
  // version 2: workspace slices (features/migrations/workspace/v1.ts)
  (db, _tx) => {
    for (const store of [
      "calibration",
      "validation",
      "pathway",
      "overlays",
      "sliders",
      "scripts",
    ]) {
      db.createObjectStore(store);
    }
  },
  // version 3: the AI chat (features/migrations/workspace/chat_v1.ts)
  (db, _tx) => {
    db.createObjectStore("chat");
  },
];

export const openMainDb = async (
  callbacks?: OpenDBCallbacks<unknown>,
): Promise<IDBPDatabase> => {
  mainDb = await openDB(MAIN_DB_NAME, schemaMigrations.length, {
    ...callbacks,
    upgrade(db, oldVersion, _newVersion, tx) {
      for (let i = oldVersion; i < schemaMigrations.length; i++) {
        schemaMigrations[i](db, tx);
      }
    },
  });

  return mainDb;
};

export const ensureMigrateDbFromOpfs = async (): Promise<void> => {
  if (!localStorage.getItem(MIGRATED_FLAG)) {
    const db = checkMainDb();
    const projects = await getAllProjects();

    const tx = db.transaction(
      [METADATA_STORE, IRIDIUM_STORE, RESULTS_STORE, CODE_STORE],
      "readwrite",
    );

    const metadataStore = tx.objectStore(METADATA_STORE);
    const iridiumStore = tx.objectStore(IRIDIUM_STORE);
    const resultsStore = tx.objectStore(RESULTS_STORE);
    const codeStore = tx.objectStore(CODE_STORE);

    await Promise.all(
      Array.from(projects.entries()).flatMap(([id, project]) => [
        metadataStore.put(project.metadata, id),
        iridiumStore.put(project.iridium, id),
        resultsStore.put(project.results, id),
        codeStore.put(project.code, id),
      ]),
    );

    await tx.done;

    localStorage.setItem(MIGRATED_FLAG, "done");
  }
};

const checkMainDb = (): IDBPDatabase => {
  if (!mainDb) throw new Error("Database not initialized.");
  return mainDb;
};

export const listProjectsRaw = async (): Promise<Map<ProjectId, Metadata>> => {
  const db = checkMainDb();

  const tx = db.transaction(METADATA_STORE, "readonly");
  const metadataStore = tx.objectStore(METADATA_STORE);

  const map = new Map<ProjectId, Metadata>();
  for await (const cursor of metadataStore) {
    const metadata = cursor.value as UnknownMetadata;
    map.set(cursor.key as ProjectId, migrateMetadata(metadata));
  }

  await tx.done;

  return map;
};

/**
 * Opens a project and acquires a lock for it.
 *
 * Prefer to use the one in `useProjectActions`
 *
 * @returns the data associated with the project
 */
export const openProjectRaw = (id: ProjectId): Promise<ProjectData> =>
  new Promise((resolve, reject) => {
    if (projectHandle) {
      throw new Error("Another project is already open.");
    }

    const db = checkMainDb();

    void navigator.locks.request(id, { ifAvailable: true }, async (lock) => {
      if (lock === null) {
        // someone else had it, abort
        reject(new Error("Project open in another tab."));
      } else {
        // A throw in here would only reject the lock request, leaving the open hanging; reject the open instead
        // (returning releases the lock).
        let data: ProjectData;
        try {
          const tx = db.transaction(PROJECT_STORES, "readonly");
          const stored: Record<string, unknown> = {};
          for (const store of PROJECT_STORES) {
            stored[store] = await tx.objectStore(store).get(id);
          }
          await tx.done;

          const raw = stored as unknown as UnknownProjectData;
          if (
            !raw.metadata ||
            !raw.iridium ||
            !raw.results ||
            raw.code === undefined
          ) {
            throw new Error("Project has been deleted.");
          }
          data = migrateProjectData(raw);
        } catch (e) {
          reject(e as Error);
          return;
        }

        resolve(data);

        return new Promise<void>((resolveLock) => {
          projectHandle = {
            id: id,
            release: () => {
              projectHandle = undefined;
              resolveLock();
            },
          };
        });
      }
    });
  });

export const closeCurrentProjectRaw = (): void => {
  if (projectHandle) {
    projectHandle.release();
  }
};

export const newProjectRaw = async (
  name?: string,
  code?: string,
): Promise<[ProjectId, ProjectData]> =>
  new Promise((resolve, reject) => {
    const db = checkMainDb();

    const id = getNewProjectId();
    const data = getNewProjectData();

    if (name !== undefined) {
      data.metadata.name = name;
    }

    if (code !== undefined) {
      data.code = code;
    }

    void navigator.locks.request(id, { ifAvailable: true }, async (lock) => {
      if (lock === null) {
        // someone else had it, abort
        reject(new Error("Project already exists."));
      } else {
        try {
          const tx = db.transaction(PROJECT_STORES, "readwrite");
          for (const store of PROJECT_STORES) {
            await tx.objectStore(store).add(data[store], id);
          }
          await tx.done;
        } catch (e) {
          reject(e as Error);
          return;
        }

        resolve([id, data]);

        return new Promise<void>((resolveLock) => {
          projectHandle = {
            id: id,
            release: () => {
              projectHandle = undefined;
              resolveLock();
            },
          };
        });
      }
    });
  });

/** Writes `data` to project `id`, which must be the open project (a stale write for a closed one is refused). */
export const saveProjectRaw = async (
  data: Partial<ProjectData>,
  id: ProjectId,
): Promise<void> => {
  if (projectHandle?.id !== id) throw new Error("Project is not open.");

  const db = checkMainDb();

  const writing = Object.entries(data).filter(([, v]) => v !== undefined);
  const tx = db.transaction(
    writing.map(([store]) => store),
    "readwrite",
  );
  for (const [storeName, value] of writing) {
    await tx.objectStore(storeName).put(value, id);
  }

  await tx.done;
};

export const deleteProjectRaw = async (id: ProjectId): Promise<void> => {
  if (projectHandle?.id === id) {
    throw new Error("Cannot delete current project.");
  }

  const db = checkMainDb();

  await navigator.locks.request(id, { ifAvailable: true }, async (lock) => {
    if (lock === null) {
      // someone else had it, abort
      throw new Error("Project open in another tab.");
    } else {
      const tx = db.transaction(PROJECT_STORES, "readwrite");
      for (const store of PROJECT_STORES) {
        await tx.objectStore(store).delete(id);
      }
      await tx.done;
    }
  });
};
