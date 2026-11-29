/**
 * AI chat over the engine's ai.* handlers (server/features/ai.py): Claude Code / Codex CLIs, API keys, local servers.
 * Replies stream as ai.chat progress deltas. Proposed models are cards with a diff; nothing applies itself.
 * Used by the Chat panel and embedded (compact) by other workspaces.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { atom, useAtom, useSetAtom } from "jotai";
import clsx from "clsx";
import ReactMarkdown from "react-markdown";
import rehypeSanitize, { defaultSchema } from "rehype-sanitize";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";

import { nitroCall } from "@/nitro/engine";
import { updateEditorContentAtom } from "@/globals/model";
import { AVAILABLE_MODELS, claudeApiKeyAtom, openAiApiKeyAtom, type ChatMessage } from "@/globals/chat";
import { getVerboseError } from "@/features/chat/errorUtils";
import Select from "@/components/input/Select";
import IconButton from "@/components/IconButton";
import PulseLoader from "@/components/PulseLoader";
import buttonStyles from "@/components/Button.module.css";
import SendIcon from "@/assets/icons/SendIcon.svg?react";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import ResetIcon from "@/assets/icons/ResetIcon.svg?react";

import {
  diffStats,
  lineDiff,
  pickDefault,
  resolveProviders,
  type ChatResult,
  type Proposal,
  type Provider,
  type ProviderId,
  type ProvidersResult,
} from "./logic";
import styles from "./AiChat.module.css";

export interface AiChatContext {
  antimony?: string;
  selection?: unknown;
  calibration?: unknown;
  validation?: unknown;
  pathway?: unknown;
}

export interface AiChatProps {
  context: AiChatContext;
  /** Called by "Apply to model" instead of replacing the editor text. */
  onProposal?: (antimony: string) => void;
  compact?: boolean;
  /** Restore a saved conversation (remount with a new key to switch). */
  initialMessages?: ChatMessage[];
  onMessagesChange?: (messages: ChatMessage[]) => void;
}

type Message = ChatMessage & { thinking?: boolean; proposals?: Proposal[]; stopped?: boolean };

/** Providers the user allowed to receive model text this session (in memory only, shared by every AiChat). */
const consentedAtom = atom<ProviderId[]>([]);

const markdownSchema = {
  ...defaultSchema,
  attributes: {
    ...defaultSchema.attributes,
    div: [...(defaultSchema.attributes?.div || []), ["className", "math", "math-display"]],
    span: [...(defaultSchema.attributes?.span || []), ["className", "math", "math-inline"]],
    code: [...(defaultSchema.attributes?.code || []), "className"],
  },
};

/* eslint-disable @typescript-eslint/no-unsafe-assignment */
const markdownComponents = {
  code({ node: _node, inline, className, children, ...props }: any) {
    const codeText = String(children).replace(/\n$/, "");
    const language = /language-(\w+)/.exec((className as string) || "")?.[1] ?? "";
    if (inline || !(language || codeText.includes("\n")))
      return (
        <code {...props} className={className}>
          {children}
        </code>
      );
    return (
      <div className={styles.codeBlock}>
        <div className={styles.codeBlockHeader}>
          <span>{language || "code"}</span>
          <button className={styles.linkButton} onClick={() => void navigator.clipboard?.writeText(codeText)} aria-label="Copy code">
            Copy
          </button>
        </div>
        <code {...props}>{children}</code>
      </div>
    );
  },
  math({ node: _node, className, children, ...props }: any) {
    return (
      // @ts-expect-error: math is not in JSX types
      <math {...props} className={clsx(className as string, styles.math)} data-testid="latex-math">
        {children}
        {/* @ts-expect-error: math is not in JSX types */}
      </math>
    );
  },
} as any;
/* eslint-enable @typescript-eslint/no-unsafe-assignment */

const Markdown = ({ text }: { text: string }) => (
  <ReactMarkdown
    remarkPlugins={[remarkGfm, remarkMath]}
    rehypePlugins={[[rehypeSanitize, markdownSchema], [rehypeKatex, { output: "mathml" }]]}
    // eslint-disable-next-line @typescript-eslint/no-unsafe-assignment
    components={markdownComponents}
  >
    {text}
  </ReactMarkdown>
);

