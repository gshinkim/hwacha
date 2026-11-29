import { useEffect, useState } from "react";
import { useAtom, useSetAtom, useAtomValue } from "jotai";

import {
  chatHistoryAtom,
  activeConversationAtom,
  upsertActiveConversationAtom,
  openAiApiKeyAtom,
  claudeApiKeyAtom,
} from "@/globals/chat";
import { editorContentAtom } from "@/globals/model";
import styles from "./ChatPanel.module.css";
import PanelTitle from "../components/PanelTitle";
import IconButton from "@/components/IconButton";
import { timeToAgoText } from "@/features/formatUtils";
import AiChat from "@/nitro/ai/AiChat";

import SettingsIcon from "@/assets/icons/SettingsIcon.svg?react";
import HistoryIcon from "@/assets/icons/HistoryIcon.svg?react";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import DockIcon from "@/assets/icons/DockIcon.svg?react";
import PlusIcon from "@/assets/icons/PlusIcon.svg?react";
import CheckIcon from "@/assets/icons/CheckIcon.svg?react";

import type { ChatConversation, ChatMessage } from "@/globals/chat";
import { hasActiveProjectAtom } from "@/globals/project";

export interface ChatPanelProps {
  visible: boolean;
  /** Where the panel is docked; shows a button to move it. */
  dock?: "bottom" | "side";
  onToggleDock?: () => void;
  onHide?: () => void;
}

const ConversationItem = ({
  conv,
  selected,
  onOpen,
}: {
  conv: ChatConversation;
  selected: boolean;
  onOpen: (conv: ChatConversation) => void;
}) => {
  const [timestampMs, setTimestampMs] = useState(() => Date.now());
  const time = timeToAgoText(timestampMs - conv.unixTimestampMs).toLowerCase();

  useEffect(() => {
    const id = setInterval(() => {
      setTimestampMs(Date.now());
    }, 60 * 1_000);

    return () => clearInterval(id);
  }, []);

  return (
    <button
      key={conv.id}
      className={styles.historyItem}
      onClick={() => onOpen(conv)}
    >
      <div className={styles.historyMain}>
        <span className={styles.historyTitle}>{conv.title}</span>
        <span className={styles.historySubtitle}>{time}</span>
      </div>

      <div className={styles.historyCheck}>
        {selected && <CheckIcon width="1em" height="1em" aria-hidden />}
      </div>
    </button>
  );
};

interface ApiKeyEntryFieldProps {
  label: string;
  apiKey: string | null;
  placeholder: string;
  disabled: boolean;
  onSave: (key: string) => Promise<void>;
  onClear: () => void;
  style?: React.CSSProperties;
}

const ApiKeyEntryField = ({
  label,
  apiKey,
  placeholder,
  disabled,
  onSave,
  onClear,
  style,
}: ApiKeyEntryFieldProps) => {
  const [input, setInput] = useState("");
  const [isVerifying, setIsVerifying] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSave = async () => {
    if (!input) return;
    setIsVerifying(true);
    setError(null);
    try {
      await onSave(input);
      setInput("");
    } catch (err: unknown) {
      setError(
        err instanceof Error ? err.message : `Failed to verify ${label}`,
      );
    } finally {
      setIsVerifying(false);
    }
  };

  return (
    <div style={style}>
      <div
        className={styles.settingsLabel}
        style={{ marginBottom: "var(--spacing-1)" }}
      >
        {label}
      </div>
      {apiKey ? (
        <div className={styles.keyStatus}>
          <div className={styles.keyActive}>
            <CheckIcon width="1em" height="1em" />
            <span>{label} is set</span>
          </div>
          <button
            className={styles.clearKeyButton}
            onClick={onClear}
            disabled={disabled}
          >
            Clear Key
          </button>
        </div>
      ) : (
        <>
          <div className={styles.apiKeyRow}>
            <input
              type="password"
              className={styles.apiKeyInput}
              placeholder={placeholder}
              value={input}
              onChange={(e) => setInput(e.target.value)}
              aria-label={label}
            />
            <button
              className={styles.apiKeyButton}
              onClick={handleSave}
              disabled={!input || isVerifying || disabled}
            >
              {isVerifying ? "Verifying..." : "Save"}
            </button>
          </div>
          {error && (
            <div className={styles.verificationError}>Error: {error}</div>
          )}
        </>
      )}
    </div>
  );
};

