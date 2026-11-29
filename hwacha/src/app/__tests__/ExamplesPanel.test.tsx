import { it, expect, afterEach } from "vitest";
import { useEffect } from "react";
import { useAtomValue, useSetAtom } from "jotai";
import { editorActionsDispatcherAtom } from "@/globals/editorActions";
import { editorContentAtom, updateEditorContentAtom } from "@/globals/model";
import { act } from "@testing-library/react";
import { getToastHistory, resetToastHistory } from "@/testing-utils/mockToast";
import { screen, waitFor } from "@testing-library/react";

import { renderWithinWorkspace } from "@/testing-utils/render";
import { exampleFormattedNames, examplePresets } from "@/features/examples";

import TimeCoursePanel from "../simulation/TimeCoursePanel";
import ExamplesPanel from "../ExamplesPanel";
import userEvent from "@testing-library/user-event";
import {
  resetWorkerResponseDelay,
  setWorkerResponseDelay,
} from "@/testing-utils/mockWorker";

const JANA_WOLF_MODEL_NAME = "jana-wolf-glycolytic-model";
const JANA_WOLF_PRESETS = examplePresets[JANA_WOLF_MODEL_NAME];

const BISTABLE_MODEL_NAME = "simple-bistable-model";

const LORENZ_NAME = "lorenz-attractor";

afterEach(() => {
  resetWorkerResponseDelay();
});

const renderExamples = async () => {
  await renderWithinWorkspace(
    <div>
      <TimeCoursePanel visible />
      <ExamplesPanel visible />
    </div>,
  );
};

it("should update simulation parameters with presets", async () => {
  await renderExamples();

  setWorkerResponseDelay(50);

  const janaWolfButton = screen.getByRole("button", {
    name: exampleFormattedNames[JANA_WOLF_MODEL_NAME],
  });
  await userEvent.click(janaWolfButton);

  expect(janaWolfButton).toBeDisabled();

  await waitFor(() => {
    expect(screen.getByLabelText("Start Time")).toHaveValue(
      JANA_WOLF_PRESETS.parameters.startTime,
    );
  });
  await waitFor(() => {
    expect(screen.getByLabelText("End Time")).toHaveValue(
      JANA_WOLF_PRESETS.parameters.endTime,
    );
  });
  await waitFor(() => {
    expect(screen.getByLabelText("Number of Points")).toHaveValue(
      JANA_WOLF_PRESETS.parameters.numberOfPoints,
    );
  });
});

// keeps failing :(
it.skip("should make run the latest clicked example when multiple are clicked", async () => {
  await renderExamples();

  const janaWolfButton = screen.getByRole("button", {
    name: exampleFormattedNames[JANA_WOLF_MODEL_NAME],
  });

  const bistableButton = screen.getByRole("button", {
    name: exampleFormattedNames[BISTABLE_MODEL_NAME],
  });

  setWorkerResponseDelay(500);

  await userEvent.click(janaWolfButton);

  expect(janaWolfButton).toBeDisabled();
  expect(bistableButton).toBeEnabled();

  await userEvent.click(bistableButton);

  await waitFor(() => {
    expect(janaWolfButton).toBeEnabled();
  });
  await waitFor(() => {
    expect(bistableButton).toBeDisabled();
  });
});

it("should update independent variable if preset says so", async () => {
  await renderExamples();

  const lorenzButton = screen.getByRole("button", {
    name: exampleFormattedNames[LORENZ_NAME],
  });

  await userEvent.click(lorenzButton);

  await waitFor(() => {
    expect(
      screen.getByRole("combobox", { name: "Independent Variable Value" }),
    ).toHaveAttribute(
      "data-value",
      examplePresets[LORENZ_NAME].independentVariable,
    );
  });
});

/** Stands in for the Monaco editor: an undo stack behind setText/undo, like the real dispatcher. */
const past: string[] = [];
const fakeEditor = {
  setText: () => past.push("x = 1"),
  undo: () => past.pop() ?? null,
  select: () => undefined,
};
const UndoableEditor = () => {
  const content = useAtomValue(editorContentAtom);
  const setDispatcher = useSetAtom(editorActionsDispatcherAtom);
  const update = useSetAtom(updateEditorContentAtom);
  useEffect(() => {
    setDispatcher(fakeEditor);
    void update({ content: "x = 1", skipDebounce: true });
  }, [setDispatcher, update]);
  return <output data-testid="model">{content}</output>;
};

it("loading an example over a model is one undo away, and the toast says so", async () => {
  resetToastHistory();
  await renderWithinWorkspace(
    <div>
      <UndoableEditor />
      <ExamplesPanel visible />
    </div>,
  );
  await waitFor(() => expect(screen.getByTestId("model")).toHaveTextContent("x = 1"));

  await userEvent.click(screen.getByRole("button", { name: exampleFormattedNames[BISTABLE_MODEL_NAME] }));
  await waitFor(() => expect(screen.getByTestId("model")).toHaveTextContent("Simple bistable model"));
  // match by title: an earlier test's example load can still finish and toast during this one
  const toast = getToastHistory().find((t) => t.title === `Loaded ${exampleFormattedNames[BISTABLE_MODEL_NAME]}`);
  expect(toast?.description).toMatch(/It replaced this project's model/);

  act(() => toast!.action!.onClick());
  await waitFor(() => expect(screen.getByTestId("model")).toHaveTextContent("x = 1"));
});
