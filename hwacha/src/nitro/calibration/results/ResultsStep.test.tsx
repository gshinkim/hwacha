import { describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useHydrateAtoms } from "jotai/utils";

import { renderWithinWorkspace } from "@/testing-utils/render";
import ResultsStep from "../ResultsStep";
import { runsAtom, selectedRunAtom } from "../state";
import type { CalibrationRun } from "../types";

vi.mock("./Chart", () => ({ default: () => <div data-testid="chart" /> }));

const run = (id: number, status: CalibrationRun["result"]["status"], k1: number): CalibrationRun => ({
  id,
  problem: {
    experiments: [{ id: "exp1", conditions: {}, time: [0, 1], observables: { S1: { expr: "S1", values: [10, 6], sd: [0.5, 0.5] } } }],
    parameters: [{ id: "k1", value: 0.3, lower: 1e-3, upper: 10, scale: "log10", fit: true, boundSource: "heuristic" }],
    objective: "sse", method: "multistart",
    options: { starts: 3, sampler: "lhs", seed: 0, maxiter: null, local: "trf" },
  },
  result: {
    status, message: "ftol reached",
    parameters: [{ id: "k1", estimate: k1, ci95: null, atBound: id === 2 }],
    cost: 0.1, rmse: 0.2, aic: 1, bic: 2, nEvals: 40, nFailures: 0, runtimeSec: 0.5, conditionNumber: 1e12,
    starts: [{ cost: 0.1, status: "ok" }, { cost: null, status: "failed" }, { cost: 0.3, status: "ok" }],
    trajectories: { exp1: { time: [0, 1], S1: [10, 6.1] } },
    residuals: { exp1: { S1: [0, -0.1] } },
    antimony: `k1 = ${k1};`,
  },
});

const Seed = ({ children }: { children: React.ReactNode }) => {
  useHydrateAtoms([[runsAtom, [run(1, "converged", 0.51), run(2, "maxiter", 0.7)]], [selectedRunAtom, 1]] as const);
  return children;
};

describe("ResultsStep", () => {
  it("shows status, CI honesty, failed starts, comparison and the apply diff", async () => {
    await renderWithinWorkspace(<Seed><ResultsStep /></Seed>);
    expect(screen.getByRole("status")).toHaveTextContent(/^Converged/);
    expect(screen.queryByText(/optimal/i)).not.toBeInTheDocument();
    expect(screen.getByText("not available: ill-conditioned")).toBeInTheDocument();
    expect(screen.getByText(/1 of 3 starts failed/)).toBeInTheDocument();
    expect(screen.getByText(/Compare runs/)).toBeInTheDocument();

    await userEvent.click(screen.getByText("Apply to model…"));
    expect(await screen.findByText("Apply run #1 to model")).toBeInTheDocument();
    expect(screen.getByText("(absent)")).toBeInTheDocument(); // k1 not in the test editor model
    expect(screen.getAllByText("0.51").length).toBeGreaterThan(0);
  });
});
