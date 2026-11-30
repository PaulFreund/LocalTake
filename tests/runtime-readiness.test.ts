import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { StudioRuntime } from "../apps/client/src/core/runtime.js";
import { LocalStore } from "../apps/client/src/storage/store.js";
import { backgroundStorage } from "../apps/client/src/storage/activity.js";
import type {
  RoomState,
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