const ProposalCard = ({
  proposal,
  current,
  onApply,
}: {
  proposal: Proposal;
  current: string;
  onApply: (content: string) => void;
}) => {
  const [showDiff, setShowDiff] = useState(false);
  const [applied, setApplied] = useState(false);
  const diff = useMemo(() => lineDiff(current, proposal.content), [current, proposal.content]);
  const { added, removed } = diffStats(diff);
  const same = added === 0 && removed === 0;
  return (
    <div className={styles.proposal} data-testid="ai-proposal">
      <div className={styles.proposalHeader}>
        <span className={styles.proposalTitle}>
          Proposed model{proposal.source ? ` (${proposal.source})` : ""}
        </span>
        <span className={styles.dim}>{same ? "same as current model" : `+${added} −${removed} lines`}</span>
        <span className={styles.spacer} />
        <button className={buttonStyles.default} onClick={() => setShowDiff((s) => !s)} aria-pressed={showDiff}>
          {showDiff ? "Hide diff" : "Show diff"}
        </button>
        <button
          className={buttonStyles.default}
          disabled={same}
          title={same ? "Identical to the current model" : "Replace the editor model with this proposal"}
          onClick={() => {
            onApply(proposal.content);
            setApplied(true);
          }}
        >
          {applied ? "Applied" : "Apply to model"}
        </button>
      </div>
      {showDiff && (
        <pre className={styles.diff} aria-label="Diff against current model">
          {diff.map((l, i) => (
            <div key={i} className={l.op === "+" ? styles.add : l.op === "-" ? styles.del : undefined}>
              {l.op} {l.text}
            </div>
          ))}
        </pre>
      )}
    </div>
  );
};

const KeyEntry = ({ label, onSave }: { label: string; onSave: (key: string) => void }) => {
  const [value, setValue] = useState("");
  return (
    <form
      className={styles.row}
      onSubmit={(e) => {
        e.preventDefault();
        if (value.trim()) onSave(value.trim());
      }}
    >
      <input
        type="password"
        className={styles.textInput}
        placeholder={label}
        aria-label={label}
        value={value}
        onChange={(e) => setValue(e.target.value)}
      />
      <button type="submit" className={buttonStyles.default} disabled={!value.trim()} title={`Save ${label}`}>
        Save key
      </button>
    </form>
  );
};

const modelChoices = (p: Provider | undefined): string[] => {
  if (!p) return [];
  if (p.id === "anthropic-key") return AVAILABLE_MODELS.filter((m) => m.provider === "anthropic").map((m) => m.id);
  if (p.id === "openai-key") return AVAILABLE_MODELS.filter((m) => m.provider === "openai").map((m) => m.id);
  if (p.id === "local") return p.servers?.[0]?.models ?? [];
  return []; // CLIs use their own configured model
};

