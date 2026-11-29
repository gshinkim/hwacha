import { describe, expect, it, vi } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { Provider, createStore } from "jotai";
import { problemAtom } from "../state";
import DataStep from "../DataStep";

vi.mock("@/nitro/engine", () => ({
  nitroCall: vi.fn((type: string) => Promise.resolve().then(() => {
    if (type === "model.info") return { floating: ["S1"], boundary: [], parameters: ["k1"], reactions: ["J1"] };
    if (type === "calib.parseData")
      return { columns: ["time", "S1"], rows: [[0, 1], [1, null], [2, 3]], layout: "wide", timeColumn: "time", notes: [] };
    if (type === "calib.suggestMapping")
      return { mappings: [{ column: "S1", target: "S1", confidence: 1, reason: "exact id" }] };
    throw new Error(type);
  })),
}));

describe("DataStep", () => {
  it("pasted data becomes an experiment in problemAtom; drop-row policy is recorded and undoable", async () => {
    const store = createStore();
    render(
      <Provider store={store}>
        <DataStep />
      </Provider>,
    );
    fireEvent.click(screen.getByText("Paste…"));
    fireEvent.change(screen.getByLabelText("Pasted data"), { target: { value: "time,S1\n0,1" } });
    fireEvent.click(screen.getByText("Add as experiment"));
    await waitFor(() => expect(store.get(problemAtom).experiments).toHaveLength(1));
    const exp = store.get(problemAtom).experiments[0];
    expect(exp.id).toBe("exp1");
    expect(exp.observables.S1.values).toEqual([1, null, 3]);

    fireEvent.click(screen.getByLabelText("drop row"));
    expect(store.get(problemAtom).experiments[0].time).toEqual([0, 2]);
    fireEvent.click(screen.getByText("Undo"));
    expect(store.get(problemAtom).experiments[0].time).toEqual([0, 1, 2]);
  });
});
