import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithinWorkspace } from "@/testing-utils/render";
import { createStore } from "jotai";
import { jevApiKeyAtom } from "@/globals/chat";

const calls: { type: string; payload: Record<string, unknown> }[] = [];
const chatReply = {
  text: "Raise **k1**.\n```antimony\nS1 -> S2; k1*S1\nk1 = 2\n```",
  provider: "claude-code",
  session: "session-1",
  proposals: [{ kind: "antimony", content: "S1 -> S2; k1*S1\nk1 = 2\n" }],
  skills: { auto: [["mca", 0.9]], hint: [["tellurium", 0.6]], ms: 1 },
};
let routerFails = false;
let holdChat = false;
let finishChat: (() => void) | undefined;
let reply = chatReply;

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
      if (type === "ai.skills")
        return Promise.resolve({
          agent: "# Model scientist",
          skills: [{ name: "mca", description: "Control coefficients" }],
          layla: { ready: false, missing: ["/example/model.safetensors"], script: "scripts/setup-layla.sh" },
        });
      if (type === "ai.router_test")
        return Promise.resolve(routerFails
          ? { ok: false, error: "Layla call timed out after 20s" }
          : { ok: true, p: { tellurium: 0.9 }, ms: 12 });
      if (payload.maxEffort) opts?.onProgress?.({ phase: "MCA frame" });
      opts?.onProgress?.({ router: reply.skills });
      opts?.onProgress?.({ delta: "Raise **k1**.\n" });
      if (holdChat) return new Promise((resolve) => { finishChat = () => resolve(reply); });
      return Promise.resolve(reply);
    },
  ),
}));

import AiChat from "./AiChat";

window.HTMLElement.prototype.scrollIntoView = vi.fn();

