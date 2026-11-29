/** Pure helpers for the AI chat (ai.* in server/features/ai.py). */

export type ProviderId = "claude-code" | "codex" | "anthropic-key" | "openai-key" | "local";

export interface LocalServer {
  label: string;
  endpoint: string;
  models: string[];
}

export interface Provider {
  id: ProviderId;
  name: string;
  available: boolean;
  path?: string | null;
  detail: string;
  servers?: LocalServer[];
}

export interface ProvidersResult {
  providers: Provider[];
  default: ProviderId | null;
}

export interface Proposal {
  kind: "antimony";
  content: string;
  source?: string;
}

export interface ChatResult {
  text: string;
  proposals: Proposal[];
  provider: ProviderId;
  session?: string;
  cancelled?: boolean;
  skills: RouterResult;
}

export interface RouterResult {
  auto: [string, number][];
  hint: [string, number][];
  ms: number;
  error?: string;
}

export interface AssistantRuntime {
  skills: { name: string; description: string }[];
  agent: string;
  layla: { ready: boolean; home: string; missing: string[]; script: string };
}

export type RouterTestResult =
  | { ok: true; ms: number; p: Record<string, number> }
  | { ok: false; error: string };

export interface ApiKeys {
  anthropic?: string | null;
  openai?: string | null;
}

const ORDER: ProviderId[] = ["claude-code", "codex", "anthropic-key", "openai-key", "local"];

/** The server sees one apiKey; each key provider is only usable with its own key. */
export const resolveProviders = (list: Provider[], keys: ApiKeys): Provider[] =>
  list.map((p) =>
    p.id === "anthropic-key"
      ? { ...p, available: p.available && !!keys.anthropic }
      : p.id === "openai-key"
        ? { ...p, available: p.available && !!keys.openai }
        : p,
  );

/** Server default if still usable, else the first usable in contract order, else the first listed. */
export const pickDefault = (list: Provider[], serverDefault: ProviderId | null): ProviderId | null => {
  const ok = (id: ProviderId | null) => !!id && list.some((p) => p.id === id && p.available);
  if (ok(serverDefault)) return serverDefault;
  return ORDER.find((id) => ok(id)) ?? list[0]?.id ?? null;
};

export type DiffLine = { op: " " | "+" | "-"; text: string };

/** Line diff via LCS. ponytail: O(n*m) memory, fine for models up to a few thousand lines. */
export const lineDiff = (before: string, after: string): DiffLine[] => {
  const a = before.replace(/\n$/, "").split("\n");
  const b = after.replace(/\n$/, "").split("\n");
  const n = a.length, m = b.length;
  const L = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--)
      L[i][j] = a[i] === b[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
  const out: DiffLine[] = [];
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      out.push({ op: " ", text: a[i++] });
      j++;
    }
    else if (L[i + 1][j] >= L[i][j + 1]) out.push({ op: "-", text: a[i++] });
    else out.push({ op: "+", text: b[j++] });
  }
  while (i < n) out.push({ op: "-", text: a[i++] });
  while (j < m) out.push({ op: "+", text: b[j++] });
  return out;
};

export const diffStats = (d: DiffLine[]) => ({
  added: d.filter((l) => l.op === "+").length,
  removed: d.filter((l) => l.op === "-").length,
});
