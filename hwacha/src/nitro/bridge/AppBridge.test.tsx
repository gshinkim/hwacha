import { afterEach, describe, expect, it, vi } from "vitest";
import { getMockProject, resetMockProjects } from "@/testing-utils/mockDatabase";
import { render, waitFor } from "@testing-library/react";
import { Provider, createStore } from "jotai";
import { ToastProvider } from "@/components/Toast";
import { activeProjectFileAtom } from "@/globals/project";
import type { ProjectId } from "@/features/savedData";
import { datasetsAtom, problemAtom, type DatasetEntry } from "@/nitro/calibration/state";
import { pathwayPendingAtom } from "@/nitro/pathway/PathwayWorkspace";
import AppBridge from "./AppBridge";
import { CATALOGUE } from "./actions";
import { proposalAtom } from "@/nitro/scripts/commands";

const h = vi.hoisted(() => ({
  push: null as null | ((p: { bridge: number; action: string; args: unknown }) => void),
  replies: [] as Record<string, unknown>[],
  files: ["a.py", "out.csv"],
  deleted: [] as string[],
}));

vi.mock("@/nitro/engine", () => ({
  startBridge: (fn: typeof h.push) => {
    h.push = fn;
    return () => {};
  },
  bridgeSend: (type: string, payload: Record<string, unknown>) => type === "bridge.reply" && h.replies.push(payload),
  nitroCall: vi.fn(async (type: string, p: { name?: string; text?: string }) => {
    await Promise.resolve(); // like the engine: always async
    if (type === "calib.parseData") {
      const [head, ...rows] = p.text!.trim().split("\n");
      return { columns: head.split(","), rows: rows.map((r) => r.split(",").map(Number)), layout: "wide", timeColumn: "time", notes: [] };
    }
    if (type === "calib.suggestMapping") return { mappings: [] };
    if (type === "script.files") return { dir: "/x", files: h.files.map((name) => ({ name, size: 1, modified: 0, kind: "script" })) };
    if (type === "script.delete") return h.deleted.push(p.name!) && { deleted: p.name };
    throw new Error(type);
  }),
}));

let n = 0;
/** Push one action the way the engine does and wait for the app's reply. */
const call = async (action: string, args: Record<string, unknown> = {}) => {
  const id = ++n;
  h.push!({ bridge: id, action, args });
  await waitFor(() => expect(h.replies.some((r) => r.call === id)).toBe(true), { timeout: 10_000 }); // slow under a full parallel run
  return h.replies.find((r) => r.call === id) as { ok: boolean; result?: Record<string, unknown>; error?: string };
};

const parsed = { columns: ["time", "S1", "S2"], rows: [[0, 1, 2], [1, 3, 4]], layout: "wide" as const, timeColumn: "time", notes: [] };
const entry = (id: string): DatasetEntry => ({
  id, filename: `${id}.csv`, original: parsed, transforms: [], conditions: {},
  mapping: [
    { column: "time", target: null, confidence: 0, reason: "" },
    { column: "S1", target: "S1", confidence: 1, reason: "exact id" },
    { column: "S2", target: "S2", confidence: 1, reason: "exact id" },
  ],
});

const mount = () => {
  const store = createStore();
  render(
    <Provider store={store}>
      <ToastProvider>
        <AppBridge />
      </ToastProvider>
    </Provider>,
  );
  return store;
};

describe("action catalogue", () => {
  it("has exactly one entry per bridge handler", async () => {
    mount();
    // An unknown action's error names every handler the bridge has.
    const known = (await call("no.such.action")).error!.replace(/.*Known: /, "").replace(/\.$/, "").split(", ");
    expect(known.sort()).toEqual(Object.keys(CATALOGUE.actions).sort());
  });
});

describe("app bridge persistence", () => {
  afterEach(resetMockProjects);

  it("what an MCP client changes is saved: create, import data, rename, close, reopen", async () => {
    const store = mount();
    expect((await call("projects.create", { name: "Bridge test", antimony: "S1 -> S2; k1*S1\nk1 = 1; S1 = 10", simulate: false })).ok).toBe(true);
    const id = store.get(activeProjectFileAtom)!;
    expect((await call("calibrate.import", { csv: "time,S1\n0,10\n1,6", name: "mcp.csv" })).ok).toBe(true);
    expect((await call("projects.rename", { name: "Bridge renamed" })).ok).toBe(true);
    expect((await call("projects.close")).ok).toBe(true); // right away: no autosave has run
    await call("projects.create", { name: "Other", antimony: "S1 = 1", simulate: false }); // loads empty slices
    expect(store.get(datasetsAtom)).toEqual([]);

    expect((await getMockProject(id))!.calibration.datasets.map((d) => d.filename)).toEqual(["mcp.csv"]);
    expect((await call("projects.open", { name: "Bridge renamed" })).ok).toBe(true);
    expect(store.get(datasetsAtom).map((d) => d.original.rows)).toEqual([[[0, 10], [1, 6]]]);
  });
});

describe("app bridge project names", () => {
  afterEach(resetMockProjects);

  it("unnamed projects from code get distinct names; a given name is kept", async () => {
    mount();
    for (let i = 0; i < 2; i++) await call("projects.create", { antimony: "S1 = 1", simulate: false });
    await call("projects.create", { name: "Untitled", antimony: "S1 = 1", simulate: false });
    const names = (await call("projects.list")).result!.projects as { name: string }[];
    expect(names.map((p) => p.name).sort()).toEqual(["Untitled", "Untitled", "Untitled 2"]);
  });
});

