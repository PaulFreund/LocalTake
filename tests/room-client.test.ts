import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { RoomClient } from "../apps/client/src/room/client.js";
import {
  rememberRoom,
  savedRooms,
  type SavedRoom,
} from "../apps/client/src/room/session-link.js";
import type { Credentials } from "../packages/protocol/src/index.js";

class Socket {
  static OPEN = 1;
  static instances: Socket[] = [];
  readyState = 0;
  onopen?: () => void;
  onmessage?: (message: { data: string }) => void;
  onerror?: () => void;
  onclose?: (event: {
    code: number;
    reason: string;
    wasClean: boolean;
  }) => void;
  sent: unknown[] = [];
  constructor() {
    Socket.instances.push(this);
  }
  send(message: string) {
    this.sent.push(JSON.parse(message));
  }
  close() {
    this.readyState = 3;
  }
  open() {
    this.readyState = 1;
    this.onopen?.();
  }
  message(data: unknown) {
    this.onmessage?.({ data: JSON.stringify(data) });
  }
}

let room: RoomClient;
// These protocol tests inject persistence; actual IndexedDB is exercised in the
// browser restart fixture, including commit failure and a hard process abort.
const persist = async (value: SavedRoom) => {
  rememberRoom(value);
};
const credentials = (): Credentials => ({
  roomId: crypto.randomUUID(),
  participantId: crypto.randomUUID(),
  token: crypto.randomUUID(),
});
const welcome = (value: Credentials) => ({
  type: "welcome",
  participantId: value.participantId,
  state: { roomId: value.roomId, peers: [], take: null },
  iceServers: [],
});
const response = (value: Credentials) =>
  ({ ok: true, status: 200, json: async () => value }) as Response;

