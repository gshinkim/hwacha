/**
 * AI chat over the engine's ai.* handlers (server/features/ai.py): Claude Code / Codex CLIs, API keys, local servers.
 * Replies stream as ai.chat progress deltas. Proposed models are cards with a diff; nothing applies itself.
 * Used by the Chat panel and embedded (compact) by other workspaces.
 */
import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { atom, useAtom, useSetAtom } from "jotai";
import clsx from "clsx";
import ReactMarkdown from "react-markdown";
import rehypeSanitize, { defaultSchema } from "rehype-sanitize";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";

import { nitroCall } from "@/nitro/engine";
import { setModelTextAtom } from "@/nitro/workspaces/modelText";
import {
  AVAILABLE_MODELS, assistantSettingsAtom, claudeApiKeyAtom, jevApiKeyAtom, openAiApiKeyAtom,
  type AssistantSettings, type ChatMessage,
} from "@/globals/chat";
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
  type AssistantRuntime,
  type ChatResult,
  type Proposal,
  type Provider,
  type ProviderId,
  type ProvidersResult,
  type RouterResult,
  type RouterTestResult,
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

/** `pending`: the reply still streaming; it is saved as stopped (globals/chat.ts) if the chat goes away first. */
type Message = ChatMessage & { thinking?: boolean; phase?: string; pending?: boolean };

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
        autoComplete="off"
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

const routerConfig = (settings: AssistantSettings, key: string | null) => ({
  enabled: settings.enabled && (settings.provider === "layla" || !!key),
  provider: settings.provider,
  auto: settings.auto,
  key: settings.provider === "jev" && settings.enabled ? key ?? undefined : undefined,
});

const turnSkills = (router: RouterResult): ChatMessage["skills"] => ({
  loaded: router.auto.map(([name]) => name),
  hinted: router.hint.map(([name]) => name),
});

