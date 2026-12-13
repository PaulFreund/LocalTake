import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { StudioRuntime } from "../apps/client/src/core/runtime.js";
import { RecordingSession } from "../apps/client/src/recorder/session.js";
import { CaptureManager } from "../apps/client/src/capture/manager.js";
import { PlaybackOutput } from "../apps/client/src/live/output.js";
import { LocalStore } from "../apps/client/src/storage/store.js";
import { backgroundStorage } from "../apps/client/src/storage/activity.js";
import type {
  RoomState,
  RoomTake,
  ServerMessage,
  SessionManifest,
} from "../packages/protocol/src/index.js";
import type { Transfer } from "../apps/client/src/transfer/manager.js";
import { MemoryDirectory } from "./helpers/memory-files.js";

vi.hoisted(() => {
  vi.stubGlobal("window", { addEventListener: () => {} });
  vi.stubGlobal("document", { addEventListener: () => {}, hidden: false });
  vi.stubGlobal("navigator", {
    userAgent: "unit-test",
    mediaDevices: {
      addEventListener: () => {},
      enumerateDevices: async () => [],
    },
    storage: {
      getDirectory: async () => {
        throw new Error("No browser storage in unit test");
      },
    },
  });
  vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {} });
  vi.stubGlobal("location", {
    origin: "http://localhost",
    pathname: "/",
    hash: "",
  });
  // The module also exports its UI singleton. Keep that unrelated instance's
  // constructor timers inert; only the explicit fixture below is exercised.
  vi.stubGlobal("setInterval", () => 0);
});

