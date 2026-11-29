import { it, expect } from "vitest";
import { useEffect } from "react";
import { useAtomValue, useSetAtom } from "jotai";
import { datasetsAtom, type Dataset } from "@/globals/overlays";
import { getToastHistory } from "@/testing-utils/mockToast";

import { currentVeryRightPanelAtom } from "@/globals/layout";
import { renderWithinWorkspace } from "@/testing-utils/render";
import PlotQuickActionsPanel from "../results/PlotQuickActionsPanel";
import userEvent from "@testing-library/user-event";
import { act, screen } from "@testing-library/react";

it("should let you toggle plot settings", async () => {
  const ITS_OPEN_TEXT = "ITS OPEN!";
  const ITS_CLOSE_TEXT = "ITS CLOSED!";
  const PlotSettingsTestComponent = () => {
    const currentVeryRightPanel = useAtomValue(currentVeryRightPanelAtom);
    return currentVeryRightPanel === "Plot Settings" ? (
      <p>{ITS_OPEN_TEXT}</p>
    ) : (
      <p>{ITS_CLOSE_TEXT}</p>
    );
  };

  await renderWithinWorkspace(
    <>
      <PlotSettingsTestComponent />
      <PlotQuickActionsPanel />
    </>,
  );

  expect(screen.getByText(ITS_CLOSE_TEXT)).toBeInTheDocument();

  await userEvent.click(screen.getByText("Edit Graph"));

  expect(screen.getByText(ITS_OPEN_TEXT)).toBeInTheDocument();

  await userEvent.click(screen.getByText("Close Settings"));

  expect(screen.getByText(ITS_CLOSE_TEXT)).toBeInTheDocument();
});

it("should let you toggle overlays", async () => {
  const ITS_OPEN_TEXT = "ITS OPEN!";
  const ITS_CLOSE_TEXT = "ITS CLOSED!";
  const PlotSettingsTestComponent = () => {
    const currentVeryRightPanel = useAtomValue(currentVeryRightPanelAtom);
    return currentVeryRightPanel === "Overlays" ? (
      <p>{ITS_OPEN_TEXT}</p>
    ) : (
      <p>{ITS_CLOSE_TEXT}</p>
    );
  };

  await renderWithinWorkspace(
    <>
      <PlotSettingsTestComponent />
      <PlotQuickActionsPanel />
    </>,
  );

  expect(screen.getByText(ITS_CLOSE_TEXT)).toBeInTheDocument();

  await userEvent.click(screen.getByText("Load Experimental Data"));

  expect(screen.getByText(ITS_OPEN_TEXT)).toBeInTheDocument();

  await userEvent.click(screen.getByText("Close Overlay Data"));

  expect(screen.getByText(ITS_CLOSE_TEXT)).toBeInTheDocument();
});

it("should undo Clear Experimental Data from the toast", async () => {
  const dataset: Dataset = {
    name: "exp1",
    enabled: true,
    independentVariableName: "time",
    variables: {},
    size: 1,
    columns: [{ title: "time", values: [0] }],
  };
  const Seed = () => {
    const set = useSetAtom(datasetsAtom);
    useEffect(() => set([dataset]), [set]);
    return null;
  };
  const Count = () => <p>datasets: {useAtomValue(datasetsAtom).length}</p>;

  await renderWithinWorkspace(
    <>
      <Seed />
      <Count />
      <PlotQuickActionsPanel />
    </>,
  );
  expect(await screen.findByText("datasets: 1")).toBeInTheDocument();

  await userEvent.click(screen.getByText("Clear Experimental Data"));
  expect(screen.getByText("datasets: 0")).toBeInTheDocument();

  const toast = getToastHistory().at(-1);
  expect(toast?.action?.label).toBe("Undo");
  act(() => toast?.action?.onClick());
  expect(screen.getByText("datasets: 1")).toBeInTheDocument();
});