describe("app bridge removal paths", () => {
  it("needs an open project", async () => {
    mount();
    expect((await call("projects.close")).error).toMatch(/No project is open/);
  });

  it("calibrate.data lists, edits and removes experiments; unknown ids never touch another one", async () => {
    const store = mount();
    store.set(activeProjectFileAtom, "p1" as ProjectId);
    store.set(datasetsAtom, [entry("exp1"), entry("exp2")]);

    expect((await call("calibrate.data")).result!.experiments).toHaveLength(2);
    expect((await call("calibrate.data", { id: "exp9", remove: true, confirm: true })).error).toMatch(/No experiment "exp9".*exp1, exp2/);
    expect((await call("calibrate.data", { id: "exp1", remove: true })).error).toMatch(/confirm:true/);
    expect((await call("calibrate.data", { id: "exp1", mapping: { nope: "S1" } })).error).toMatch(/not a column/);
    expect((await call("calibrate.data", { id: "exp1", conditions: { k1: null } })).error).toMatch(/no override of "k1"/);
    expect(store.get(datasetsAtom)).toHaveLength(2);

    expect((await call("calibrate.data", { id: "exp1", mapping: { S2: null }, conditions: { "init([S1])": 5 } })).ok).toBe(true);
    let exp1 = store.get(problemAtom).experiments.find((e) => e.id === "exp1")!;
    expect(Object.keys(exp1.observables)).toEqual(["S1"]);
    expect(exp1.conditions).toEqual({ "init([S1])": 5 });
    await call("calibrate.data", { id: "exp1", conditions: { "init([S1])": null } });
    exp1 = store.get(problemAtom).experiments.find((e) => e.id === "exp1")!;
    expect(exp1.conditions).toEqual({});

    const r = await call("calibrate.data", { id: "exp1", remove: true, confirm: true });
    expect(r.result!.removed).toBe("exp1");
    expect(store.get(datasetsAtom).map((d) => d.id)).toEqual(["exp2"]);
    expect(store.get(problemAtom).experiments.map((e) => e.id)).toEqual(["exp2"]); // problem stays in step with the data
  });

  it("calibrate.data renames, excludes rows, undoes, and rolls a bad request back whole", async () => {
    const store = mount();
    store.set(activeProjectFileAtom, "p1" as ProjectId);
    store.set(datasetsAtom, [entry("exp1"), entry("exp2")]);
    const bad = await call("calibrate.data", { id: "exp1", conditions: { k1: 2 }, exclude: [0], mapping: { nope: "S1" } });
    expect(bad.error).toMatch(/not a column/);
    expect(store.get(datasetsAtom)[0]).toEqual(entry("exp1")); // the condition and exclusion before the bad column are undone
    expect((await call("calibrate.data", { id: "exp1", rename: "exp2" })).error).toMatch(/not a unique identifier/);
    const r = await call("calibrate.data", { id: "exp1", exclude: [1], missing: "dropMissingRows", rename: "dose_a" });
    expect(r.ok).toBe(true);
    expect(store.get(problemAtom).experiments.find((e) => e.id === "dose_a")!.time).toEqual([0]);
    expect((await call("calibrate.data", { id: "dose_a", undo: true })).ok).toBe(true);
    expect(store.get(datasetsAtom)[0].transforms.map((t) => t.kind)).toEqual(["excludeRow"]);
    expect((await call("calibrate.data", { id: "dose_a", exclude: [9] })).error).toMatch(/Row 9 does not exist/);
    expect((await call("calibrate.export", { kind: "json" })).error).toMatch(/No calibration run yet/);
  });

  it("scripts.proposal needs a proposal; discard drops it", async () => {
    const store = mount();
    store.set(activeProjectFileAtom, "p1" as ProjectId);
    expect((await call("scripts.proposal", { decision: "discard" })).error).toMatch(/no proposed model/);
    store.set(proposalAtom, "S1 = 3");
    expect((await call("scripts.proposal", { decision: "maybe" })).error).toMatch(/one of: apply, discard/);
    expect((await call("scripts.proposal", { decision: "discard" })).result).toEqual({ discarded: true });
    expect(store.get(proposalAtom)).toBeNull();
  });

  it("scripts.delete needs confirm and an existing file", async () => {
    const store = mount();
    store.set(activeProjectFileAtom, "p1" as ProjectId);
    expect((await call("scripts.delete", { name: "a.py" })).error).toMatch(/confirm:true/);
    expect((await call("scripts.delete", { name: "b.py", confirm: true })).error).toMatch(/No file "b.py".*a\.py, out\.csv/);
    expect(h.deleted).toEqual([]);
    expect((await call("scripts.delete", { name: "a.py", confirm: true })).result).toEqual({ deleted: "a.py" });
    expect(h.deleted).toEqual(["a.py"]);
  });

  it("pathway.discard drops only a pending edit; sliders.reset rejects ids without a slider", async () => {
    const store = mount();
    store.set(activeProjectFileAtom, "p1" as ProjectId);
    expect((await call("pathway.discard")).error).toMatch(/No pending pathway edit/);
    store.set(pathwayPendingAtom, { antimony: "S1 = 1", validation: null, source: "ai" });
    expect((await call("pathway.discard")).ok).toBe(true);
    expect(store.get(pathwayPendingAtom)).toBeNull();
    expect((await call("sliders.reset", { ids: ["ghost"] })).error).toMatch(/no slider: ghost/);
    expect((await call("sliders.reset", { ids: "k1" })).error).toMatch(/list of names/);
  });
});
