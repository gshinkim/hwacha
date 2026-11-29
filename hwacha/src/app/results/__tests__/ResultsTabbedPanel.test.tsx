import { it, expect } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithinWorkspace } from "@/testing-utils/render";
import ResultTabbedPanel from "../ResultsTabbedPanel";

it("points at Simulate only when a project is open", async () => {
  await renderWithinWorkspace(<ResultTabbedPanel />);
  expect(screen.getByText(/Press Simulate/)).toBeInTheDocument();
});

it("asks for a project instead of Simulate when none is open", async () => {
  await renderWithinWorkspace(<ResultTabbedPanel />, { shouldStubActiveFile: false });
  expect(screen.getByText("Open or create a project to see results.")).toBeInTheDocument();
  expect(screen.queryByText(/Press Simulate/)).not.toBeInTheDocument();
});
