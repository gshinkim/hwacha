import { afterEach, expect, it, vi } from "vitest";
import { SocketTaskPool } from "./taskPool";

/** Minimal WebSocket stand-in: first socket fails (engine not up yet), later ones open and echo `{id, data}`. */
class FakeSocket extends EventTarget {
  static CONNECTING = 0; static OPEN = 1; static CLOSING = 2; static CLOSED = 3;
  static made = 0;
  readyState = FakeSocket.CONNECTING;
  constructor(_url: string) {
    super();
    const ok = FakeSocket.made++ > 0;
    setTimeout(() => {
      this.readyState = ok ? FakeSocket.OPEN : FakeSocket.CLOSED;
      this.dispatchEvent(new Event(ok ? "open" : "error"));
    });
  }
  send(raw: string) {
    const { id } = JSON.parse(raw) as { id: number };
    setTimeout(() => this.dispatchEvent(Object.assign(new Event("message"), { data: JSON.stringify({ id, data: "ran" }) })));
  }
  close() { this.readyState = FakeSocket.CLOSED; }
}

afterEach(() => vi.unstubAllGlobals());

it("reopens the engine socket when it was closed (engine started after the app)", async () => {
  vi.stubGlobal("WebSocket", FakeSocket);
  const pool = new SocketTaskPool();
  pool.connect("ws://x");
  await new Promise((r) => setTimeout(r, 5)); // first socket errors and is now CLOSED
  await expect(pool.runTask("timeCourse", {}, "model")).resolves.toBe("ran");
  expect(FakeSocket.made).toBe(2);
});
