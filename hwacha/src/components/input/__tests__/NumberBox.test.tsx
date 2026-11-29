import { it, expect, vi } from "vitest";
import { screen, render, fireEvent } from "@testing-library/react";
import NumberBox from "../NumberBox";

it("shows the validator's reason and keeps the old value when input is rejected", () => {
  const onChange = vi.fn();
  render(
    <NumberBox
      name="end"
      value={20}
      onChange={onChange}
      validator={(v) => (v > 0 ? true : "Must be above 0")}
    />,
  );
  const box = screen.getByRole("spinbutton");
  fireEvent.focus(box);
  fireEvent.change(box, { target: { value: "-5" } });
  fireEvent.blur(box);

  expect(onChange).not.toHaveBeenCalled();
  expect(box).toHaveValue(20);
  expect(box).toHaveAttribute("aria-invalid", "true");
  expect(screen.getByRole("alert")).toHaveTextContent("Must be above 0");

  fireEvent.change(box, { target: { value: "7" } });
  fireEvent.blur(box);
  expect(onChange).toHaveBeenCalledWith(7);
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});