const AiChat = ({ context, onProposal, compact = false, initialMessages, onMessagesChange }: AiChatProps) => {
  const [messages, setMessagesState] = useState<Message[]>(initialMessages ?? []);
  const [input, setInput] = useState("");
  const [includeModel, setIncludeModel] = useState(true);
  const [busy, setBusy] = useState(false);
  const [askConsent, setAskConsent] = useState(false);
  const [consented, setConsented] = useAtom(consentedAtom);

  const [raw, setRaw] = useState<ProvidersResult | null>(null);
  const [providersError, setProvidersError] = useState<string | null>(null);
  const [providerId, setProviderId] = useState<ProviderId | null>(null);
  const [model, setModel] = useState<string>("");

  const [anthropicKey, setAnthropicKey] = useAtom(claudeApiKeyAtom);
  const [openAiKey, setOpenAiKey] = useAtom(openAiApiKeyAtom);
  const updateEditorContent = useSetAtom(updateEditorContentAtom);

  const abortRef = useRef<AbortController | null>(null);
  const sessionRef = useRef<{ provider: ProviderId; session: string } | null>(null);
  const conversationId = useRef(`chat${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`);
  const messagesRef = useRef<HTMLDivElement | null>(null);

  const setMessages = useCallback(
    (next: Message[]) => {
      setMessagesState(next);
      const done = next.filter((m) => !m.thinking && m.text);
      if (done.length) onMessagesChange?.(done.map(({ id, role, text, isError }) => ({ id, role, text, isError })));
    },
    [onMessagesChange],
  );

  const loadProviders = useCallback(() => {
    setProvidersError(null);
    // Server only checks whether a key exists; never send the key itself here.
    nitroCall<ProvidersResult>("ai.providers", { apiKey: anthropicKey || openAiKey ? true : undefined })
      .then(setRaw)
      .catch((e: unknown) => setProvidersError(e instanceof Error ? e.message : String(e)));
  }, [anthropicKey, openAiKey]);
  useEffect(loadProviders, [loadProviders]);

  const providers = useMemo(
    () => (raw ? resolveProviders(raw.providers, { anthropic: anthropicKey, openai: openAiKey }) : []),
    [raw, anthropicKey, openAiKey],
  );
  useEffect(() => {
    if (raw && (!providerId || !providers.some((p) => p.id === providerId)))
      setProviderId(pickDefault(providers, raw.default));
  }, [raw, providers, providerId]);

  const provider = providers.find((p) => p.id === providerId);
  const models = modelChoices(provider);
  useEffect(() => {
    if (!models.includes(model)) setModel(models[0] ?? "");
  }, [models, model]);

  useEffect(() => {
    const el = messagesRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages]);

  const needsKey =
    (providerId === "anthropic-key" && !anthropicKey) || (providerId === "openai-key" && !openAiKey);
  const blocked = !provider
    ? providersError
      ? "The AI providers could not be listed: the Nitro engine is not reachable."
      : "Detecting AI providers…"
    : needsKey
      ? "Enter an API key above."
      : !provider.available
        ? provider.detail
        : null;

  const send = async (allowed = consented.includes(provider?.id as ProviderId)) => {
    const text = input.trim();
    if (!text || busy || blocked || !provider) return;
    if (!allowed) return setAskConsent(true);
    setAskConsent(false);

    const user: Message = { id: `u${Date.now()}`, role: "user", text };
    const pendingId = `a${Date.now()}`;
    const history = [...messages.filter((m) => !m.isError && m.text), user];
    const base = [...messages, user];
    let acc = "";
    setMessages([...base, { id: pendingId, role: "llm", text: "", thinking: true }]);
    setInput("");
    setBusy(true);

    const ctrl = new AbortController();
    abortRef.current = ctrl;
    const patch = (fields: Partial<Message>) =>
      setMessagesState((ms) => ms.map((m) => (m.id === pendingId ? { ...m, ...fields } : m)));

    const antimony = includeModel ? (context.antimony ?? "") : "";
    const resume = sessionRef.current?.provider === provider.id ? sessionRef.current.session : undefined;
    const local = provider.id === "local" ? provider.servers?.[0] : undefined;
    let final: Partial<Message>;
    try {
      const res = await nitroCall<ChatResult>(
        "ai.chat",
        {
          provider: provider.id,
          messages: history.map((m) => ({ role: m.role === "user" ? "user" : "assistant", content: m.text })),
          // An empty antimony keeps the server from falling back to the last loaded model.
          context: { ...context, antimony },
          apiKey:
            provider.id === "anthropic-key" ? anthropicKey : provider.id === "openai-key" ? openAiKey : undefined,
          model: model || undefined,
          baseUrl: local?.endpoint,
          conversationId: conversationId.current,
          session: resume,
        },
        {
          signal: ctrl.signal,
          onProgress: (p) => {
            const d = (p as { delta?: string }).delta;
            if (d) patch({ text: (acc += d), thinking: false });
          },
        },
      );
      if (res.session) sessionRef.current = { provider: provider.id, session: res.session };
      final = {
        text: res.text || (res.cancelled ? "" : "(no response)"),
        proposals: res.proposals,
        stopped: res.cancelled,
        thinking: false,
      };
    } catch (e) {
      final = { text: getVerboseError(e), isError: true, thinking: false, proposals: undefined };
    } finally {
      abortRef.current = null;
      setBusy(false);
    }
    setMessages([...base, { id: pendingId, role: "llm", text: "", ...final }]);
  };

  const apply = (content: string) =>
    onProposal ? onProposal(content) : void updateEditorContent({ content, skipDebounce: true });

  return (
    <div className={clsx(styles.chat, compact && styles.compact)}>
      <div className={styles.row}>
        <Select
          name="Provider"
          aria-label="AI provider"
          value={providerId ?? ""}
          onChange={(v) => setProviderId(v as ProviderId)}
          disabled={busy || !providers.length}
          options={Object.fromEntries(
            providers.map((p) => [`${p.name}${p.available ? "" : " (not available)"}`, p.id]),
          )}
          className={styles.select}
        />
        {models.length > 0 && (
          <Select
            name="Model"
            aria-label="Model"
            value={model}
            onChange={setModel}
            disabled={busy}
            options={Object.fromEntries(models.map((m) => [m, m]))}
            className={styles.select}
          />
        )}
        <IconButton label="Rescan AI providers" size="small" onClick={loadProviders} disabled={busy}>
          <ResetIcon width="1em" height="1em" />
        </IconButton>
      </div>
      {provider && (
        <div className={styles.dim} title={provider.detail}>
          {provider.path ? provider.path : provider.detail}
        </div>
      )}
      {providersError && <div className={styles.error}>{providersError}</div>}
      {providerId === "anthropic-key" && !anthropicKey && (
        <KeyEntry label="Anthropic API key" onSave={setAnthropicKey} />
      )}
      {providerId === "openai-key" && !openAiKey && <KeyEntry label="OpenAI API key" onSave={setOpenAiKey} />}

      <div className={styles.messages} ref={messagesRef}>
        {messages.map((m) => (
          <div key={m.id} className={clsx(styles.message, m.role === "user" ? styles.user : styles.llm)}>
            <div data-testid="chat-message" className={clsx(styles.bubble, m.isError && styles.errorBubble)}>
              {m.thinking ? (
                <PulseLoader size="6px" spacing="4px" />
              ) : m.role === "llm" && !m.isError ? (
                <Markdown text={m.text} />
              ) : (
                <div className={styles.plain}>{m.text}</div>
              )}
              {m.stopped && <div className={styles.dim}>Stopped.</div>}
            </div>
            {m.proposals?.map((p, i) => (
              <ProposalCard key={i} proposal={p} current={context.antimony ?? ""} onApply={apply} />
            ))}
          </div>
        ))}
      </div>

      {askConsent && provider && (
        <div className={styles.consent} role="alert">
          <span>
            Sends your {includeModel ? "model text" : "message"} to {provider.name}
            {provider.path ? ` (${provider.path})` : ""}.
          </span>
          <span className={styles.spacer} />
          <button
            className={buttonStyles.default}
            title={`Allow sending to ${provider.name} for this session`}
            onClick={() => {
              setConsented((c) => [...c, provider.id]);
              void send(true);
            }}
          >
            Allow and send
          </button>
          <button className={buttonStyles.default} onClick={() => setAskConsent(false)}>
            Cancel
          </button>
        </div>
      )}

      <label className={styles.contextToggle}>
        <input type="checkbox" checked={includeModel} onChange={(e) => setIncludeModel(e.target.checked)} />
        Include current model as context
      </label>
      <div className={styles.inputRow}>
        <textarea
          className={styles.input}
          placeholder={blocked ?? "Ask about the model (⌘↵ to send)"}
          aria-label="Message input"
          value={input}
          rows={compact ? 2 : 3}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void send();
          }}
          disabled={busy}
        />
        {busy ? (
          <IconButton label="Stop" onClick={() => abortRef.current?.abort()}>
            <CrossIcon width="1em" height="1em" />
          </IconButton>
        ) : (
          <IconButton label="Send message" onClick={() => void send()} disabled={!!blocked || !input.trim()}>
            <SendIcon width="1em" height="1em" />
          </IconButton>
        )}
      </div>
    </div>
  );
};

export default AiChat;
