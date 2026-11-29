import { describe, expect, it } from "vitest";
import { BridgeError, ENUMS, EXPORT_EXT, arg, capRows, deleteArgs, dispatch } from "./actions";
import { WORKSPACES } from "@/nitro/workspaces/registry";
import { PRESETS } from "@/nitro/calibration/RunStep";

describe("bridge dispatch", () => {
  const handlers = {
    echo: (a: Record<string, unknown>) => Promise.resolve({ got: a }),
    boom: () => Promise.reject(new BridgeError("nope")),
    empty: () => Promise.resolve(undefined),
  };

  it("runs a known action and wraps its result", async () => {
    expect(await dispatch(handlers, "echo", { x: 1 })).toEqual({ ok: true, result: { got: { x: 1 } } });
    expect(await dispatch(handlers, "echo", undefined)).toEqual({ ok: true, result: { got: {} } });
    expect(await dispatch(handlers, "empty", {})).toEqual({ ok: true, result: {} });
  });

  it("turns unknown actions, bad args and throws into ok:false", async () => {
    const u = await dispatch(handlers, "nope", {});
    expect(u.ok).toBe(false);
    expect(!u.ok && u.error).toMatch(/Unknown action "nope".*echo/);
    expect(await dispatch(handlers, "toString", {})).toMatchObject({ ok: false });
    expect(await dispatch(handlers, "echo", [1])).toEqual({ ok: false, error: "args must be an object." });
    expect(await dispatch(handlers, "boom", {})).toEqual({ ok: false, error: "nope" });
  });
});

describe("bridge args", () => {
  it("reads and rejects typed arguments", () => {
    expect(arg.str({ a: "x" }, "a")).toBe("x");
    expect(arg.str({}, "a")).toBeUndefined();
    expect(() => arg.str({}, "a", true)).toThrow(/Missing argument "a"/);
    expect(() => arg.str({ a: 3 }, "a")).toThrow(/must be text/);
    expect(() => arg.num({ a: NaN }, "a")).toThrow(/finite number/);
    expect(() => arg.int({ a: 1.5 }, "a", 2)).toThrow(/whole number >= 2/);
    expect(() => arg.bool({ a: "yes" }, "a")).toThrow(/true or false/);
    expect(arg.oneOf({ m: "trf" }, "m", ["trf", "lm"])).toBe("trf");
    expect(() => arg.oneOf({ m: "x" }, "m", ["trf", "lm"])).toThrow(/one of: trf, lm/);
  });

  it("projects.delete needs confirm:true", () => {
    expect(() => deleteArgs({ id: "p1" })).toThrow(/confirm:true/);
    expect(() => deleteArgs({ id: "p1", confirm: "true" })).toThrow(/confirm:true/);
    expect(() => deleteArgs({ confirm: true })).toThrow(/Missing argument "id"/);
    expect(deleteArgs({ id: "p1", confirm: true })).toBe("p1");
    // the same gate for scripts.delete / calibrate.data remove, keyed by their own argument
    expect(() => deleteArgs({ name: "a.py" }, "name", "this file")).toThrow(/confirm:true to delete this file/);
    expect(() => deleteArgs({ confirm: true }, "name", "this file")).toThrow(/Missing argument "name"/);
    expect(deleteArgs({ name: "a.py", confirm: true }, "name", "this file")).toBe("a.py");
  });

  it("caps rows evenly and says so", () => {
    const rows = Array.from({ length: 5001 }, (_, i) => i);
    const c = capRows(rows, 2000);
    expect(c.rows).toHaveLength(2000);
    expect(c.rows[0]).toBe(0);
    expect(c.rows.at(-1)).toBe(5000);
    expect(c.downsampled).toMatch(/5001 rows downsampled to 2000/);
    expect(capRows([1, 2])).toEqual({ rows: [1, 2] });
  });
});

describe("catalogue enums match what the window has", () => {
  it("project tabs, presets and export kinds", () => {
    expect(ENUMS.projectTabs).toEqual(["Model", ...WORKSPACES.map((w) => w.tab)]);
    expect(ENUMS.presets).toEqual(Object.keys(PRESETS));
    expect(ENUMS.exportKinds.sort()).toEqual(Object.keys(EXPORT_EXT).sort());
  });
});
