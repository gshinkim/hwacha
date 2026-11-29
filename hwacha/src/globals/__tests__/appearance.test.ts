import { describe, expect, it } from "vitest";
import { resolveTheme } from "../appearance";

describe("resolveTheme", () => {
  it("keeps a known theme and falls back to the system theme for anything else", () => {
    expect(resolveTheme("Monokai", "Dark")).toBe("Monokai");
    expect(resolveTheme("Automatic", "Dark")).toBe("Dark");
    expect(resolveTheme("System", "Light")).toBe("Light"); // raw value that crashed the editor
    expect(resolveTheme(undefined, "Light")).toBe("Light");
  });
});
