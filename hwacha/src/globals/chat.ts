import { atom, type Getter, type Setter } from "jotai";
import { atomWithStorage } from "jotai/utils";
import type { Proposal } from "@/nitro/ai/logic";
import { activeProjectFileAtom } from "./project";

// TODO: Put all the settings under one chat settings object

// API keys stay in memory only (never localStorage), matching the server's promise in ai.py.
export const openAiApiKeyAtom = atom<string | null>(null);
export const claudeApiKeyAtom = atom<string | null>(null);
export const jevApiKeyAtom = atom<string | null>(null);

export interface AssistantSettings {
  enabled: boolean;
  provider: "layla" | "jev";
  auto: boolean;
  maxEffort: boolean;
}

export const assistantSettingsAtom = atomWithStorage<AssistantSettings>("chat_assistantSettings", {
  enabled: false,
  provider: "layla",
  auto: false,
  maxEffort: false,
});

export const DEFAULT_SYSTEM_PROMPT =
  "You are a systems biologist assistant that specializes in a biological compound and reaction modeling language named Antimony that is based off of SBML, help the user debug and analyze their models that are written in Antimony";

export const MASTER_PROMPT =
  "You should always use LaTeX for math equations. You can use inline math like $E=mc^2$ or block math like $$E=mc^2$$.";

export const systemPromptAtom = atomWithStorage<string>(
  "chat_systemPrompt",
  DEFAULT_SYSTEM_PROMPT,
);

export const AVAILABLE_MODELS = [
  { id: "gpt-5.2", name: "GPT-5.2", provider: "openai" },
  { id: "gpt-5.1", name: "GPT-5.1", provider: "openai" },
  { id: "gpt-5", name: "GPT-5", provider: "openai" },
  { id: "gpt-5-mini", name: "GPT-5 mini", provider: "openai" },
  { id: "gpt-5-nano", name: "GPT-5 nano", provider: "openai" },
  { id: "gpt-4o", name: "GPT-4o", provider: "openai" },
  { id: "gpt-4o-mini", name: "GPT-4o Mini", provider: "openai" },
  { id: "claude-opus-4-6", name: "Claude 4.6 Opus", provider: "anthropic" },
  { id: "claude-sonnet-4-6", name: "Claude 4.6 Sonnet", provider: "anthropic" },
  {
    id: "claude-haiku-4-5-20251001",
    name: "Claude 4.5 Haiku",
    provider: "anthropic",
  },
];

export const modelAtom = atom<string>("gpt-4o");

export type ChatRole = "user" | "llm";

/** One chat turn, as shown and as saved: proposals and the "Stopped." mark included. */
export interface ChatMessage {
  id: string;
  role: ChatRole;
  text: string;
  isError?: boolean;
  skills?: { loaded: string[]; hinted: string[] };
  proposals?: Proposal[];
  stopped?: boolean;
}

export interface ChatConversation {
  id: string;
  title?: string;
  messages: ChatMessage[];
  unixTimestampMs: number;
}

/** A project's chat (the `chat` slice, saved with the project): the Chat panel's conversations, the one it shows,
 *  and the Pathway tab's chat. */
export interface ChatState {
  conversations: ChatConversation[];
  activeId: string | null;
  pathway: ChatMessage[];
}

export const emptyChat = (): ChatState => ({ conversations: [], activeId: null, pathway: [] });

const MAX_CHAT_HISTORY = 100;

export const projectChatAtom = atom<ChatState>(emptyChat());

// With no project open the Chat panel keeps using the history every project used to share (localStorage
// `chat_history`); it is never shown inside a project. Its records carry no project, so they cannot be moved to one.
const _noProjectHistoryAtom = atomWithStorage<ChatConversation[]>("chat_history", []);
const _noProjectActiveIdAtom = atom<string | null>(null);

/** The chat the panels show: the open project's, or the shared one when no project is open. */
export const chatAtom = atom((get): ChatState =>
  get(activeProjectFileAtom) === null
    ? { conversations: get(_noProjectHistoryAtom), activeId: get(_noProjectActiveIdAtom), pathway: [] }
    : get(projectChatAtom),
);

const setChat = (get: Getter, set: Setter, next: ChatState) => {
  if (get(activeProjectFileAtom) === null) {
    set(_noProjectHistoryAtom, next.conversations);
    set(_noProjectActiveIdAtom, next.activeId);
  } else set(projectChatAtom, next);
};

/** A turn still streaming is saved as what has arrived, marked stopped, so it never reopens as still working. */
const settle = (messages: (ChatMessage & { pending?: boolean })[]): ChatMessage[] =>
  messages.map(({ id, role, text, isError, skills, proposals, stopped, pending }) => ({
    id, role, text, isError, skills, proposals, stopped: pending ? true : stopped,
  }));

/** Shows conversation `id` in the Chat panel; null starts a new one (saved once it has a message). */
export const openConversationAtom = atom(null, (get, set, id: string | null) => {
  setChat(get, set, { ...get(chatAtom), activeId: id ?? `c${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}` });
});

/**
 * Saves the messages of conversation `id`, created if new. `owner` is the project the chat was opened in: a late
 * write from a chat of a project closed since is dropped, never written into the next one.
 */
export const saveConversationAtom = atom(
  null,
  (get, set, { owner, id, messages }: { owner: string | null; id: string; messages: ChatMessage[] }) => {
    if (owner !== get(activeProjectFileAtom) || !messages.length) return;
    const chat = get(chatAtom);
    const saved = settle(messages);
    const conversations = chat.conversations.some((c) => c.id === id)
      ? chat.conversations.map((c) => (c.id === id ? { ...c, messages: saved } : c))
      : [
          ...chat.conversations.slice(chat.conversations.length >= MAX_CHAT_HISTORY ? 1 : 0),
          { id, title: "Conversation ", messages: saved, unixTimestampMs: Date.now() },
        ];
    setChat(get, set, { ...chat, conversations, activeId: chat.activeId ?? id });
  },
);

/** Saves the Pathway tab's chat of project `owner` (dropped if that project is no longer open). */
export const savePathwayChatAtom = atom(
  null,
  (get, set, { owner, messages }: { owner: string | null; messages: ChatMessage[] }) => {
    if (owner === null || owner !== get(activeProjectFileAtom)) return;
    set(projectChatAtom, { ...get(projectChatAtom), pathway: settle(messages) });
  },
);