beforeEach(() => {
  vi.useFakeTimers();
  const storage = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => storage.set(key, value),
  });
  vi.stubGlobal("location", {
    href: "https://record.example.test/",
    protocol: "https:",
  });
  vi.stubGlobal("WebSocket", Socket);
  Socket.instances = [];
  room = new RoomClient(persist);
});
afterEach(() => {
  room.leave();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("disconnects the old room and remembers each identity under its own room", async () => {
  const old = credentials(),
    next = credentials();
  await room.join(old, "Guest");
  const oldSocket = Socket.instances[0];
  oldSocket.open();
  oldSocket.message(welcome(old));
  await room.join(next, "Guest");
  const nextSocket = Socket.instances[1];
  nextSocket.open();
  nextSocket.message(welcome(next));
  expect(oldSocket.readyState).toBe(3);
  expect(room.state?.roomId).toBe(next.roomId);
  expect(savedRooms()[old.roomId].credentials).toEqual(old);
  expect(savedRooms()[next.roomId].credentials).toEqual(next);
});

it("ignores late events from the previous room after a link switch", async () => {
  const old = credentials(),
    next = credentials();
  await room.join(old, "Guest");
  const oldSocket = Socket.instances[0];
  await room.join(next, "Guest");
  const nextSocket = Socket.instances[1];
  nextSocket.open();
  nextSocket.message(welcome(next));
  const messages = vi.fn();
  room.addEventListener("message", messages);
  const sent = nextSocket.sent.length;
  oldSocket.onopen?.();
  oldSocket.message(welcome(old));
  oldSocket.onclose?.({
    code: 1008,
    reason: "Old room rejected",
    wasClean: true,
  });
  expect(nextSocket.sent).toHaveLength(sent);
  expect(messages).not.toHaveBeenCalled();
  expect(room.credentials).toEqual(next);
  expect(room.state?.roomId).toBe(next.roomId);
  expect(room.connected).toBe(true);
});

it("retains fresh remote reports for the host and clears them when the sender reconnects", async () => {
  const own = credentials();
  const sender = credentials().participantId;
  await room.join(own, "Host");
  const socket = Socket.instances[0];
  socket.open();
  const peers = [
    { id: own.participantId, role: "host", connected: true },
    {
      id: sender,
      role: "guest",
      connected: true,
      connectionId: crypto.randomUUID(),
    },
  ];
  const state = { roomId: own.roomId, peers, take: null };
  socket.message({ ...welcome(own), state, features: ["diag"] });
  expect(room.diagnosticsSupported).toBe(true);
  socket.message({
    type: "peer.diag",
    from: sender,
    diag: { mic: "Testmikrofon" },
  });
  expect(room.remoteDiagnostics.get(sender)?.report.mic).toBe("Testmikrofon");
  socket.message({
    type: "room.state",
    state: {
      ...state,
      peers: [peers[0], { ...peers[1], connectionId: crypto.randomUUID() }],
    },
  });
  expect(room.remoteDiagnostics.size).toBe(0);
  socket.message({
    ...welcome(own),
    state: {
      ...state,
      peers: peers.map((peer) => ({ ...peer, role: "guest" })),
    },
  });
  socket.message({
    type: "peer.diag",
    from: sender,
    diag: { mic: "Testmikrofon" },
  });
  expect(room.remoteDiagnostics.size).toBe(0);
});

it("allows a closing tab to release the identity and times out an active duplicate", async () => {
  const value = credentials();
  let grant: () => void = () => {};
  const request = vi.fn(
    (
      _name: string,
      { signal }: { signal: AbortSignal },
      callback: () => Promise<void>,
    ) =>
      new Promise<void>((resolve, reject) => {
        const cancelled = () => reject(signal.reason);
        signal.addEventListener("abort", cancelled, { once: true });
        grant = () => {
          signal.removeEventListener("abort", cancelled);
          if (!signal.aborted) void callback().then(resolve, reject);
        };
      }),
  );
  vi.stubGlobal("navigator", { locks: { request } });
  const reopening = room.join(value, "Guest");
  await vi.advanceTimersByTimeAsync(2_500);
  expect(Socket.instances).toHaveLength(0);
  grant();
  await reopening;
  expect(Socket.instances).toHaveLength(1);

  const duplicate = new RoomClient(persist);
  const blocked = expect(duplicate.join(value, "Guest")).rejects.toThrow(
    "anderen Tab geöffnet",
  );
  await vi.advanceTimersByTimeAsync(5_000);
  await blocked;
  expect(duplicate.credentials).toBeNull();
  expect(Socket.instances).toHaveLength(1);
});

it("does not let a slower previous invitation replace the newer room", async () => {
  const old = credentials(),
    next = credentials();
  let finishOld!: (response: Response) => void;
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            finishOld = resolve;
          }),
      )
      .mockResolvedValueOnce(response(next)),
  );
  const pending = room.accept("old-invitation", "Guest", old.roomId);
  const cancelled = expect(pending).rejects.toMatchObject({
    name: "AbortError",
  });
  await room.accept("new-invitation", "Guest", next.roomId);
  finishOld(response(old));
  await cancelled;
  expect(room.credentials).toEqual(next);
  expect(Socket.instances).toHaveLength(1);
});

it("does not join an invitation that finishes after leaving its page", async () => {
  let finish!: (response: Response) => void;
  vi.stubGlobal(
    "fetch",
    vi.fn(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    ),
  );
  const pending = room.accept("invitation", "Guest");
  const cancelled = expect(pending).rejects.toMatchObject({
    name: "AbortError",
  });
  room.leave();
  finish(response(credentials()));
  await cancelled;
  expect(room.credentials).toBeNull();
  expect(Socket.instances).toHaveLength(0);
});

it("keeps a response for a different room out of the linked room", async () => {
  vi.stubGlobal("fetch", vi.fn().mockResolvedValue(response(credentials())));
  await expect(
    room.accept("invitation", "Guest", crypto.randomUUID()),
  ).rejects.toThrow("nicht zum Raum");
  expect(room.credentials).toBeNull();
  expect(Socket.instances).toHaveLength(0);
});

it("discards a failed old request instead of reporting it for the new room", async () => {
  const next = credentials();
  let fail!: (reason: Error) => void;
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise((_, reject) => {
            fail = reject;
          }),
      )
      .mockResolvedValueOnce(response(next)),
  );
  const pending = room.accept("old-invitation", "Guest");
  const cancelled = expect(pending).rejects.toMatchObject({
    name: "AbortError",
  });
  await room.accept("new-invitation", "Guest", next.roomId);
  fail(new Error("Old network failed"));
  await cancelled;
  expect(room.credentials).toEqual(next);
});