const AssistantControls = () => {
  const [settings, setSettings] = useAtom(assistantSettingsAtom);
  const [key, setKey] = useAtom(jevApiKeyAtom);
  const [runtime, setRuntime] = useState<AssistantRuntime>();
  const [runtimeError, setRuntimeError] = useState<string>();
  const [testResult, setTestResult] = useState<RouterTestResult>();
  const [testing, setTesting] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const bodyId = useId();
  const router = routerConfig(settings, key);
  const jev = settings.provider === "jev";

  const loadRuntime = () => {
    setRuntimeError(undefined);
    void nitroCall<AssistantRuntime>("ai.skills", {}).then(setRuntime).catch((error: unknown) => {
      setRuntimeError(getVerboseError(error));
    });
  };

  const testRouter = async () => {
    setTesting(true);
    setTestResult(undefined);
    try {
      setTestResult(await nitroCall<RouterTestResult>("ai.router_test", { router }));
    } catch {
      setTestResult({ ok: false, error: "The engine did not complete the router test." });
    } finally {
      setTesting(false);
    }
  };

  return (
    <div className={styles.settings}>
      <button className={buttonStyles.default} aria-expanded={expanded} aria-controls={bodyId} onClick={() => {
        setExpanded(!expanded);
        if (!expanded) loadRuntime();
      }}>Assistant settings</button>
      <div className={styles.settingsBody} id={bodyId} hidden={!expanded}>
        <label className={styles.contextToggle}>
          <input type="checkbox" checked={router.enabled} disabled={testing || (jev && !key)}
            onChange={(event) => setSettings({ ...settings, enabled: event.target.checked })} />
          Recommend Skills
        </label>
        <div className={styles.row}>
          <Select name="Skill router" aria-label="Skill router" value={settings.provider} disabled={testing}
            options={{ Layla: "layla", Jev: "jev" }} className={styles.select}
            onChange={(provider) => {
              setTestResult(undefined);
              setSettings({ ...settings, provider: provider as AssistantSettings["provider"], enabled: false });
            }} />
          <button className={buttonStyles.default} disabled={testing || (jev && !router.enabled)}
            onClick={() => void testRouter()}>
            {testing ? "Testing…" : "Test"}
          </button>
        </div>
        {jev && (
          <>
            <div>
              Jev at api.typesafe.ai receives up to 2,000 characters of your latest message, loaded Skill names,
              recent step roles, whether a model is present, the step number, and Skill descriptions as questions.
            </div>
            {key ? (
              <button className={buttonStyles.default} disabled={testing} onClick={() => {
                setKey(null);
                setTestResult(undefined);
                setSettings({ ...settings, enabled: false });
              }}>Remove Jev key</button>
            ) : <KeyEntry label="Jev API key" onSave={(value) => {
              setSettings({ ...settings, enabled: false });
              setKey(value);
            }} />}
          </>
        )}
        {testResult && (
          <div role="status" className={testResult.ok ? undefined : styles.error}>
            {testResult.ok ? (
              <>Router responded in {testResult.ms} ms. {Object.entries(testResult.p)
                .sort(([, a], [, b]) => b - a)
                .map(([name, p]) => `${name} ${p.toFixed(2)}`).join(", ")}</>
            ) : testResult.error}
          </div>
        )}
        <label className={styles.contextToggle}>
          <input type="checkbox" checked={settings.auto}
            onChange={(event) => setSettings({ ...settings, auto: event.target.checked })} />
          Auto-load confident Skills
        </label>
        <label className={styles.contextToggle}>
          <input type="checkbox" checked={settings.maxEffort}
            onChange={(event) => setSettings({ ...settings, maxEffort: event.target.checked })} />
          Max Effort
        </label>
        <div>Max Effort uses several provider calls and can take longer.</div>
        {runtimeError && <div className={styles.error} role="status">{runtimeError}</div>}
        {!runtime && !runtimeError && <div role="status">Checking the assistant runtime…</div>}
        {runtime && (
          <>
            <div>Layla {runtime.layla.ready ? "is ready." : "needs setup."}</div>
            {!runtime.layla.ready && (
              <div>
                Run <code>{runtime.layla.script}</code> to install the missing files.
                <ul>{runtime.layla.missing.map((path) => <li key={path}><code>{path}</code></li>)}</ul>
              </div>
            )}
            <details>
              <summary>Installed Skills ({runtime.skills.length})</summary>
              <ul>{runtime.skills.map(({ name, description }) => (
                <li key={name}><strong>{name}</strong>{description && <div>{description}</div>}</li>
              ))}</ul>
            </details>
            <details>
              <summary>Agent definition</summary>
              <div className={styles.agentDefinition}>{runtime.agent}</div>
            </details>
          </>
        )}
      </div>
    </div>
  );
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
  const [assistantSettings] = useAtom(assistantSettingsAtom);
  const [jevKey] = useAtom(jevApiKeyAtom);
  const setModelText = useSetAtom(setModelTextAtom);

  const abortRef = useRef<AbortController | null>(null);
  const sessionRef = useRef<{ provider: ProviderId; session: string; loadedSkills: string[] } | null>(null);
  const conversationId = useRef(`chat${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`);
  const messagesRef = useRef<HTMLDivElement | null>(null);

  const setMessages = setMessagesState;
  // Every change is saved as it happens, streamed text included, so closing the chat or the project mid-reply
  // keeps what has arrived. The restored messages themselves are not written back.
  const restored = useRef(messages);
  useEffect(() => {
    if (messages !== restored.current) onMessagesChange?.(messages);
  }, [messages, onMessagesChange]);
  // Closing the chat (panel hidden, New Chat, another project) stops its reply; the part that arrived is saved.
  useEffect(() => () => abortRef.current?.abort(), []);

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
    setMessages([...base, { id: pendingId, role: "llm", text: "", thinking: true, pending: true }]);
    setInput("");
    setBusy(true);

    const ctrl = new AbortController();
    abortRef.current = ctrl;
    const patch = (fields: Partial<Message>) =>
      setMessagesState((ms) => ms.map((m) => (m.id === pendingId ? { ...m, ...fields } : m)));

    const antimony = includeModel ? (context.antimony ?? "") : "";
    const resume = !assistantSettings.maxEffort && sessionRef.current?.provider === provider.id
      ? sessionRef.current : null;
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
          session: resume?.session,
          loadedSkills: resume?.loadedSkills ?? [],
          router: routerConfig(assistantSettings, jevKey),
          maxEffort: assistantSettings.maxEffort,
        },
        {
          signal: ctrl.signal,
          timeoutMs: assistantSettings.maxEffort ? 195_000 : undefined,
          onProgress: (p) => {
            const { delta, phase, router } = p as { delta?: string; phase?: string; router?: RouterResult };
            if (router) patch({ skills: turnSkills(router) });
            if (phase) patch({ phase });
            if (delta) patch({ text: (acc += delta), thinking: false });
          },
        },
      );
      const skills = res.skills && turnSkills(res.skills);
      if (res.session && !res.cancelled) {
        const alreadyLoaded = resume?.session === res.session ? resume.loadedSkills : [];
        sessionRef.current = {
          provider: provider.id,
          session: res.session,
          loadedSkills: [...new Set([...alreadyLoaded, ...(skills?.loaded ?? [])])],
        };
      }
      final = {
        text: res.text || (res.cancelled ? "" : "(no response)"),
        proposals: res.proposals,
        stopped: res.cancelled,
        thinking: false,
        skills,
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
    onProposal ? onProposal(content) : void setModelText(content);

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
      <AssistantControls />

      <div className={styles.messages} ref={messagesRef} role="log" aria-label="Chat messages">
        {messages.length === 0 && (
          <p className={styles.hint}>
            Ask about the model, a result, or for a change (e.g. “add degradation of B”). Model changes come back as a
            proposal with a diff; nothing changes until you press Apply to model.
          </p>
        )}
        {messages.map((m) => (
          <div key={m.id} className={clsx(styles.message, m.role === "user" ? styles.user : styles.llm)}>
            <div data-testid="chat-message" className={clsx(styles.bubble, m.isError && styles.errorBubble)}>
              {m.thinking ? (
                <div role="status" aria-label="Assistant is working">
                  <PulseLoader size="6px" spacing="4px" />
                </div>
              ) : m.role === "llm" && !m.isError ? (
                <Markdown text={m.text} />
              ) : (
                <div className={styles.plain}>{m.text}</div>
              )}
              {m.stopped && <div className={styles.dim}>Stopped.</div>}
              {m.phase && <div role="status">Max Effort · {m.phase}</div>}
              {!!m.skills?.loaded.length && <div>Skills loaded · {m.skills.loaded.join(", ")}</div>}
              {!!m.skills?.hinted.length && <div>Skills hinted · {m.skills.hinted.join(", ")}</div>}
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
            if (e.key !== "Enter" || !(e.metaKey || e.ctrlKey)) return;
            e.preventDefault(); // ⌘↵ here sends; it must not also fire the window-wide Run shortcut
            void send();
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
