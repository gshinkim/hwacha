import { describe, expect, it, vi } from "vitest";
import type { ProjectId } from "../savedData";

vi.unmock("@/features/db");

// An empty database: every store read returns undefined, as for a project deleted from another tab.
vi.mock("idb", () => ({
  openDB: () =>
    Promise.resolve({
      transaction: () => ({
        objectStore: () => ({ get: () => Promise.resolve(undefined) }),
        done: Promise.resolve(),
      }),
    }),
}));

describe("openProjectRaw", () => {
  it("rejects for a deleted project instead of hanging, and frees the lock and the handle", async () => {
    const held = new Set<string>();
    Object.defineProperty(navigator, "locks", {
      configurable: true,
      value: {
        request: async (
          id: string,
          _o: unknown,
          cb: (lock: object | null) => Promise<void>,
        ) => {
          if (held.has(id)) return cb(null);
          held.add(id);
          try {
            return await cb({});
          } finally {
            held.delete(id);
          }
        },
      },
    });
    const db = await import("@/features/db");
    await db.openMainDb();

    const gone = db.openProjectRaw("gone" as ProjectId);
    await expect(gone).rejects.toThrow("Project has been deleted.");
    expect(held.size).toBe(0);
    // no handle was left behind: a second try fails for the same reason, not with "Another project is already open."
    await expect(db.openProjectRaw("gone" as ProjectId)).rejects.toThrow(
      "Project has been deleted.",
    );
  });
});