it("keeps an active identity in its original tab and releases it on leave", async () => {
  const held = new Set<string>();
  vi.stubGlobal("navigator", {
    locks: {
      request: async (
        key: string,
        { signal }: { signal: AbortSignal },
        callback: (lock: unknown) => unknown,
      ) => {
        if (held.has(key)) {
          return new Promise((_, reject) => {
            signal.addEventListener("abort", () => reject(signal.reason), {
              once: true,
            });
          });
        }
        held.add(key);
        try {
          return await callback({ name: key });
        } finally {
          held.delete(key);
        }
      },
    },
  });
  const value = credentials();
  const other = new RoomClient(persist);
  try {
    await room.join(value, "Guest");
    const first = Socket.instances[0];
    first.open();
    first.message(welcome(value));
    const rejected = expect(other.join(value, "Guest")).rejects.toThrow(
      "anderen Tab",
    );
    await vi.advanceTimersByTimeAsync(5_000);
    await rejected;
    expect(room.connected).toBe(true);
    expect(Socket.instances).toHaveLength(1);
    expect(other.credentials).toBeNull();
    room.leave();
    await Promise.resolve();
    await other.join(value, "Guest");
    expect(other.credentials).toEqual(value);
    expect(Socket.instances).toHaveLength(2);
  } finally {
    other.leave();
  }
});

it("replaces a silent socket after suspend without changing the saved identity", async () => {
  const value = credentials();
  await room.join(value, "Guest");
  const first = Socket.instances[0];
  first.open();
  first.message(welcome(value));
  // The socket remains OPEN even though no clock reply or close arrives.
  await vi.advanceTimersByTimeAsync(20_000);
  expect(Socket.instances).toHaveLength(2);
  expect(first.readyState).toBe(3);
  const next = Socket.instances[1];
  next.open();
  next.message(welcome(value));
  expect(next.sent[0]).toMatchObject({ type: "auth", token: value.token });
  expect(savedRooms()[value.roomId].credentials).toEqual(value);
  expect(room.connected).toBe(true);
});

it.each([false, true])(
  "waits for the native identity release before rejoining (leave cancels: %s)",
  async (cancel) => {
    const held = new Set<string>();
    const releases: (() => void)[] = [];
    const request = vi.fn(
      async (
        key: string,
        _options: unknown,
        callback: (lock: unknown) => unknown,
      ) => {
        if (held.has(key)) return callback(null);
        held.add(key);
        try {
          return await callback({ name: key });
        } finally {
          await new Promise<void>((resolve) =>
            releases.push(() => {
              held.delete(key);
              resolve();
            }),
          );
        }
      },
    );
    vi.stubGlobal("navigator", { locks: { request } });
    const value = credentials();
    await room.join(value, "Guest");
    const pending = room.join(value, "Renamed guest");
    const outcome = cancel
      ? expect(pending).rejects.toMatchObject({ name: "AbortError" })
      : expect(pending).resolves.toBeUndefined();
    await Promise.resolve();
    await Promise.resolve();
    expect(releases).toHaveLength(1);
    expect(request).toHaveBeenCalledTimes(1);
    expect(Socket.instances).toHaveLength(1);
    if (cancel) room.leave();
    releases.shift()!();
    await outcome;
    expect(Socket.instances).toHaveLength(cancel ? 1 : 2);
    expect(room.credentials).toEqual(cancel ? null : value);
    room.leave();
    await Promise.resolve();
    await Promise.resolve();
    for (const release of releases) release();
  },
);

it("retries a hung initial connection and ignores its late welcome", async () => {
  const value = credentials();
  await room.join(value, "Guest");
  const first = Socket.instances[0];
  await vi.advanceTimersByTimeAsync(15_000);
  expect(Socket.instances).toHaveLength(2);
  first.message(welcome(value));
  expect(room.connected).toBe(false);
  expect(room.state).toBeNull();
  const next = Socket.instances[1];
  next.open();
  next.message(welcome(value));
  expect(room.connected).toBe(true);
});

it("reconnects a closed transport on online/foreground without waiting for backoff", async () => {
  const value = credentials();
  await room.join(value, "Guest");
  const first = Socket.instances[0];
  first.open();
  first.message(welcome(value));
  first.readyState = 3;
  first.onclose?.({ code: 1006, reason: "network changed", wasClean: false });
  room.resume();
  expect(Socket.instances).toHaveLength(2);
  await vi.advanceTimersByTimeAsync(500);
  expect(Socket.instances).toHaveLength(2);
});

