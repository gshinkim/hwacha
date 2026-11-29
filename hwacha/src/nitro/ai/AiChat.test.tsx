import { describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithinWorkspace } from "@/testing-utils/render";

const calls: { type: string; payload: Record<string, unknown> }[] = [];
vi.mock("@/nitro/engine", () => ({
  nitroCall: vi.fn(
    (type: string, payload: Record<string, unknown>, opts?: { onProgress?: (p: unknown) => void }) => {
      calls.push({ type, payload });
      if (type === "ai.providers")
        return Promise.resolve({
          default: "claude-code",
          providers: [
            { id: "claude-code", name: "Claude Code", available: true, path: "/opt/bin/claude", detail: "cli" },
            { id: "codex", name: "Codex", available: false, detail: "Codex CLI not found." },
            { id: "anthropic-key", name: "Anthropic API", available: false, detail: "Needs a key." },
          ],
        });
      opts?.onProgress?.({ delta: "Raise **k1**.\n" });
      return Promise.resolve({
        text: "Raise **k1**.\n```antimony\nS1 -> S2; k1*S1\nk1 = 2\n```",
        provider: "claude-code",
        proposals: [{ kind: "antimony", content: "S1 -> S2; k1*S1\nk1 = 2\n" }],
      });
    },
  ),
}));

import AiChat from "./AiChat";

window.HTMLElement.prototype.scrollIntoView = vi.fn();

describe("AiChat", () => {
  it("auto-selects the CLI, asks consent once, streams, and applies only on click", async () => {
    const onProposal = vi.fn();
    await renderWithinWorkspace(
      <AiChat context={{ antimony: "S1 -> S2; k1*S1\nk1 = 1\n" }} onProposal={onProposal} />,
    );
    expect(await screen.findByText("/opt/bin/claude")).toBeInTheDocument();
    expect(screen.getByLabelText("AI provider")).toHaveAttribute("data-value", "claude-code");

    await userEvent.type(screen.getByLabelText("Message input"), "faster?");
    await userEvent.click(screen.getByLabelText("Send message"));
    expect(screen.getByText(/Sends your model text to Claude Code/)).toBeInTheDocument();
    expect(calls.some((c) => c.type === "ai.chat")).toBe(false);

    await userEvent.click(screen.getByText("Allow and send"));
    const card = await screen.findByTestId("ai-proposal");
    const chat = calls.find((c) => c.type === "ai.chat")!;
    expect(chat.payload.provider).toBe("claude-code");
    expect((chat.payload.context as { antimony: string }).antimony).toContain("k1 = 1");
    expect(card).toHaveTextContent("+1 −1 lines");
    expect(onProposal).not.toHaveBeenCalled();

    await userEvent.click(screen.getByText("Show diff"));
    expect(screen.getByLabelText("Diff against current model")).toHaveTextContent("+ k1 = 2");
    await userEvent.click(screen.getByText("Apply to model"));
    expect(onProposal).toHaveBeenCalledWith("S1 -> S2; k1*S1\nk1 = 2\n");

    // consent is one-time: a second message goes straight out
    await userEvent.type(screen.getByLabelText("Message input"), "again");
    await userEvent.click(screen.getByLabelText("Send message"));
    await waitFor(() => expect(calls.filter((c) => c.type === "ai.chat")).toHaveLength(2));
  });
});
