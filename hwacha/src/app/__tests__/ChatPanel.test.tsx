import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithinWorkspace } from "@/testing-utils/render";

vi.mock("@/nitro/engine", () => ({
  nitroCall: vi.fn((type: string) =>
    type === "ai.providers"
      ? Promise.resolve({
          default: "codex",
          providers: [
            { id: "claude-code", name: "Claude Code", available: false, detail: "Claude Code CLI not found." },
            { id: "codex", name: "Codex", available: true, path: "/usr/local/bin/codex", detail: "cli" },
          ],
        })
      : Promise.reject(new Error("Nitro engine connection closed.")),
  ),
}));

import ChatPanel from "../ChatPanel";

window.HTMLElement.prototype.scrollIntoView = vi.fn();

describe("ChatPanel", () => {
  beforeEach(() => localStorage.clear());

  it("defaults to the detected provider and shows engine errors in the thread", async () => {
    await renderWithinWorkspace(<ChatPanel visible={true} />);
    expect(await screen.findByText("/usr/local/bin/codex")).toBeInTheDocument();

    await userEvent.type(screen.getByLabelText("Message input"), "Hello");
    await userEvent.click(screen.getByLabelText("Send message"));
    await userEvent.click(screen.getByText("Allow and send"));
    await screen.findByText("Error: Nitro engine connection closed.");
    const bubbles = screen.getAllByTestId("chat-message");
    expect(bubbles[bubbles.length - 1].className).toMatch(/errorBubble/);
  });

  it("keeps the verified API key settings", async () => {
    await renderWithinWorkspace(<ChatPanel visible={true} />);
    await userEvent.click(screen.getByLabelText("Chat Settings"));
    expect(screen.getByPlaceholderText("Enter OpenAI API key")).toBeInTheDocument();
    expect(screen.getByPlaceholderText("Enter Claude API key")).toBeInTheDocument();
  });
});