it("does not start a connection when the identity cannot be persisted", async () => {
  vi.stubGlobal("localStorage", {
    getItem: () => null,
    setItem: () => {
      throw new DOMException("Full", "QuotaExceededError");
    },
  });
  await expect(room.join(credentials(), "Guest")).rejects.toThrow(
    "nicht gespeichert",
  );
  expect(room.credentials).toBeNull();
  expect(Socket.instances).toHaveLength(0);
});

it("cancels an obsolete invitation during a storage lookup while retaining the current socket", async () => {
  const current = credentials();
  await room.join(current, "Current guest");
  Socket.instances[0].open();
  Socket.instances[0].message(welcome(current));
  let finish!: (value: Response) => void;
  vi.stubGlobal(
    "fetch",
    vi.fn(
      () =>
        new Promise<Response>((resolve) => {
          finish = resolve;
        }),
    ),
  );
  const pending = room.accept("obsolete-invitation", "Old guest");
  const cancelled = expect(pending).rejects.toMatchObject({
    name: "AbortError",
  });
  room.cancelPendingJoin();
  finish(response(credentials()));
  await cancelled;
  expect(room.credentials).toEqual(current);
  expect(room.connected).toBe(true);
  expect(Socket.instances).toHaveLength(1);
  expect(Socket.instances[0].readyState).toBe(1);
});

it("does not connect when navigation cancels an identity write that later commits", async () => {
  let commit!: () => void;
  const write = vi.fn(
    () =>
      new Promise<void>((resolve) => {
        commit = resolve;
      }),
  );
  room = new RoomClient(write);
  const pending = room.join(credentials(), "Guest");
  const cancelled = expect(pending).rejects.toMatchObject({
    name: "AbortError",
  });
  await vi.waitFor(() => expect(write).toHaveBeenCalledOnce());
  room.cancelPendingJoin();
  commit();
  await cancelled;
  expect(room.credentials).toBeNull();
  expect(Socket.instances).toHaveLength(0);
});

it("waits for the durable identity commit before constructing a socket", async () => {
  let commit!: () => void;
  const write = vi.fn(
    () =>
      new Promise<void>((resolve) => {
        commit = resolve;
      }),
  );
  room = new RoomClient(write);
  const value = credentials(),
    pending = room.join(value, "Guest");
  await vi.waitFor(() => expect(write).toHaveBeenCalledOnce());
  expect(room.credentials).toBeNull();
  expect(Socket.instances).toHaveLength(0);
  commit();
  await pending;
  expect(room.credentials).toEqual(value);
  expect(Socket.instances).toHaveLength(1);
});

it.each([false, true])(
  "keeps a newer identity lease when an old write settles (failure: %s)",
  async (fail) => {
    const held = new Set<string>();
    vi.stubGlobal("navigator", {
      locks: {
        request: async (
          key: string,
          _options: unknown,
          callback: (lock: unknown) => unknown,
        ) => {
          if (held.has(key)) return callback(null);
          held.add(key);
          try {
            return await callback({ name: key });
          } finally {
            held.delete(key);
          }
        },
      },
    });
    let finish!: () => void;
    const write = vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise<void>((resolve, reject) => {
            finish = () =>
              fail ? reject(new Error("Write aborted")) : resolve();
          }),
      )
      .mockResolvedValue(undefined);
    room = new RoomClient(write);
    const old = credentials(),
      next = credentials();
    const pending = room.join(old, "Old guest");
    const cancelled = expect(pending).rejects.toMatchObject({
      name: "AbortError",
    });
    await vi.waitFor(() => expect(write).toHaveBeenCalledOnce());
    await room.join(next, "New guest");
    finish();
    await cancelled;
    expect(room.credentials).toEqual(next);
    expect(Socket.instances).toHaveLength(1);
    expect([...held]).toEqual([
      `localtake-room-${next.roomId}-${next.participantId}`,
    ]);
    room.leave();
    await vi.waitFor(() => expect(held.size).toBe(0));
  },
);