beforeEach(() => {
  vi.stubGlobal("localStorage", { getItem: () => null });
  vi.stubGlobal("document", { hidden: false });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

async function deletedOriginals() {
  const root = new MemoryDirectory();
  const store = new LocalStore(root as unknown as FileSystemDirectoryHandle);
  const roomId = crypto.randomUUID(),
    host = crypto.randomUUID(),
    guest = crypto.randomUUID();
  const manifest: SessionManifest = {
    formatVersion: 1,
    recordingId: crypto.randomUUID(),
    roomId,
    startedAt: "2026-10-09T10:00:00.000Z",
    participants: [
      { id: host, name: "Host", role: "host", state: "saved", bytes: 10 },
      { id: guest, name: "Guest", role: "guest", state: "saved", bytes: 20 },
    ],
  };
  await store.initialize({
    formatVersion: 1,
    recordingId: manifest.recordingId,
    participantId: guest,
    participantName: "Guest",
    createdAt: manifest.startedAt,
    appVersion: "test",
    roomId,
    trackIds: [crypto.randomUUID()],
  });
  await store.writeSession(manifest);
  // A user removes an old participant folder outside the app. Its host
  // manifest remains, so the missing originals must not be declared delivered.
  const local = await root.getDirectoryHandle("local");
  const take = await local.getDirectoryHandle(manifest.recordingId);
  await take.removeEntry(guest);
  const library = await store.list();
  const manifests = await store.sessions();
  expect(library).toEqual([]);
  expect(manifests).toEqual([manifest]);
  const state: RoomState = {
    roomId,
    archiveDestinationId: host,
    take: null,
    peers: [host, guest].map((id) => ({
      id,
      name: id === host ? "Host" : "Guest",
      role: id === host ? "host" : "guest",
      connected: true,
      ready: true,
      recording: null,
      media: {
        micMuted: false,
        camMuted: false,
        sharing: false,
        livePaused: false,
      },
      upload: { pending: 0, bytes: 0, total: 0, state: "idle" },
    })),
  };
  // Exercise the real runtime's getters and maintenance scheduler without
  // opening devices, starting its constructor timers, or creating a room.
  const studio = Object.create(StudioRuntime.prototype) as StudioRuntime;
  const probe = vi.fn(async () => {});
  Object.assign(studio, {
    revision: 0,
    room: {
      credentials: { roomId, participantId: host },
      state,
      connected: false,
    },
    ownerId: host,
    store,
    storageKind: "folder",
    storageWritable: true,
    storageChoosing: false,
    directoryToReconnect: null,
    library,
    manifests,
    recording: null,
    lastRecording: null,
    armed: false,
    probePassed: false,
    probing: false,
    readinessError: "",
    pendingStart: false,
    openingDefaults: false,
    busy: "",
    archiveError: "",
    archiveWriting: false,
    exportPending: false,
    maintenanceRunning: false,
    nextCheckAt: 0,
    lastPermissionCheck: Date.now(),
    lastHousekeepingAt: Date.now(),
    cleanupLimitedProbeRevision: -1,
    checkRevision: 0,
    roomLinkPending: false,
    capture: { sources: [{ kind: "audio", track: { readyState: "live" } }] },
    transfer: { transfers: new Map<string, Transfer>() },
    sync: {
      items: [],
      status: { pending: 0, bytes: 0, total: 0, state: "idle" },
      tick: vi.fn(async () => {}),
    },
    ensureDefaultSources: vi.fn(async () => {}),
    publishPresence: vi.fn(),
    changed: vi.fn(),
    report: vi.fn(),
    probe,
  });
  const maintain = () =>
    (studio as unknown as { maintain(): Promise<void> }).maintain();
  return { studio, probe, maintain, store, root, manifest };
}

async function groupStart() {
  const { studio, store } = await deletedOriginals();
  vi.stubGlobal("isSecureContext", true);
  vi.spyOn(store, "preflight").mockResolvedValue(undefined);
  const own = studio.room.credentials!.participantId;
  const other = crypto.randomUUID();
  const take: RoomTake = {
    id: crypto.randomUUID(),
    commandId: crypto.randomUUID(),
    createdAt: "2026-12-04T20:01:02.000Z",
    phase: "preparing",
    participants: [own, other],
    ready: [],
  };
  const session = {
    meta: { recordingId: take.id, trackIds: [] },
    status: { recordingId: take.id, state: "recording", sources: [] },
    prepare: vi.fn(async () => {}),
    start: vi.fn(async (_start?: number) => {}),
    stop: vi.fn(async () => {}),
    addEventListener: vi.fn(),
  };
  const newRecording = vi.fn(() => session);
  const send = vi.fn(() => true);
  Object.assign(studio, {
    armed: true,
    probePassed: true,
    optedOut: false,
    newRecording,
    preparationRevision: 0,
    preparation: null,
    initializing: null,
    diagnostics: { record: vi.fn() },
    wake: vi.fn(),
    adoptRoomQuality: vi.fn(),
  });
  Object.assign(studio.room, {
    send,
    clock: { serverToLocal: (stamp: number) => stamp },
  });
  const message = (value: ServerMessage) =>
    (
      studio as unknown as { message(message: ServerMessage): Promise<void> }
    ).message(value);
  const prepare = async () => {
    studio.room.state!.take = take;
    await message({ type: "record.prepare", take });
  };
  const authorize = async (participants: string[]) => {
    const active: RoomTake = {
      ...take,
      phase: "recording",
      participants,
      ready: participants,
      startAt: performance.now() + 100,
    };
    studio.room.state!.take = active;
    await message({ type: "record.start", take: active });
    return active;
  };
  return {
    studio,
    own,
    other,
    take,
    session,
    send,
    prepare,
    authorize,
    message,
    newRecording,
  };
}

it("keeps a late joining participant out of both preparation and recording", async () => {
  vi.useFakeTimers();
  const f = await groupStart();
  f.take.participants = [f.other];
  await f.prepare();
  await f.authorize([f.other]);
  await vi.advanceTimersByTimeAsync(200);
  expect(f.newRecording).not.toHaveBeenCalled();
  expect(f.send).not.toHaveBeenCalled();
});

it("starts the same prepared writer once when another participant is excluded", async () => {
  vi.useFakeTimers();
  const f = await groupStart();
  await f.prepare();
  const active = await f.authorize([f.own]);
  await f.message({ type: "record.start", take: active });
  await vi.advanceTimersByTimeAsync(200);
  expect(f.newRecording).toHaveBeenCalledOnce();
  expect(f.session.prepare).toHaveBeenCalledOnce();
  expect(f.session.start).toHaveBeenCalledExactlyOnceWith(active.startAt);
  expect(f.send).toHaveBeenCalledWith({
    type: "record.status",
    status: f.session.status,
  });
});

it("releases a prepared group writer when a suspended timer wakes too late", async () => {
  vi.useFakeTimers();
  const f = await groupStart();
  await f.prepare();
  const timer = vi.spyOn(globalThis, "setTimeout");
  const active = await f.authorize([f.own]);
  const index = timer.mock.calls.findIndex(([, delay]) => delay === 100);
  expect(index).toBeGreaterThanOrEqual(0);
  const callback = timer.mock.calls[index][0] as () => void;
  clearTimeout(timer.mock.results[index].value);
  await vi.advanceTimersByTimeAsync(5100);
  expect(performance.now() - active.startAt!).toBeGreaterThanOrEqual(5000);
  callback();
  await vi.advanceTimersByTimeAsync(0);
  expect(f.session.start).not.toHaveBeenCalled();
  expect(f.session.stop).toHaveBeenCalledOnce();
  expect(f.send).toHaveBeenCalledWith({
    type: "record.status",
    status: { recordingId: f.take.id, state: "failed", sources: [] },
  });
});

it("rechecks the group deadline after awaiting recorder preparation", async () => {
  vi.useFakeTimers();
  const { studio } = await groupStart();
  const session = new RecordingSession(
    studio.store!,
    new EventTarget() as never,
    {} as never,
    [],
    crypto.randomUUID(),
    crypto.randomUUID(),
    "Gast",
    studio.quality,
  );
  const prepare = Promise.withResolvers<void>();
  const activate = vi.fn();
  Object.assign(session, {
    prepare: () => prepare.promise,
    runners: [{ activate }],
  });
  const stop = vi.spyOn(session, "stop").mockResolvedValue();
  const started = session.start(performance.now());
  const result = expect(started).rejects.toThrow(
    "Gemeinsamer Aufnahmestart verpasst.",
  );
  await vi.advanceTimersByTimeAsync(251);
  prepare.resolve();
  await result;
  expect(activate).not.toHaveBeenCalled();
  expect(stop).toHaveBeenCalledOnce();
});

it("keeps the Web output choice made while an older device inventory was pending", async () => {
  const { studio } = await groupStart();
  class Player {
    sink = "";
    async setSinkId(id: string) {
      this.sink = id;
    }
  }
  vi.stubGlobal("HTMLMediaElement", Player);
  const output = new PlaybackOutput(() => {});
  const player = new Player();
  await output.attach(player as unknown as HTMLMediaElement).ready;
  const old = {
    kind: "audiooutput",
    deviceId: "A",
    label: "Kopfhörer A",
  } as MediaDeviceInfo;
  const next = {
    kind: "audiooutput",
    deviceId: "B",
    label: "Kopfhörer B",
  } as MediaDeviceInfo;
  await output.select(old);
  const devices = Promise.withResolvers<MediaDeviceInfo[]>();
  Object.assign(studio, {
    output,
    capture: { devices: () => devices.promise },
  });
  const refresh = studio.devicesRefresh(true);
  await output.select(next);
  devices.resolve([old]);
  await refresh;
  const newcomer = new Player();
  await output.attach(newcomer as unknown as HTMLMediaElement).ready;
  expect([player.sink, newcomer.sink]).toEqual(["B", "B"]);
  await output.checkInventory([old]);
  expect([player.sink, newcomer.sink]).toEqual(["", ""]);
});

it("reports camera presence in host diagnostics without a hardware label", async () => {
  const f = await groupStart();
  const peers = f.studio.room.state!.peers;
  const self = peers.find((peer) => peer.id === f.own)!;
  self.role = "guest";
  peers.push({ ...self, id: f.other, name: "Host", role: "host" });
  const capture = Object.create(CaptureManager.prototype);
  Object.assign(capture, {
    sources: ["A", "B"].map((id) => ({
      id,
      kind: "video",
      label: `Kamera ${id}`,
      track: { readyState: "live", id },
    })),
    selectedCamera: "B",
  });
  Object.assign(f.studio, {
    capture,
    mesh: { remotes: new Map() },
    output: {},
    lastPeerDiagnostics: -Infinity,
  });
  Object.assign(f.studio.room, {
    connected: true,
    diagnosticsSupported: true,
    clock: { recentRoundTripMs: () => 1 },
  });
  (
    f.studio as unknown as { sendPeerDiagnostics(): void }
  ).sendPeerDiagnostics();
  expect(f.send).toHaveBeenCalledWith(
    expect.objectContaining({
      type: "diag",
      diag: expect.objectContaining({ camera: "Kamera" }),
    }),
  );
});

it.each(["stop", "withdrawal"])(
  "releases an admitted writer after %s before the start timer",
  async (reason) => {
    vi.useFakeTimers();
    const f = await groupStart();
    await f.prepare();
    await f.authorize([f.own]);
    if (reason === "stop") {
      await f.message({
        type: "record.stop",
        recordingId: f.take.id,
        commandId: crypto.randomUUID(),
      });
    } else {
      f.studio.arm(false);
    }
    await vi.advanceTimersByTimeAsync(200);
    expect(f.session.start).not.toHaveBeenCalled();
    expect(f.session.stop).toHaveBeenCalledOnce();
    expect(f.send).toHaveBeenCalledWith({
      type: "record.status",
      status: { recordingId: f.take.id, state: "failed", sources: [] },
    });
  },
);

it("keeps the host's unsent stop command for the same take after reconnecting", async () => {
  const f = await groupStart();
  await f.authorize([f.other]);
  const state = f.studio.room.state!;
  Object.assign(f.studio, {
    recordManifest: vi.fn(),
    refreshSync: vi.fn(async () => {}),
  });
  f.send.mockReturnValueOnce(false);
  await f.studio.record();
  expect(f.studio.notice).toContain("beim Wiederverbinden");
  const requested = f.send.mock.calls.at(0);
  await f.message({
    type: "welcome",
    state,
    participantId: f.own,
    iceServers: [],
    serverEpoch: "test",
  });
  expect(f.send.mock.calls.at(1)).toEqual(requested);
  state.take = { ...state.take!, phase: "stopping" };
  await f.message({ type: "room.state", state });
  expect(f.studio.notice).toContain("bestätigt");
});

it("retries a marker after a failed write and deduplicates a committed marker", async () => {
  const f = await groupStart();
  const active = await f.authorize([f.other]);
  active.markers = [
    { id: crypto.randomUUID(), kind: "B", seconds: 2, by: f.other },
  ];
  const marker = vi.fn().mockResolvedValueOnce(false).mockResolvedValue(true);
  Object.assign(f.studio, {
    storedMarkers: new WeakMap(),
    recording: { meta: f.session.meta, marker },
  });
  const persist = () =>
    (
      f.studio as unknown as { storeMarkers(take: RoomTake): void }
    ).storeMarkers(active);

  persist();
  persist();
  expect(marker).toHaveBeenCalledOnce();
  await Promise.resolve();
  persist();
  await Promise.resolve();
  persist();
  expect(marker).toHaveBeenCalledTimes(2);
  expect(marker).toHaveBeenLastCalledWith(active.markers[0]);
});

it("retries an in-flight marker with the same identity and time during group stop", async () => {
  const f = await groupStart();
  const active = await f.authorize([f.own]);
  active.markers = [
    { id: crypto.randomUUID(), kind: "B", seconds: 2, by: f.other },
  ];
  const pendingWrite = Promise.withResolvers<void>();
  const store = f.studio.store!;
  const event = vi
    .spyOn(store, "event")
    .mockReturnValueOnce(pendingWrite.promise)
    .mockResolvedValue(undefined);
  const finish = vi.spyOn(store, "finish").mockResolvedValue(undefined);
  const writer = new RecordingSession(
    store,
    new EventTarget() as never,
    {} as never,
    [],
    active.id,
    f.own,
    "Gast",
    f.studio.quality,
  );
  Object.assign(writer, {
    active: true,
    timelineStartMs: 500,
    timing: { startMs: 500, stopMs: 500 },
  });
  Object.assign(f.studio, {
    recording: writer,
    storedMarkers: new WeakMap(),
    scan: async () => {},
  });
  (f.studio as unknown as { storeMarkers(take: RoomTake): void }).storeMarkers(
    active,
  );
  f.studio.room.state!.take = { ...active, phase: "stopping" };
  const stopping = f.studio.stopLocal();
  await vi.waitFor(() => expect(writer.status.state).toBe("finalizing"));
  expect(finish).not.toHaveBeenCalled();
  pendingWrite.reject(new Error("Transient marker write failure"));
  await stopping;
  expect(event).toHaveBeenCalledTimes(2);
  expect(event.mock.calls[0]).toEqual(event.mock.calls[1]);
  expect(event.mock.calls[1][1]).toMatchObject({
    markerId: active.markers[0].id,
    seconds: 2,
    localMs: 2500,
  });
  expect(finish).toHaveBeenCalledWith(
    writer.meta,
    expect.objectContaining({ issues: [] }),
  );
});

it("starts the initial check after old originals are manually deleted, preserving their missing state", async () => {
  const f = await deletedOriginals();
  expect(f.studio.uploadPending).toBe(true);
  expect(f.studio.sessions[0].participants.find((p) => !p.self)?.state).toBe(
    "waiting",
  );
  expect(
    f.studio.sessions[0].participants.find((p) => !p.self)?.detail,
  ).toContain("Originale fehlen");
  expect(f.studio.canRetryProbe).toBe(true);
  await f.maintain();
  expect(f.probe).toHaveBeenCalledOnce();
  expect(f.studio.uploadPending).toBe(true);
  expect(f.studio.syncDialog).toBe(true);
  expect(await f.store.sessions()).toEqual([f.manifest]);
  expect(await f.store.list()).toEqual([]);
  f.studio.probePassed = true;
  f.studio.armed = true;
  expect(f.studio.startBlocked).toBe("");
});

it.each([
  "offering",
  "offered",
  "transferring",
  "paused",
  "verifying",
] as const)(
  "keeps the check out of a real %s transfer and shows its reason",
  async (state) => {
    const f = await deletedOriginals();
    f.studio.transfer.transfers.set("active", { state } as Transfer);
    expect(f.studio.canRetryProbe).toBe(false);
    expect(f.studio.readinessReason).toContain("Übertragung");
    await f.maintain();
    expect(f.probe).not.toHaveBeenCalled();
    f.studio.transfer.transfers.delete("active");
    await f.maintain();
    expect(f.probe).toHaveBeenCalledOnce();
  },
);

it("waits for a held native file operation and resumes after its actual completion", async () => {
  const f = await deletedOriginals();
  let release!: () => void;
  let started!: () => void;
  const began = new Promise<void>((resolve) => {
    started = resolve;
  });
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  const operation = backgroundStorage(
    [f.store.root],
    "Held file operation",
    async () => {
      started();
      await gate;
    },
  );
  await began;
  try {
    expect(f.studio.canRetryProbe).toBe(false);
    await f.maintain();
    expect(f.probe).not.toHaveBeenCalled();
  } finally {
    release();
    await operation;
  }
  await f.maintain();
  expect(f.probe).toHaveBeenCalledOnce();
});

it.each(["archiveWriting", "exportPending"])(
  "shows the active archive work in %s",
  async (field) => {
    const f = await deletedOriginals();
    Object.assign(f.studio, { [field]: true });
    expect(f.studio.canRetryProbe).toBe(false);
    expect(f.studio.readinessReason).toContain("Archiv");
  },
);

it("keeps archive errors visible without starving an unrelated device check", async () => {
  const f = await deletedOriginals();
  f.studio.archiveError = "Eine alte Originaldatei fehlt.";
  expect(f.studio.canRetryProbe).toBe(true);
  await f.maintain();
  expect(f.probe).toHaveBeenCalledOnce();
  expect(f.studio.archiveError).toBe("Eine alte Originaldatei fehlt.");
  expect(f.studio.uploadPending).toBe(true);
});

it.each(["waiting", "error"] as const)(
  "does not confuse a %s backlog with active transfer I/O",
  async (state) => {
    const f = await deletedOriginals();
    Object.assign(f.studio.sync, {
      items: [{ state }],
      status: { pending: 1, bytes: 0, total: 20, state },
    });
    expect(f.studio.canRetryProbe).toBe(true);
    await f.maintain();
    expect(f.probe).toHaveBeenCalledOnce();
    expect(f.studio.preparationStatus()).toMatchObject({
      pendingOriginals: true,
      archiveWork: "",
    });
  },
);

it("does not overlap an uploading item even before its transfer is registered", async () => {
  const f = await deletedOriginals();
  Object.assign(f.studio.sync, { items: [{ state: "uploading" }] });
  expect(f.studio.canRetryProbe).toBe(false);
  await f.maintain();
  expect(f.probe).not.toHaveBeenCalled();
});

it("names the awaited maintenance step in the UI and downloaded preparation state", async () => {
  const f = await deletedOriginals();
  vi.useFakeTimers();
  let release!: () => void;
  let started!: () => void;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  const began = new Promise<void>((resolve) => {
    started = resolve;
  });
  vi.mocked(f.studio.sync.tick).mockImplementation(async () => {
    started();
    await gate;
  });
  const operation = f.maintain();
  await began;
  try {
    await vi.advanceTimersByTimeAsync(4000);
    vi.mocked(f.studio.changed).mockClear();
    await f.maintain();
    expect(f.studio.changed).toHaveBeenCalledOnce();
    expect(f.studio.sync.tick).toHaveBeenCalledOnce();
    expect(f.studio.readinessReason).toContain(
      "Ausstehende Übertragungen abgleichen",
    );
    expect(f.studio.preparationStatus()).toMatchObject({
      pendingOriginals: true,
      maintenance: {
        stage: "Ausstehende Übertragungen abgleichen",
        elapsedMs: 4000,
      },
    });
    expect(f.probe).not.toHaveBeenCalled();
  } finally {
    release();
    await operation;
  }
  expect(f.probe).toHaveBeenCalledOnce();
  expect(f.studio.preparationStatus().maintenance).toBeNull();
});