const ChatSettings = ({
  openAiApiKey,
  setOpenAiApiKey,
  claudeApiKey,
  setClaudeApiKey,
  onClose,
}: {
  openAiApiKey: string | null;
  setOpenAiApiKey: (key: string | null) => void;
  claudeApiKey: string | null;
  setClaudeApiKey: (key: string | null) => void;
  onClose: () => void;
}) => {
  const verifyAndSaveOpenAiKey = async (keyInput: string) => {
    if (!keyInput.startsWith("sk-")) {
      throw new Error("Invalid API Key format (must start with sk-)");
    }

    const resp = await fetch("https://api.openai.com/v1/models", {
      headers: { Authorization: `Bearer ${keyInput}` },
    });

    if (!resp.ok) {
      throw new Error(`Invalid API Key (Status ${resp.status})`);
    }

    setOpenAiApiKey(keyInput);
  };

  const verifyAndSaveClaudeKey = async (keyInput: string) => {
    if (!keyInput.startsWith("sk-")) {
      throw new Error("Invalid API Key format (must start with sk-)");
    }

    const resp = await fetch("https://api.anthropic.com/v1/models", {
      headers: {
        "x-api-key": keyInput,
        "anthropic-version": "2023-06-01",
        "anthropic-dangerous-direct-browser-access": "true",
      },
    });

    if (!resp.ok) {
      const text = await resp.text();
      throw new Error(
        `Invalid API Key (Status ${resp.status}): ${text.slice(0, 100)}`,
      );
    }

    setClaudeApiKey(keyInput);
  };

  return (
    <div className={styles.settingsPanel}>
      <div className={styles.settingsHeader}>
        <h3 className={styles.settingsTitle}>Settings</h3>
        <button className={styles.closeButton} onClick={onClose}>
          Close
        </button>
      </div>

      <div className={styles.settingsSection}>
        <ApiKeyEntryField
          label="OpenAI API Key"
          apiKey={openAiApiKey}
          placeholder="Enter OpenAI API key"
          disabled={false}
          onSave={verifyAndSaveOpenAiKey}
          onClear={() => setOpenAiApiKey(null)}
        />

        <ApiKeyEntryField
          label="Claude API Key"
          apiKey={claudeApiKey}
          placeholder="Enter Claude API key"
          disabled={false}
          onSave={verifyAndSaveClaudeKey}
          onClear={() => setClaudeApiKey(null)}
          style={{ marginTop: "0.25rem" }}
        />

        <div className={styles.settingsNote}>
          Keys are kept in this browser&apos;s local storage and sent only to the local Nitro engine, which
          passes them to the provider in memory. Claude Code and Codex use their own sign-in and need no key.
        </div>
      </div>
    </div>
  );
};

const ChatPanel = ({ visible, dock, onToggleDock, onHide }: ChatPanelProps) => {
  const [openAiApiKey, setOpenAiApiKey] = useAtom(openAiApiKeyAtom);
  const [claudeApiKey, setClaudeApiKey] = useAtom(claudeApiKeyAtom);
  const editorContent = useAtomValue(editorContentAtom);
  const hasActiveProject = useAtomValue(hasActiveProjectAtom);

  const [showHistory, setShowHistory] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [chatHistory] = useAtom(chatHistoryAtom);
  const [activeConversation, setActiveConversation] = useAtom(activeConversationAtom);
  const upsertActiveConversation = useSetAtom(upsertActiveConversationAtom);
  // Remounts AiChat on New Chat / open from history; saving into history must not remount it.
  const [chatKey, setChatKey] = useState(0);
  const [initial, setInitial] = useState<ChatMessage[] | undefined>(undefined);

  const toggleHistory = () => {
    setShowHistory((show) => !show);
    setShowSettings(false);
  };

  const toggleSettings = () => {
    setShowSettings((show) => !show);
    setShowHistory(false);
  };

  const openChat = (conv: ChatConversation | null) => {
    setActiveConversation(conv);
    setInitial(conv?.messages);
    setChatKey((k) => k + 1);
    setShowHistory(false);
  };

  if (!visible) return null;

  return (
    <div className={styles.panel}>
      <div className={styles.titleRow}>
        <PanelTitle title="Chat" />
        <div className={styles.titleButtons}>
          <IconButton label="Chat History" aria-expanded={showHistory} onClick={toggleHistory}>
            <HistoryIcon height="1em" width="1em" />
          </IconButton>
          <IconButton label="Chat Settings" aria-expanded={showSettings} onClick={toggleSettings}>
            <SettingsIcon height="1em" width="1em" />
          </IconButton>
          <IconButton label="New Chat" onClick={() => openChat(null)}>
            <PlusIcon height="1em" width="1em" />
          </IconButton>
          {onToggleDock && (
            <IconButton
              label={dock === "side" ? "Move chat under the editor" : "Move chat beside the results"}
              onClick={onToggleDock}
            >
              <DockIcon height="1em" width="1em" />
            </IconButton>
          )}
          {onHide && (
            <IconButton label="Hide chat" onClick={onHide}>
              <CrossIcon height="1em" width="1em" />
            </IconButton>
          )}
        </div>
      </div>

      <div className={styles.chatBox} role="region" aria-label="Chat panel">
        {showSettings ? (
          <ChatSettings
            openAiApiKey={openAiApiKey}
            setOpenAiApiKey={setOpenAiApiKey}
            claudeApiKey={claudeApiKey}
            setClaudeApiKey={setClaudeApiKey}
            onClose={() => setShowSettings(false)}
          />
        ) : null}

        {showHistory ? (
          <div className={styles.settingsPanel}>
            <div className={styles.historyList}>
              {chatHistory.length === 0 ? (
                <div className={styles.settingsNote}>No saved conversations</div>
              ) : (
                chatHistory
                  .slice()
                  .reverse()
                  .map((conv) => (
                    <ConversationItem
                      key={conv.id}
                      selected={conv.id === activeConversation?.id}
                      conv={conv}
                      onOpen={openChat}
                    />
                  ))
              )}
            </div>
          </div>
        ) : null}

        <div className={styles.chatContent}>
          <AiChat
            key={chatKey}
            context={{ antimony: hasActiveProject ? editorContent : undefined }}
            initialMessages={initial}
            onMessagesChange={(messages) => void upsertActiveConversation({ messages })}
          />
        </div>
      </div>
    </div>
  );
};

export default ChatPanel;
