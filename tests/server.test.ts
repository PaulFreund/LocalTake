import { afterEach, describe, expect, it } from "vitest";
import { WebSocket } from "ws";
import { createHmac, randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createApp, type Config } from "./helpers/rust-server.js";
import type {
  Credentials,
  ServerMessage,
} from "../packages/protocol/src/index.js";

const opened: {
  app: Awaited<ReturnType<typeof createApp>>;
  sockets: WebSocket[];
}[] = [];
afterEach(async () => {
  for (const { app, sockets } of opened.splice(0)) {
    sockets.forEach((s) => s.terminate());
    await app.close();
  }
});
async function fixture(config: Partial<Config> = {}) {
  const app = await createApp({
    secret: "a".repeat(64),
    origin: "http://localhost:5173",
    ...config,
  });
  const address = await app.listen({ host: "127.0.0.1", port: 0 });
  const sockets: WebSocket[] = [];
  opened.push({ app, sockets });
  const host = (
    await app.inject({
      method: "POST",
      url: "/api/rooms",
      payload: { name: "Host", roomName: "Podcast" },
    })
  ).json<Credentials>();
  async function connect(credentials: Credentials, name: string) {
    const ws = new WebSocket(address.replace("http", "ws") + "/ws", {
      origin: "http://localhost:5173",
    });
    sockets.push(ws);
    const messages: ServerMessage[] = [];
    ws.on("message", (raw) => messages.push(JSON.parse(raw.toString())));
    const wait = async (predicate: (m: ServerMessage) => boolean) => {
      for (let i = 0; i < 200; i++) {
        const index = messages.findIndex(predicate);
        if (index >= 0) return messages.splice(index, 1)[0];
        await new Promise((r) => setTimeout(r, 10));
      }
      throw new Error(
        "Expected websocket message not received: " + JSON.stringify(messages),
      );
    };
    await new Promise<void>((resolve, reject) => {
      ws.once("open", resolve);
      ws.once("error", reject);
    });
    ws.send(
      JSON.stringify({
        type: "auth",
        version: 1,
        token: credentials.token,
        name,
      }),
    );
    const welcome = await wait((m) => m.type === "welcome");
    return {
      ws,
      welcome,
      wait,
      send: (message: unknown) => ws.send(JSON.stringify(message)),
    };
  }
  const join = async () =>
    (
      await app.inject({
        method: "POST",
        url: "/api/rooms/join",
        payload: { name: "Guest", inviteToken: host.inviteToken },
      })
    ).json<Credentials>();
  return { app, host, connect, join };
}
describe("coordinator over real WebSockets", () => {
  it("reconnects a long-lived room and keeps recording reports free of hardware details", async () => {
    const f = await fixture();
    const host = await f.connect(f.host, "Host");
    const recordingId = randomUUID();
    const sources = Array.from({ length: 16 }, () => ({
      trackId: randomUUID(),
      label: "x".repeat(120),
      kind: "video",
      state: "saved",
      savedSeconds: 10,
      capturedSeconds: 10,
      bytes: 1000,
      segments: 1,
      error: "e".repeat(300),
      warning: "w".repeat(300),
    }));
    for (let i = 0; i < 31; i++) {
      const credentials = await f.join();
      const guest = await f.connect(credentials, `Gast ${i}`);
      guest.send({
        type: "record.status",
        status: { recordingId, state: "saved", sources },
      });
      await host.wait(
        (m) =>
          m.type === "room.state" &&
          m.state.peers.some(
            (p) =>
              p.id === credentials.participantId &&
              p.recording?.recordingId === recordingId,
          ),
      );
      guest.ws.close();
      await host.wait(
        (m) =>
          m.type === "room.state" &&
          m.state.peers.some(
            (p) => p.id === credentials.participantId && !p.connected,
          ),
      );
    }
    const replacement = await f.connect(f.host, "Host reconnect");
    const welcome = JSON.stringify(replacement.welcome);
    expect(welcome).not.toContain(sources[0].label);
    expect(welcome).not.toContain(sources[0].error);
    expect(welcome).not.toContain(sources[0].warning);
    expect(
      replacement.welcome.type === "welcome" && replacement.welcome.state.peers,
    ).toHaveLength(32);
    replacement.send({ type: "clock.probe", t1: 123 });
    expect(
      await replacement.wait((m) => m.type === "clock.reply"),
    ).toMatchObject({ t1: 123 });
  });
  it("issues Node-compatible HMAC tokens and accepts previously issued Node tokens", async () => {
    const f = await fixture();
    const [data, signature] = f.host.token.split(".");
    expect(signature).toBe(
      createHmac("sha256", "a".repeat(64)).update(data).digest("base64url"),
    );
    const claims = JSON.parse(Buffer.from(data, "base64url").toString());
    expect(claims).toMatchObject({
      purpose: "session",
      role: "host",
      roomId: f.host.roomId,
      participantId: f.host.participantId,
    });
    const nodeData = Buffer.from(
      JSON.stringify({ ...claims, roomName: "  Podcast  " }),
    ).toString("base64url");
    const token = `${nodeData}.${createHmac("sha256", "a".repeat(64)).update(nodeData).digest("base64url")}`;
    expect(
      (await f.connect({ ...f.host, token }, "Alter Node-Zugang")).welcome,
    ).toMatchObject({
      participantId: f.host.participantId,
      state: { roomId: f.host.roomId, name: "Podcast" },
    });
  });
  it("reopens existing rooms and invitations after a coordinator restart", async () => {
    const old = await fixture();
    await old.app.close();
    const next = await fixture();
    const host = await next.connect(old.host, "Host nach Neustart");
    expect(host.welcome).toMatchObject({
      state: {
        roomId: old.host.roomId,
        name: "Podcast",
        archiveDestinationId: old.host.participantId,
      },
    });
    const joined = await next.app.inject({
      method: "POST",
      url: "/api/rooms/join",
      payload: { name: "Guest", inviteToken: old.host.inviteToken },
    });
    expect(joined.statusCode).toBe(200);
    expect(joined.json().roomId).toBe(old.host.roomId);
  });
  it("restores the same running take and an acknowledged stop after hard coordinator restarts", async () => {
    const prefix = join(resolve(tmpdir()), "localtake-take-state-");
    const takeStateDirectory = await mkdtemp(prefix);
    const stages: Awaited<ReturnType<typeof fixture>>[] = [];
    async function restart() {
      const current = stages.at(-1);
      if (current) await current.app.crash();
      const next = await fixture({ takeStateDirectory });
      stages.push(next);
      return next;
    }

    try {
      const first = await restart();
      const guestCredentials = await first.join();
      const host = await first.connect(first.host, "Archiv");
      const guest = await first.connect(guestCredentials, "Aufnahme");
      host.send({ type: "room.quality", quality: "2160" });
      host.send({
        type: "ready",
        ready: false,
        archiveReady: true,
        reason: "Nur Archiv",
      });
      guest.send({ type: "ready", ready: true });
      await host.wait(
        (m) =>
          m.type === "room.state" &&
          m.state.peers.some(
            (p) => p.id === first.host.participantId && !!p.archiveReady,
          ) &&
          m.state.peers.some(
            (p) => p.id === guestCredentials.participantId && p.ready,
          ),
      );
      const commandId = randomUUID().toUpperCase();
      host.send({ type: "record.prepare", commandId });
      const preparation = await guest.wait((m) => m.type === "record.prepare");
      if (preparation.type !== "record.prepare")
        throw new Error("Missing preparation");
      const recordingId = preparation.take.id;
      guest.send({
        type: "record.ready",
        recordingId,
        ready: true,
        prepared: true,
      });
      const started = await guest.wait((m) => m.type === "record.start");
      if (started.type !== "record.start" || started.take.startAt === undefined)
        throw new Error("Missing start");
      guest.send({
        type: "record.status",
        status: { recordingId, state: "recording", sources: [] },
      });
      await host.wait(
        (m) =>
          m.type === "room.state" &&
          m.state.peers.some(
            (p) =>
              p.id === guestCredentials.participantId &&
              p.recording?.recordingId === recordingId &&
              p.recording.state === "recording",
          ),
      );
      host.send({ type: "clock.probe", t1: 123 });
      const previousClock = await host.wait((m) => m.type === "clock.reply");
      if (previousClock.type !== "clock.reply")
        throw new Error("Missing clock");

      const second = await restart();
      const continued = await second.connect(guestCredentials, "Aufnahme");
      expect(continued.welcome).toMatchObject({
        serverEpoch: previousClock.epoch,
        state: {
          roomId: first.host.roomId,
          quality: "2160",
          archiveDestinationId: first.host.participantId,
          take: {
            id: recordingId,
            commandId,
            phase: "recording",
            startAt: started.take.startAt,
            participants: [guestCredentials.participantId],
            excluded: { [first.host.participantId]: "Nur Archiv" },
          },
        },
      });
      if (continued.welcome.type !== "welcome")
        throw new Error("Missing welcome");
      expect(continued.welcome.state.take?.markers ?? []).toEqual([]);
      expect(continued.welcome.state.peers).toEqual(
        expect.arrayContaining([
          expect.objectContaining({
            id: first.host.participantId,
            connected: false,
          }),
          expect.objectContaining({
            id: guestCredentials.participantId,
            recording: { recordingId, state: "recording", sources: [] },
          }),
        ]),
      );
      continued.send({ type: "clock.probe", t1: 124 });
      const clock = await continued.wait((m) => m.type === "clock.reply");
      if (clock.type !== "clock.reply") throw new Error("Missing clock");
      expect(clock.t2).toBeGreaterThanOrEqual(previousClock.t3 - 10);
      const reconnectedHost = await second.connect(first.host, "Archiv");
      const markerId = randomUUID();
      continued.send({
        type: "marker",
        recordingId,
        markerId,
        kind: "B",
        at: started.take.startAt,
      });
      await reconnectedHost.wait(
        (m) => m.type === "room.state" && !!m.state.take?.markers?.length,
      );
      const stop = {
        type: "record.stop",
        recordingId,
        commandId: randomUUID(),
      };
      reconnectedHost.send(stop);
      const stopped = await continued.wait((m) => m.type === "record.stop");
      if (stopped.type !== "record.stop" || stopped.stopAt === undefined)
        throw new Error("Missing stop time");

      const third = await restart();
      const stoppingGuest = await third.connect(guestCredentials, "Aufnahme");
      expect(stoppingGuest.welcome).toMatchObject({
        serverEpoch: previousClock.epoch,
        state: {
          take: {
            id: recordingId,
            phase: "stopping",
            stopAt: stopped.stopAt,
            markers: [{ id: markerId, seconds: 0 }],
          },
        },
      });
      const stoppingHost = await third.connect(first.host, "Archiv");
      const duplicateStops: ServerMessage[] = [];
      stoppingHost.ws.on("message", (raw) => {
        const message = JSON.parse(raw.toString()) as ServerMessage;
        if (message.type === "record.stop") duplicateStops.push(message);
      });
      stoppingHost.send(stop);
      stoppingHost.send({ type: "clock.probe", t1: 125 });
      await stoppingHost.wait((m) => m.type === "clock.reply");
      expect(duplicateStops).toEqual([]);
      stoppingGuest.send({
        type: "record.status",
        status: { recordingId, state: "partial", sources: [] },
      });
      await stoppingHost.wait(
        (m) => m.type === "room.state" && m.state.take?.phase === "done",
      );
    } finally {
      for (const stage of stages) await stage.app.close();
      if (!resolve(takeStateDirectory).startsWith(prefix))
        throw new Error("Unexpected take state test directory");
      await rm(takeStateDirectory, { recursive: true, force: true });
    }
  });
  it("withdraws a failed prepared writer while the healthy recorder starts and settles", async () => {
    const f = await fixture();
    const recipient = await f.join();
    const host = await f.connect(f.host, "Host");
    const guest = await f.connect(recipient, "Gast");
    host.send({ type: "ready", ready: true, archiveReady: true });
    guest.send({ type: "ready", ready: true });
    await host.wait(
      (m) => m.type === "room.state" && m.state.peers.every((p) => p.ready),
    );
    host.send({ type: "record.prepare", commandId: randomUUID() });
    const preparing = await guest.wait((m) => m.type === "record.prepare");
    if (preparing.type !== "record.prepare")
      throw new Error("Missing preparation");
    const recordingId = preparing.take.id;
    const ready = {
      type: "record.ready",
      recordingId,
      ready: true,
      prepared: true,
    };
    guest.send(ready);
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        !!m.state.take?.ready.includes(recipient.participantId),
    );
    guest.send({
      type: "record.status",
      status: { recordingId, state: "failed", sources: [] },
    });
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.take?.phase === "preparing" &&
        !!m.state.take.excluded?.[recipient.participantId],
    );
    guest.send(ready);
    host.send(ready);
    expect(await host.wait((m) => m.type === "record.start")).toMatchObject({
      take: {
        participants: [f.host.participantId],
        ready: [f.host.participantId],
      },
    });
    host.send({ type: "record.stop", commandId: randomUUID(), recordingId });
    await host.wait((m) => m.type === "record.stop");
    host.send({
      type: "record.status",
      status: { recordingId, state: "partial", sources: [] },
    });
    const done = await guest.wait(
      (m) => m.type === "room.state" && m.state.take?.phase === "done",
    );
    if (done.type !== "room.state") throw new Error("Missing stopped room");
    expect(
      done.state.peers.find((p) => p.id === recipient.participantId)?.connected,
    ).toBe(true);
  });

  it("preserves known partial track sizes across empty and older reports", async () => {
    const f = await fixture();
    const host = await f.connect(f.host, "Host");
    host.send({ type: "ready", ready: true, archiveReady: true });
    host.send({ type: "record.prepare", commandId: randomUUID() });
    const preparing = await host.wait((m) => m.type === "record.prepare");
    if (preparing.type !== "record.prepare")
      throw new Error("Missing preparation");
    const recordingId = preparing.take.id;
    host.send({
      type: "record.ready",
      recordingId,
      ready: true,
      prepared: true,
    });
    await host.wait((m) => m.type === "record.start");
    host.send({ type: "record.stop", recordingId, commandId: randomUUID() });
    await host.wait((m) => m.type === "record.stop");
    const source = {
      trackId: randomUUID(),
      label: "Mikrofon",
      kind: "audio",
      state: "partial",
      savedSeconds: 1,
      capturedSeconds: 1,
      bytes: 1000,
      segments: 1,
    };
    const second = { ...source, trackId: randomUUID(), bytes: 2400 };
    host.send({
      type: "record.status",
      status: { recordingId, state: "partial", sources: [source] },
    });
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.take?.phase === "done" &&
        m.state.peers[0].recording?.sources[0]?.bytes === 1000,
    );
    host.send({
      type: "record.status",
      status: { recordingId, state: "partial", sources: [source, second] },
    });
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers[0].recording?.sources.length === 2,
    );
    host.send({
      type: "record.status",
      status: { recordingId, state: "partial", sources: [] },
    });
    host.send({
      type: "record.status",
      status: { recordingId, state: "partial", sources: [source] },
    });
    host.send({
      type: "record.status",
      status: {
        recordingId,
        state: "partial",
        sources: [source, { ...second, bytes: 1200 }],
      },
    });
    host.send({ type: "clock.probe", t1: 2 });
    await host.wait((m) => m.type === "clock.reply");
    const observer = await f.connect(await f.join(), "Beobachter");
    if (observer.welcome.type !== "welcome") throw new Error("Missing welcome");
    expect(
      observer.welcome.state.peers.find((p) => p.id === f.host.participantId)
        ?.recording?.sources,
    ).toEqual([source, second]);
  });

  it("rejects missing or foreign WebSocket origins with the original close code", async () => {
    const f = await fixture();
    for (const origin of [undefined, "https://attacker.invalid"]) {
      const ws = new WebSocket(f.app.address.replace("http", "ws") + "/ws", {
        origin,
      });
      opened.find((o) => o.app === f.app)!.sockets.push(ws);
      const closed = once(ws, "close");
      const [code, reason] = await closed;
      expect(code).toBe(1008);
      expect(reason.toString()).toBe("Origin rejected");
    }
  });
  it("closes unauthenticated sockets after five seconds", async () => {
    const f = await fixture();
    const ws = new WebSocket(f.app.address.replace("http", "ws") + "/ws", {
      origin: "http://localhost:5173",
    });
    opened.find((o) => o.app === f.app)!.sockets.push(ws);
    const [code, reason] = await once(ws, "close");
    expect(code).toBe(1008);
    expect(reason.toString()).toBe("Authentication required");
  });
  it("limits message size and floods while preserving the existing close codes", async () => {
    const f = await fixture();
    const oversized = await f.connect(f.host, "Host");
    const tooLarge = once(oversized.ws, "close");
    // Valid-sized frames isolate the message limit from an early frame-header
    // rejection, where TCP shutdown can hide the close frame on Windows.
    oversized.ws.send("x".repeat(65_536), { fin: false });
    oversized.ws.send("x", { fin: true });
    expect((await tooLarge)[0]).toBe(1009);
    const invalidUtf8 = await f.connect(f.host, "Host");
    const badEncoding = once(invalidUtf8.ws, "close");
    invalidUtf8.ws.send(Buffer.from([0xff]), { binary: false });
    expect((await badEncoding)[0]).toBe(1007);
    for (let attempt = 0; attempt < 3; attempt++) {
      const flood = await f.connect(f.host, "Host");
      const closed = once(flood.ws, "close");
      // Leave valid frames unread when the rate limit closes the connection.
      for (let i = 0; i < 320; i++) flood.send({ type: "clock.probe", t1: i });
      const [code, reason] = await closed;
      expect(code).toBe(1008);
      expect(reason.toString()).toBe("Rate limit");
    }
  });
  it("normalizes media, forwards explicit null ICE candidates, and keeps clocks responsive after invalid messages", async () => {
    const f = await fixture();
    const host = await f.connect(f.host, "Host");
    const credentials = await f.join();
    const guest = await f.connect(credentials, "Guest");
    host.send({
      type: "media",
      media: {
        micMuted: true,
        camMuted: false,
        sharing: true,
        ignored: "strip",
      },
    });
    const state = await guest.wait(
      (m) =>
        m.type === "room.state" && m.state.peers.some((p) => p.media.sharing),
    );
    expect(state.type === "room.state" && state.state.peers[0].media).toEqual({
      micMuted: true,
      camMuted: false,
      sharing: true,
      livePaused: false,
    });
    host.send({
      type: "peer.signal",
      to: credentials.participantId,
      candidate: null,
      ignored: true,
    });
    expect(await guest.wait((m) => m.type === "peer.signal")).toMatchObject({
      candidate: null,
    });
    host.send({
      type: "record.ready",
      recordingId: "bad",
      ready: true,
      prepared: true,
    });
    expect(await host.wait((m) => m.type === "error")).toMatchObject({
      code: "invalid_message",
    });
    host.send({ type: "clock.probe", t1: 123.5 });
    const clock = await host.wait((m) => m.type === "clock.reply");
    expect(clock).toMatchObject({ t1: 123.5 });
    if (clock.type !== "clock.reply" || host.welcome.type !== "welcome")
      throw new Error("Wrong message");
    expect(clock.t3).toBeGreaterThanOrEqual(clock.t2);
    expect(clock.epoch).toBe(host.welcome.serverEpoch);
  });
  it("keeps signaling and recording commands responsive when telemetry storage fails", async () => {
    const f = await fixture({ telemetry: true });
    await f.app.failTelemetry();
    const host = await f.connect(f.host, "Host");
    const guestCredentials = await f.join();
    const guest = await f.connect(guestCredentials, "Guest");
    expect(host.welcome).toMatchObject({ telemetry: { enabled: true } });
    host.send({
      type: "peer.signal",
      to: guestCredentials.participantId,
      description: { type: "offer", sdp: "v=0" },
    });
    expect(await guest.wait((m) => m.type === "peer.signal")).toMatchObject({
      description: { type: "offer" },
    });
    host.send({ type: "ready", ready: true, archiveReady: true });
    guest.send({ type: "ready", ready: true });
    await host.wait(
      (m) => m.type === "room.state" && m.state.peers.every((p) => p.ready),
    );
    host.send({ type: "record.prepare", commandId: randomUUID() });
    const prepare = await host.wait((m) => m.type === "record.prepare");
    if (prepare.type !== "record.prepare") throw new Error("Expected prepare");
    host.send({
      type: "record.ready",
      recordingId: prepare.take.id,
      ready: true,
      prepared: true,
    });
    guest.send({
      type: "record.ready",
      recordingId: prepare.take.id,
      ready: true,
      prepared: true,
    });
    expect(await host.wait((m) => m.type === "record.start")).toMatchObject({
      take: { phase: "recording" },
    });
    host.send({
      type: "record.stop",
      recordingId: prepare.take.id,
      commandId: randomUUID(),
    });
    expect(await guest.wait((m) => m.type === "record.stop")).toMatchObject({
      recordingId: prepare.take.id,
    });
  });
  it("lets anyone mark a recording take and shares the markers in the room state", async () => {
    const f = await fixture();
    const host = await f.connect(f.host, "Host");
    const guest = await f.connect(await f.join(), "Guest");
    expect(host.welcome).toMatchObject({ features: ["diag", "marker"] });
    host.send({ type: "ready", ready: true, archiveReady: true });
    guest.send({ type: "ready", ready: true });
    await host.wait(
      (m) => m.type === "room.state" && m.state.peers.every((p) => p.ready),
    );
    host.send({ type: "record.prepare", commandId: randomUUID() });
    const prepare = await host.wait((m) => m.type === "record.prepare");
    if (prepare.type !== "record.prepare") throw new Error("Expected prepare");
    for (const who of [host, guest])
      who.send({
        type: "record.ready",
        recordingId: prepare.take.id,
        ready: true,
        prepared: true,
      });
    const start = await host.wait((m) => m.type === "record.start");
    if (start.type !== "record.start") throw new Error("Expected start");
    const startAt = start.take.startAt!;
    const markerId = randomUUID();
    const marker = {
      type: "marker",
      recordingId: prepare.take.id,
      markerId,
      kind: "B",
      name: "Interessant",
      at: startAt,
    };
    guest.send(marker);
    guest.send(marker); // duplicate press: stored once
    const state = await host.wait(
      (m) => m.type === "room.state" && !!m.state.take?.markers?.length,
    );
    if (state.type !== "room.state") throw new Error("Expected state");
    expect(state.state.take?.markers).toEqual([
      expect.objectContaining({
        id: markerId,
        kind: "B",
        name: "Interessant",
        seconds: 0,
      }),
    ]);
  });
  it("limits room readiness and archive progress to shared status", async () => {
    const f = await fixture();
    const host = await f.connect(f.host, "Host");
    const credentials = await f.join();
    const guest = await f.connect(credentials, "Guest");
    expect(guest.welcome).toMatchObject({
      state: {
        name: "Podcast",
        archiveDestinationId: f.host.participantId,
        quality: "1080",
      },
    });
    guest.send({ type: "room.quality", quality: "720" });
    expect(await guest.wait((m) => m.type === "error")).toMatchObject({
      message: "Nur der Host bestimmt die Aufnahmequalität.",
    });
    // The former destination choice no longer exists: the host is the master.
    guest.send({
      type: "archive.destination",
      participantId: credentials.participantId,
    });
    expect(await guest.wait((m) => m.type === "error")).toMatchObject({
      message: "Ungültige Nachricht.",
    });
    host.send({ type: "room.quality", quality: "2160" });
    expect(
      await guest.wait(
        (m) => m.type === "room.state" && m.state.quality === "2160",
      ),
    ).toMatchObject({
      state: { archiveDestinationId: f.host.participantId },
    });
    host.send({ type: "ready", ready: true, archiveReady: true });
    guest.send({
      type: "ready",
      ready: false,
      archiveReady: false,
      reason: "Lokaler Testordner",
    });
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers.some(
          (p) =>
            p.id === credentials.participantId &&
            p.readyReason === "Speicherordner nicht freigegeben",
        ),
    );
    guest.send({
      type: "archive.status",
      status: {
        state: "error",
        pending: 1,
        bytes: 0,
        total: 1024,
        reason: "Lokales Testarchiv nicht beschreibbar",
      },
    });
    const uploadState = await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers.some(
          (p) =>
            p.id === credentials.participantId && p.upload?.state === "error",
        ),
    );
    expect(
      uploadState.type === "room.state" &&
        uploadState.state.peers.find((p) => p.id === credentials.participantId)
          ?.upload,
    ).toEqual({ state: "error", pending: 1, bytes: 0, total: 1024 });
    host.send({ type: "record.prepare", commandId: randomUUID() });
    expect(await host.wait((m) => m.type === "record.prepare")).toMatchObject({
      take: {
        participants: [f.host.participantId],
        excluded: {
          [credentials.participantId]: "Speicherordner nicht freigegeben",
        },
      },
    });
  });
  it("starts only prepared writers when the archive host opts out and a source fails", async () => {
    const f = await fixture();
    const goodId = await f.join();
    const badId = await f.join();
    const host = await f.connect(f.host, "Host");
    const good = await f.connect(goodId, "Mikrofon bereit");
    const bad = await f.connect(badId, "Kamera defekt");
    const controlsOutsideRoster: string[] = [];
    bad.ws.on("message", (raw) => {
      const message: ServerMessage = JSON.parse(raw.toString());
      if (message.type === "record.start") controlsOutsideRoster.push("failed");
    });
    host.send({
      type: "ready",
      ready: false,
      archiveReady: true,
      reason: "Nur Archiv",
    });
    good.send({ type: "ready", ready: true });
    bad.send({ type: "ready", ready: true });
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers.length === 3 &&
        m.state.peers.filter((p) => p.ready).length === 2 &&
        m.state.peers.some(
          (p) => p.id === f.host.participantId && !!p.archiveReady,
        ),
    );
    host.send({ type: "record.prepare", commandId: randomUUID() });
    const prepare = await good.wait((m) => m.type === "record.prepare");
    if (prepare.type !== "record.prepare") throw new Error("Wrong message");
    const recordingId = prepare.take.id;
    const late = await f.connect(await f.join(), "Spät beigetreten");
    late.ws.on("message", (raw) => {
      const message: ServerMessage = JSON.parse(raw.toString());
      if (message.type === "record.start" || message.type === "record.prepare")
        controlsOutsideRoster.push("late");
    });
    const confirm = {
      type: "record.ready",
      recordingId,
      ready: true,
      prepared: true,
    };
    late.send(confirm);
    good.send(confirm);
    bad.send({
      type: "record.ready",
      recordingId,
      ready: false,
      reason: "Kameraformat",
    });
    expect(await good.wait((m) => m.type === "record.start")).toMatchObject({
      take: {
        participants: [goodId.participantId],
        ready: [goodId.participantId],
        excluded: {
          [badId.participantId]: "Aufnahmevorbereitung nicht bereit.",
          [f.host.participantId]: "Nur Archiv",
        },
      },
    });
    for (const peer of [host, bad, late])
      await peer.wait(
        (m) => m.type === "room.state" && m.state.take?.phase === "recording",
      );
    expect(controlsOutsideRoster).toEqual([]);
    host.send({ type: "record.stop", commandId: randomUUID(), recordingId });
    expect(await good.wait((m) => m.type === "record.stop")).toMatchObject({
      recordingId,
    });
  });
  it("ends a stopping take when an offline participant cannot report back", async () => {
    const f = await fixture(),
      host = await f.connect(f.host, "Host"),
      guestCredentials = await f.join(),
      guest = await f.connect(guestCredentials, "Guest");
    host.send({ type: "ready", ready: true, archiveReady: true });
    guest.send({ type: "ready", ready: true, archiveReady: true });
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers.length === 2 &&
        m.state.peers.every((p) => p.ready),
    );
    host.send({ type: "record.prepare", commandId: randomUUID() });
    const prepare = await host.wait((m) => m.type === "record.prepare");
    if (prepare.type !== "record.prepare") throw new Error("Wrong message");
    const recordingId = prepare.take.id;
    expect(prepare.take.createdAt).toMatch(/^\d{4}-\d{2}-\d{2}T/);
    for (const peer of [host, guest])
      peer.send({
        type: "record.ready",
        recordingId,
        ready: true,
        prepared: true,
      });
    await host.wait((m) => m.type === "record.start");
    const source = {
      trackId: randomUUID(),
      label: "Synthetic audio",
      kind: "audio",
      state: "saved",
      savedSeconds: 1,
      capturedSeconds: 1,
      bytes: 42,
      segments: 1,
    };
    const status = (state: "recording" | "saved") => ({
      type: "record.status",
      status: {
        recordingId,
        state,
        sources: state === "saved" ? [source] : [],
      },
    });
    guest.send(status("recording"));
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers.some((p) => p.recording?.state === "recording"),
    );
    guest.ws.close();
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers.some(
          (p) => p.id === guestCredentials.participantId && !p.connected,
        ),
    );
    host.send({ type: "record.stop", commandId: randomUUID(), recordingId });
    await host.wait(
      (m) => m.type === "room.state" && m.state.take?.phase === "stopping",
    );
    host.send(status("saved"));
    const done = await host.wait(
      (m) => m.type === "room.state" && m.state.take?.phase === "done",
    );
    // The offline guest stays listed for the session and stops on reconnect.
    expect(
      done.type === "room.state" &&
        done.state.peers.find((p) => p.id === guestCredentials.participantId),
    ).toMatchObject({ connected: false, recording: { state: "recording" } });
  });
  it("withholds TURN URLs and credentials when disabled while preserving STUN", async () => {
    const f = await fixture({
      turnEnabled: false,
      turnUrls: [
        "stun:stun.example.com:3478",
        "turn:relay.example.com:3478",
        "turns:relay.example.com:5349",
      ],
      turnSecret: "test-relay-secret",
    });
    const host = await f.connect(f.host, "Host");
    expect(host.welcome).toMatchObject({
      type: "welcome",
      iceServers: [{ urls: ["stun:stun.example.com:3478"] }],
    });
    if (host.welcome.type !== "welcome") throw new Error("Wrong message");
    expect(host.welcome.iceServers).toHaveLength(1);
    expect(host.welcome.iceServers[0]).not.toHaveProperty("credential");
  });
  it("can re-enable TURN without removing the STUN configuration", async () => {
    const f = await fixture({
      turnEnabled: true,
      turnUrls: ["stun:stun.example.com:3478", "turn:relay.example.com:3478"],
      turnSecret: "test-relay-secret",
    });
    const host = await f.connect(f.host, "Host");
    if (host.welcome.type !== "welcome") throw new Error("Wrong message");
    expect(host.welcome.iceServers).toEqual([
      { urls: ["stun:stun.example.com:3478"] },
      {
        urls: ["turn:relay.example.com:3478"],
        username: expect.stringContaining(`:${f.host.participantId}`),
        credential: expect.any(String),
      },
    ]);
  });
  it("forces relay testing, omits STUN and issues authenticated expiring TURN credentials", async () => {
    const f = await fixture({
      turnEnabled: true,
      iceTransportPolicy: "relay",
      turnUrls: [
        "stun:stun.example.com:3478",
        "turn:relay.example.com:3478?transport=udp",
        "turn:relay.example.com:3478?transport=tcp",
      ],
      turnSecret: "test-relay-secret",
    });
    const host = await f.connect(f.host, "Host");
    if (host.welcome.type !== "welcome") throw new Error("Wrong message");
    expect(host.welcome.iceTransportPolicy).toBe("relay");
    expect(host.welcome.iceServers).toHaveLength(1);
    const relay = host.welcome.iceServers[0];
    expect(relay.urls).toEqual([
      "turn:relay.example.com:3478?transport=udp",
      "turn:relay.example.com:3478?transport=tcp",
    ]);
    const [expires, participant] = relay.username!.split(":");
    expect(participant).toBe(f.host.participantId);
    expect(Number(expires)).toBeGreaterThan(Date.now() / 1000);
    expect(Number(expires)).toBeLessThanOrEqual(Date.now() / 1000 + 86400);
    expect(relay.credential).toBe(
      createHmac("sha1", "test-relay-secret")
        .update(relay.username!)
        .digest("base64"),
    );
  });
  it.each([
    {
      turnEnabled: false,
      turnUrls: ["turn:relay.example.test:3478"],
      turnSecret: "secret",
    },
    { turnEnabled: true, turnUrls: ["turn:relay.example.test:3478"] },
    {
      turnEnabled: true,
      turnUrls: ["stun:stun.example.test:3478"],
      turnSecret: "secret",
    },
  ])(
    "rejects relay-only startup without usable TURN configuration: %j",
    async (config) => {
      await expect(
        fixture({ ...config, iceTransportPolicy: "relay" }),
      ).rejects.toThrow("erfordert einen aktiven TURN-Dienst");
    },
  );
  it("relays SDP and ICE and retains a participant after an old socket is replaced", async () => {
    const f = await fixture();
    const host = await f.connect(f.host, "Host");
    const credentials = await f.join();
    const guest = await f.connect(credentials, "Guest");
    const candidate = {
      candidate: "candidate:1 1 udp 2113937151 example.local 12345 typ host",
      sdpMid: "0",
      sdpMLineIndex: 0,
      usernameFragment: "test",
    };
    host.send({
      type: "peer.signal",
      to: credentials.participantId,
      candidate,
    });
    expect(await guest.wait((m) => m.type === "peer.signal")).toMatchObject({
      type: "peer.signal",
      from: f.host.participantId,
      candidate,
    });
    guest.send({
      type: "peer.signal",
      to: f.host.participantId,
      description: { type: "offer", sdp: "test-sdp" },
    });
    expect(await host.wait((m) => m.type === "peer.signal")).toMatchObject({
      from: credentials.participantId,
      description: { type: "offer", sdp: "test-sdp" },
    });
    guest.send({
      type: "peer.signal",
      to: f.host.participantId,
      restart: true,
    });
    expect(await host.wait((m) => m.type === "peer.signal")).toMatchObject({
      from: credentials.participantId,
      restart: true,
    });
    const replacement = await f.connect(credentials, "Guest reconnected");
    if (
      guest.welcome.type !== "welcome" ||
      replacement.welcome.type !== "welcome"
    )
      throw new Error("Wrong message");
    const originalConnection = guest.welcome.state.peers.find(
      (p) => p.id === credentials.participantId,
    )?.connectionId;
    const nextConnection = replacement.welcome.state.peers.find(
      (p) => p.id === credentials.participantId,
    )?.connectionId;
    expect(originalConnection).toBeTruthy();
    expect(nextConnection).toBeTruthy();
    expect(nextConnection).not.toBe(originalConnection);
    replacement.send({ type: "ready", ready: true });
    const state = await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers.some(
          (p) => p.id === credentials.participantId && p.ready,
        ),
    );
    expect(
      state.type === "room.state" &&
        state.state.peers.filter((p) => p.id === credentials.participantId),
    ).toHaveLength(1);
  });
  it("requires every participant to approve before one deduplicated start and rejects guest control", async () => {
    const f = await fixture(),
      host = await f.connect(f.host, "Host"),
      guestCredentials = await f.join(),
      guest = await f.connect(guestCredentials, "Guest");
    guest.send({ type: "record.prepare", commandId: randomUUID() });
    expect((await guest.wait((m) => m.type === "error")).type).toBe("error");
    host.send({ type: "ready", ready: true });
    guest.send({ type: "ready", ready: true });
    await host.wait(
      (m) =>
        m.type === "room.state" &&
        m.state.peers.length === 2 &&
        m.state.peers.every((p) => p.ready),
    );
    const commandId = randomUUID();
    host.send({ type: "record.prepare", commandId });
    const prepare = await host.wait((m) => m.type === "record.prepare");
    if (prepare.type !== "record.prepare") throw new Error("Wrong message");
    host.send({
      type: "record.ready",
      recordingId: prepare.take.id,
      ready: true,
      prepared: true,
    });
    guest.send({
      type: "record.ready",
      recordingId: prepare.take.id,
      ready: true,
      prepared: true,
    });
    const start = await guest.wait((m) => m.type === "record.start");
    expect(
      start.type === "record.start" && start.take.participants.length,
    ).toBe(2);
    host.send({ type: "record.prepare", commandId });
    host.send({
      type: "record.stop",
      commandId: randomUUID(),
      recordingId: prepare.take.id,
    });
    expect((await guest.wait((m) => m.type === "record.stop")).type).toBe(
      "record.stop",
    );
  });
  it("enforces capacity and isolates signaling across rooms", async () => {
    const f = await fixture(),
      host = await f.connect(f.host, "Host");
    for (let i = 0; i < 3; i++) await f.connect(await f.join(), `Guest ${i}`);
    const full = await f.app.inject({
      method: "POST",
      url: "/api/rooms/join",
      payload: { name: "Fifth", inviteToken: f.host.inviteToken },
    });
    expect(full.statusCode).toBe(409);
    host.send({
      type: "peer.signal",
      to: randomUUID(),
      description: { type: "offer", sdp: "not delivered" },
    });
    const origin = await f.app.inject({
      method: "POST",
      url: "/api/rooms",
      headers: { origin: "https://attacker.invalid" },
      payload: { name: "No" },
    });
    expect(origin.statusCode).toBe(403);
  });
});
