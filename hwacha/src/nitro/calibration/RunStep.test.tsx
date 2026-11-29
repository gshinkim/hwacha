import { it, expect } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithinWorkspace } from "@/testing-utils/render";
import RunStep from "./RunStep";

it("Advanced is a disclosure: aria-expanded (which turns the chevron) follows the state", async () => {
  await renderWithinWorkspace(<RunStep />);
  const toggle = screen.getByRole("button", { name: "Advanced" });
  expect(toggle).toHaveAttribute("aria-expanded", "false");

  await userEvent.click(toggle);
  expect(screen.getByRole("button", { name: "Hide advanced" })).toHaveAttribute("aria-expanded", "true");
});
