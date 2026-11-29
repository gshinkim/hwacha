import { afterEach, describe, expect, it, vi } from "vitest";
import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithinWorkspace } from "@/testing-utils/render";

const h = vi.hoisted(() => ({ release: null as null | (() => void) }));
vi.mock("@/nitro/engine", () => ({
  nitroCall: vi.fn((type: string, _p: unknown, o?: { onProgress?: (p: unknown) => void }) => {
    if (type === "ai.providers")
      return Promise.resolve({ default: "codex", providers: [{ id: "codex", name: "Codex", available: true, detail: "cli" }] });
    if (type === "ai.chat") {
      o?.onProgress?.({ delta: "Partial answer" });
      // held open until the test releases it: a reply still streaming
      return new Promise((resolve) => (h.release = () => resolve({ text: "Partial answer", proposals: [] })));
    }
    return Promise.reject(new Error(type));
  }),
}));

import { useState } from "react";
import ChatPanel from "../ChatPanel";

/** The chat panel with a Hide/Show switch, like the View menu's Chat item (App unmounts the panel when hidden). */
const Toggle = () => {
  const [open, setOpen] = useState(true);
  return (
    <>
      <button onClick={() => setOpen((o) => !o)}>toggle chat</button>
      {open && <ChatPanel visible={true} />}
    </>
  );
};

window.HTMLElement.prototype.scrollIntoView = vi.fn();
afterEach(() => localStorage.clear());

const ask = async (text: string) => {
  await userEvent.type(screen.getByLabelText("Message input"), text);
  await userEvent.click(screen.getByLabelText("Send message"));
  const allow = screen.queryByText("Allow and send");
  if (allow) await userEvent.click(allow);
};

describe("chat survives closing the chat panel", () => {
  it("shows the conversation again after the panel is closed and reopened", async () => {
    await renderWithinWorkspace(<Toggle />);
    await screen.findByText("cli");
    await ask("Hello there");
    act(() => h.release!());
    await userEvent.click(screen.getByText("toggle chat"));
    await userEvent.click(screen.getByText("toggle chat"));
    expect(await screen.findByText("Hello there")).toBeInTheDocument();
    // the next message adds to that conversation; it used to replace it with only the new turn
    await ask("Second");
    act(() => h.release!());
    await userEvent.click(screen.getByText("toggle chat"));
    await userEvent.click(screen.getByText("toggle chat"));
    expect(await screen.findByText("Second")).toBeInTheDocument();
    expect(screen.getByText("Hello there")).toBeInTheDocument();
  });
});