beforeEach(() => {
  calls.length = 0;
  routerFails = false;
  holdChat = false;
  finishChat = undefined;
  reply = chatReply;
  localStorage.removeItem("chat_assistantSettings");
});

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
    expect(screen.getByText("Skills loaded · mca")).toBeInTheDocument();
    expect(screen.getByText("Skills hinted · tellurium")).toBeInTheDocument();
    expect(onProposal).not.toHaveBeenCalled();

    await userEvent.click(screen.getByText("Show diff"));
    expect(screen.getByLabelText("Diff against current model")).toHaveTextContent("+ k1 = 2");
    await userEvent.click(screen.getByText("Apply to model"));
    expect(onProposal).toHaveBeenCalledWith("S1 -> S2; k1*S1\nk1 = 2\n");

    // consent is one-time: a second message goes straight out
    reply = { ...chatReply, session: "session-2", skills: { ...chatReply.skills, auto: [["tellurium", 0.9]] } };
    await userEvent.type(screen.getByLabelText("Message input"), "again");
    await userEvent.click(screen.getByLabelText("Send message"));
    await waitFor(() => expect(calls.filter((c) => c.type === "ai.chat")).toHaveLength(2));
    expect(calls.filter((c) => c.type === "ai.chat")[1].payload).toMatchObject({
      session: "session-1", loadedSkills: ["mca"],
    });
    await userEvent.type(screen.getByLabelText("Message input"), "once more");
    await userEvent.click(screen.getByLabelText("Send message"));
    await waitFor(() => expect(calls.filter((c) => c.type === "ai.chat")).toHaveLength(3));
    expect(calls.filter((c) => c.type === "ai.chat")[2].payload).toMatchObject({
      session: "session-2", loadedSkills: ["tellurium"],
    });
  });

  it("claims ⌘↵ in the message box so the window-wide Run shortcut does not also fire", async () => {
    await renderWithinWorkspace(<AiChat context={{ antimony: "" }} onProposal={vi.fn()} />);
    await screen.findByText("/opt/bin/claude");
    const seen: boolean[] = [];
    // the Run shortcut (useIridiumStartup) listens on window and skips events already defaultPrevented
    const onKey = (e: KeyboardEvent) => seen.push(e.defaultPrevented);
    window.addEventListener("keydown", onKey);
    const box = screen.getByLabelText("Message input");
    fireEvent.keyDown(box, { key: "Enter", metaKey: true });
    fireEvent.keyDown(box, { key: "a", metaKey: true });
    window.removeEventListener("keydown", onKey);
    expect(seen).toEqual([true, false]);
  });

  it("shows router test results and runtime details", async () => {
    await renderWithinWorkspace(<AiChat context={{}} />);
    await userEvent.click(screen.getByText("Assistant settings"));
    expect(await screen.findByText("Layla needs setup.")).toBeInTheDocument();
    expect(screen.getByText("/example/model.safetensors")).toBeInTheDocument();
    expect(screen.getByText("Installed Skills (1)")).toBeVisible();
    expect(screen.getByText("Control coefficients")).toBeInTheDocument();
    expect(screen.getByText("Agent definition")).toBeVisible();
    expect(screen.getByText("# Model scientist")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Test" }));
    expect(await screen.findByText(/tellurium 0\.90/)).toBeInTheDocument();
    routerFails = true;
    await userEvent.click(screen.getByRole("button", { name: "Test" }));
    expect(await screen.findByText("Layla call timed out after 20s")).toBeInTheDocument();
  });

  it("requires a fresh Jev key and opt-in, and sends the key only to the engine", async () => {
    localStorage.setItem("chat_assistantSettings", JSON.stringify({
      enabled: true, provider: "jev", auto: true, maxEffort: false,
    }));
    const onMessagesChange = vi.fn();
    await renderWithinWorkspace(<AiChat context={{}} onMessagesChange={onMessagesChange} />);
    await screen.findByText("/opt/bin/claude");
    await userEvent.click(screen.getByText("Assistant settings"));
    expect(screen.getByLabelText("Recommend Skills")).toBeDisabled();
    expect(screen.getByLabelText("Recommend Skills")).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Test" })).toBeDisabled();

    await userEvent.type(screen.getByLabelText("Message input"), "question");
    await userEvent.click(screen.getByLabelText("Send message"));
    await userEvent.click(screen.getByText("Allow and send"));
    expect(calls.find((c) => c.type === "ai.chat")?.payload.router).toEqual({
      enabled: false, provider: "jev", auto: true, key: undefined,
    });
    expect(calls.some((c) => c.type === "ai.router_test")).toBe(false);

    const marker = crypto.randomUUID();
    await userEvent.type(screen.getByLabelText("Jev API key"), marker);
    fireEvent.click(screen.getByRole("button", { name: "Save key" }));
    expect(screen.getByLabelText("Recommend Skills")).toBeEnabled();
    expect(screen.getByLabelText("Recommend Skills")).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Test" })).toBeDisabled();
    fireEvent.click(screen.getByLabelText("Recommend Skills"));
    expect(screen.getByLabelText("Recommend Skills")).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Test" }));
    await screen.findByText(/tellurium 0\.90/);
    expect(calls.find((c) => c.type === "ai.router_test")?.payload).toEqual({
      router: { enabled: true, provider: "jev", auto: true, key: marker },
    });
    await userEvent.type(screen.getByLabelText("Message input"), "second question");
    await userEvent.click(screen.getByRole("button", { name: "Send message" }));
    const latest = calls.filter((c) => c.type === "ai.chat").at(-1)?.payload;
    expect(latest?.router).toMatchObject({ enabled: true, key: marker });
    expect(JSON.stringify(latest?.messages)).not.toContain(marker);
    expect(JSON.stringify(onMessagesChange.mock.calls)).not.toContain(marker);
    for (let i = 0; i < localStorage.length; i++) {
      expect(localStorage.getItem(localStorage.key(i)!)).not.toContain(marker);
    }
    await userEvent.click(screen.getByRole("button", { name: "Remove Jev key" }));
    expect(screen.getByRole("button", { name: "Test" })).toBeDisabled();
  });

  it("keeps the Jev key in memory", () => {
    const marker = crypto.randomUUID();
    const store = createStore();
    store.set(jevApiKeyAtom, marker);
    expect(store.get(jevApiKeyAtom)).toBe(marker);
    expect(createStore().get(jevApiKeyAtom)).toBeNull();
    for (let i = 0; i < localStorage.length; i++) {
      expect(localStorage.getItem(localStorage.key(i)!)).not.toContain(marker);
    }
  });

  it("shows the current Max Effort phase and sends a fresh session", async () => {
    holdChat = true;
    await renderWithinWorkspace(<AiChat context={{}} />);
    await screen.findByText("/opt/bin/claude");
    await userEvent.click(screen.getByText("Assistant settings"));
    const maxEffort = screen.getByRole("checkbox", { name: "Max Effort" });
    fireEvent.click(maxEffort);
    expect(maxEffort).toBeChecked();
    await userEvent.type(screen.getByLabelText("Message input"), "question");
    await userEvent.click(screen.getByLabelText("Send message"));
    await userEvent.click(screen.getByText("Allow and send"));
    expect(calls.find((c) => c.type === "ai.chat")?.payload).toMatchObject({
      maxEffort: true, session: undefined, loadedSkills: [],
    });
    expect(await screen.findByText("Max Effort · MCA frame")).toBeInTheDocument();
    await act(() => Promise.resolve(finishChat?.()));
    expect(screen.queryByText("Max Effort · MCA frame")).not.toBeInTheDocument();
  });
});
