/**
 * Client for the Hwacha engine server (server/nitro_server.py, ws://127.0.0.1:47137).
 * Feature panels call `nitroCall("area.verb", payload, { onProgress, signal })`.
 * Each call sends the current Antimony text as internalState, so the server always works on what the editor shows.
 * Simulation plots still go through RoadrunnerServerSimulator; this is for everything else.
 */
export const NITRO_URL = "ws://127.0.0.1:47137";

type Pending = {
  resolve: (data: unknown) => void;
  reject: (err: Error) => void;
  onProgress?: (p: unknown) => void;
};

let socket: WebSocket | null = null;
let opening: Promise<WebSocket> | null = null;
let nextId = 1_000_000; // keep clear of WebIridium's pool ids on its own socket
const pending = new Map<number, Pending>();

/** A server push asking the app to do something (docs/CONTRACTS.md, App bridge step 3). */
export type BridgePush = { bridge: number; action: string; args?: Record<string, unknown> } | { bridge: number; cancel: true };
let bridgeHandler: ((push: BridgePush) => void) | null = null;
let retryMs = 1000;
let retryTimer: ReturnType<typeof setTimeout> | undefined;

/** Fire-and-forget frame (bridge.hello/reply/progress); the server's `{ok:true}` answer has no pending entry and is dropped. */
const sendRaw = (type: string, payload: unknown) => {
  try { socket?.send(JSON.stringify({ type, id: nextId++, payload })); } catch { /* socket gone; reconnect re-registers */ }
};

/** Bridge reply or progress for one pushed call. */
export const bridgeSend = (type: "bridge.reply" | "bridge.progress", payload: Record<string, unknown>) => sendRaw(type, payload);

/**
 * Keep one engine socket open from now on (reconnect with 1 s..30 s backoff) and route bridge pushes to `handler`.
 * Every (re)connect sends bridge.hello so the server knows this window is the app. Returns a stop function.
 */
export const startBridge = (handler: (push: BridgePush) => void) => {
  bridgeHandler = handler;
  const hello = () => {
    if (socket?.readyState === WebSocket.OPEN) sendRaw("bridge.hello", { client: "hwacha-app", version: 1 });
    else void open().catch(() => { /* onclose schedules the retry */ });
  };
  hello();
  // Latest hello wins on the server: with the app and a dev tab both open, the window the user last focused gets the AI.
  window.addEventListener("focus", hello);
  return () => {
    bridgeHandler = null;
    clearTimeout(retryTimer);
    window.removeEventListener("focus", hello);
  };
};

const scheduleReconnect = () => {
  if (!bridgeHandler) return;
  clearTimeout(retryTimer);
  retryTimer = setTimeout(() => void open().catch(() => { /* retried from onclose */ }), retryMs);
  retryMs = Math.min(30_000, retryMs * 2);
};

const open = (): Promise<WebSocket> => {
  if (socket?.readyState === WebSocket.OPEN) return Promise.resolve(socket);
  if (opening) return opening;
  opening = new Promise((resolve, reject) => {
    const ws = new WebSocket(NITRO_URL);
    ws.onopen = () => {
      socket = ws;
      opening = null;
      retryMs = 1000;
      if (bridgeHandler) sendRaw("bridge.hello", { client: "hwacha-app", version: 1 });
      resolve(ws);
    };
    ws.onerror = () => {
      opening = null;
      reject(new Error("Nitro engine is not running (ws://127.0.0.1:47137)."));
    };
    ws.onclose = () => {
      if (socket === ws) socket = null;
      for (const p of pending.values()) p.reject(new Error("Nitro engine connection closed."));
      pending.clear();
      scheduleReconnect();
    };
    ws.onmessage = (ev) => {
      const raw = String(ev.data);
      let msg: { id: number; data?: unknown; progress?: unknown; errorMessage?: string; bridge?: number };
      try {
        msg = JSON.parse(raw) as typeof msg;
      } catch {
        // Unreadable frame: fail its call (server writes "id" first), or every call if the id is lost too.
        const id = Number(/^\{"id":\s*(-?\d+)/.exec(raw)?.[1]);
        const err = new Error("Nitro engine sent an unreadable response.");
        for (const [k, p] of pending) if (Number.isNaN(id) || k === id) {
          pending.delete(k);
          p.reject(err);
        }
        return;
      }
      if (typeof msg.bridge === "number") return bridgeHandler?.(msg as unknown as BridgePush);
      const p = pending.get(msg.id);
      if (!p) return;
      if ("progress" in msg) return p.onProgress?.(msg.progress);
      pending.delete(msg.id);
      if (msg.errorMessage !== undefined) p.reject(new Error(msg.errorMessage));
      else p.resolve(msg.data);
    };
  });
  return opening;
};

export interface NitroCallOptions {
  /** Antimony to load first; omit to use whatever this socket last loaded. */
  model?: string;
  onProgress?: (progress: unknown) => void;
  /** Aborting sends a cancel; the handler sees ctx.cancelled and should stop and report partial results. */
  signal?: AbortSignal;
  /** Reject if the engine sends no final answer in this long (each progress frame restarts the clock). Default 60 s. */
  timeoutMs?: number;
}

export const nitroCall = async <T = unknown>(
  type: string,
  payload: unknown,
  { model, onProgress, signal, timeoutMs = 60_000 }: NitroCallOptions = {},
): Promise<T> => {
  const ws = await open();
  const id = nextId++;
  return new Promise<T>((resolve, reject) => {
    let timer: ReturnType<typeof setTimeout>;
    const arm = () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        if (!pending.delete(id)) return;
        reject(new Error("Nitro engine did not answer."));
        try { ws.send(JSON.stringify({ type: "cancel", id })); } catch { /* socket gone */ }
      }, timeoutMs);
    };
    arm();
    const done = <A>(fn: (a: A) => void) => (a: A) => (clearTimeout(timer), fn(a));
    pending.set(id, {
      resolve: done(resolve as (d: unknown) => void),
      reject: done(reject),
      onProgress: (p) => (arm(), onProgress?.(p)),
    });
    signal?.addEventListener("abort", () => { try { ws.send(JSON.stringify({ type: "cancel", id })); } catch { /* socket gone */ } }, { once: true });
    try {
      ws.send(JSON.stringify({ type, id, internalState: model, payload }));
    } catch (e) {
      pending.get(id)?.reject(e instanceof Error ? e : new Error(String(e)));
      pending.delete(id);
    }
  });
};
