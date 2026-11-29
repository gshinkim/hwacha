import { useEffect } from "react";
import { expect, it } from "vitest";
import { useSetAtom } from "jotai";
import { screen, fireEvent, waitFor } from "@testing-library/react";
import { renderWithinWorkspace } from "@/testing-utils/render.tsx";
import { simulationResultAtom } from "@/globals/simulation";
import PlotQuickActionsPanel from "../PlotQuickActionsPanel";

const SetResult = () => {
  const set = useSetAtom(simulationResultAtom);
  useEffect(() => {
    set({
      type: "timeCourse",
      columns: [
        { title: "time", values: [0, 10, 20] },
        { title: "[A]", values: [25, 3, 0] },
      ],
    });
  }, [set]);
  return null;
};

it("shows the autoscaled range and keeps it when autoscale is turned off", async () => {
  await renderWithinWorkspace(
    <>
      <SetResult />
      <PlotQuickActionsPanel />
    </>,
  );
  const maxY = () => screen.getByLabelText<HTMLInputElement>("Y Maximum");
  await waitFor(() => expect(maxY().value).toBe("25"));
  expect(maxY().disabled).toBe(true);

  fireEvent.click(screen.getByLabelText("Autoscale Y"));
  await waitFor(() => expect(maxY().disabled).toBe(false));
  expect(maxY().value).toBe("25");
});
