import { describe, expect, it, vi } from "vitest";
import {
  interruptedActiveTake,
  lostCoordinatedTake,
  reconnectedRecordingStatus,
  unreportedAdmittedTake,
} from "../apps/client/src/room/recovery.js";
import {
  LocalStore,
  UnfinishedRecordingUnavailableError,
} from "../apps/client/src/storage/store.js";
import type {
  RecordingMeta,
  RecordingStatus,
  RoomState,
} from "../packages/protocol/src/index.js";
import { MemoryDirectory } from "./helpers/memory-files.js";
import recordingCases from "../packages/protocol/fixtures/recording-lifecycle-v1.json";

const active: RecordingStatus = {
  recordingId: crypto.randomUUID(),
  state: "recording",
  sources: [
    {
      trackId: crypto.randomUUID(),
      label: "Camera",
      kind: "video",
      state: "recording",
      savedSeconds: 4,
      capturedSeconds: 5,
      bytes: 1024,
      segments: 2,
    },
  ],
};
describe("recording status after reconnect", () => {
  it.each(recordingCases.admission)(
    "identifies admission without a first report in $phase",
    (example) => {
      const self = crypto.randomUUID();
      const take = {
        id: active.recordingId,
        commandId: crypto.randomUUID(),
        phase: example.phase as "recording" | "stopping",
        participants: [self],
        ready: example.ready ? [self] : [],
        startAt: 123,
      };
      const room: RoomState = {
        roomId: crypto.randomUUID(),
        take,
        peers: [
          {
            id: self,
            name: "Gast",
            connected: true,
            role: "guest",
            ready: false,
            media: {
              micMuted: false,
              camMuted: false,
              sharing: false,
              livePaused: false,
            },
            recording: example.previous
              ? {
                  ...active,
                  state: example.previous as RecordingStatus["state"],
                }
              : null,
          },
        ],
      };
      expect(Boolean(unreportedAdmittedTake(room, self))).toBe(
        example.unreported,
      );
    },
  );
  it("offers continuation only for an acknowledged participant with a live status for this take", () => {
    const self = crypto.randomUUID();
    const take = {
      id: active.recordingId,
      commandId: crypto.randomUUID(),
      createdAt: new Date().toISOString(),
      phase: "recording" as const,
      participants: [self],
      ready: [self],
      startAt: 123,
    };
    const state: RoomState = {
      roomId: crypto.randomUUID(),
      take,
      peers: [
        {
          id: self,
          name: "Gast",
          role: "guest",
          connected: true,
          media: { micMuted: false, camMuted: false, sharing: false },
          ready: false,
          recording: active,
        },
      ],
    };
    expect(interruptedActiveTake(state, self)).toBe(take);
    expect(interruptedActiveTake(state, crypto.randomUUID())).toBeNull();
    expect(
      interruptedActiveTake(
        { ...state, take: { ...take, phase: "stopping", stopAt: 456 } },
        self,
      ),
    ).toBeNull();
    expect(
      interruptedActiveTake({ ...state, take: { ...take, ready: [] } }, self),
    ).toBeNull();
    state.peers[0].recording = { ...active, state: "finalizing" };
    expect(interruptedActiveTake(state, self)).toBeNull();
    state.peers[0].recording = { ...active, recordingId: crypto.randomUUID() };
    expect(interruptedActiveTake(state, self)).toBeNull();
    expect(unreportedAdmittedTake(state, self)).toBe(take);
    expect(
      unreportedAdmittedTake({ ...state, take: { ...take, ready: [] } }, self),
    ).toBeNull();
    state.peers[0].recording = { ...active, state: "failed" };
    expect(unreportedAdmittedTake(state, self)).toBeNull();
  });
  it("finalizes an orphaned room take after coordinator state loss, without affecting solo capture or an ordinary reconnect", () => {
    const roomId = crypto.randomUUID(),
      recordingId = crypto.randomUUID();
    const local = { roomId, recordingId };
    const room = { roomId, take: null };
    expect(lostCoordinatedTake(local, room)).toBe(true);
    expect(lostCoordinatedTake(undefined, room)).toBe(false);
    expect(lostCoordinatedTake({ recordingId }, room)).toBe(false);
    expect(
      lostCoordinatedTake({ ...local, roomId: crypto.randomUUID() }, room),
    ).toBe(false);
    expect(
      lostCoordinatedTake(local, {
        roomId,
        take: { id: recordingId } as never,
      }),
    ).toBe(false);
  });
  it("preserves a running local recorder through a signaling outage", () => {
    expect(
      reconnectedRecordingStatus(active, { ...active, state: "partial" }),
    ).toBe(active);
  });
  it("preserves a finalized local recording while reconnecting for transfer", () => {
    const saved = { ...active, state: "saved" as const };
    expect(reconnectedRecordingStatus(saved, active)).toBe(saved);
  });
  it.each(["recording", "finalizing"] as const)(
    "marks a %s report with no local recorder as interrupted",
    (state) => {
      const result = reconnectedRecordingStatus(undefined, {
        ...active,
        state,
      });
      expect(result).toMatchObject({
        recordingId: active.recordingId,
        state: "partial",
        sources: [],
      });
      expect(active.state).toBe("recording");
      expect(active.sources[0].state).toBe("recording");
    },
  );
  it("does not reuse per-source reports or replace an already finalized take", () => {
    const failure = {
      ...active.sources[0],
      state: "failed" as const,
      error: "Device ended",
    };
    expect(
      reconnectedRecordingStatus(undefined, { ...active, sources: [failure] })!
        .sources,
    ).toEqual([]);
    expect(
      reconnectedRecordingStatus(undefined, { ...active, state: "saved" }),
    ).toBeNull();
    expect(reconnectedRecordingStatus(undefined, undefined)).toBeNull();
  });
});

it("extends only the authenticated room's unfinished originals and refuses stale writers after completion", async () => {
  const store = new LocalStore(
    new MemoryDirectory() as unknown as FileSystemDirectoryHandle,
  );
  const recordedAt = new Date().toISOString();
  const original: RecordingMeta = {
    formatVersion: 1,
    recordingId: crypto.randomUUID(),
    participantId: crypto.randomUUID(),
    participantName: "Synthetic",
    createdAt: recordedAt,
    sessionStartedAt: recordedAt,
    roomId: crypto.randomUUID(),
    purpose: "recording",
    appVersion: "test",
    trackIds: [crypto.randomUUID()],
  };
  await store.initialize(original);
  await expect(
    store.unfinishedRecording({ ...original, roomId: crypto.randomUUID() }),
  ).rejects.toThrow();
  await expect(
    store.unfinishedRecording({ ...original, sessionStartedAt: undefined }),
  ).rejects.toThrow();
  const previous = await store.unfinishedRecording(original);
  const directory = await store.participant(
    original.recordingId,
    original.participantId,
  );
  const openFile = directory.getFileHandle.bind(directory);
  const temporary = new DOMException(
    "Temporary metadata I/O error",
    "InvalidStateError",
  );
  const lookup = vi
    .spyOn(directory, "getFileHandle")
    .mockImplementation((name, options) =>
      name === "completion.json"
        ? Promise.reject(temporary)
        : openFile(name, options),
    );
  try {
    await expect(store.unfinishedRecording(original)).rejects.toBe(temporary);
  } finally {
    lookup.mockRestore();
  }
  const fresh = [crypto.randomUUID(), crypto.randomUUID()];
  await expect(
    store.reviseRecording(previous, { add: [fresh[0], fresh[0]] }),
  ).rejects.toThrow();
  const continued = await store.reviseRecording(previous, { add: fresh });
  expect(continued.trackIds).toEqual([...original.trackIds, ...fresh]);
  expect(await store.reviseRecording(previous, { add: fresh })).toEqual(
    continued,
  );
  await expect(
    store.restoreUnstartedExtension(previous, [fresh[0]]),
  ).rejects.toThrow();
  expect(await store.restoreUnstartedExtension(previous, fresh)).toEqual(
    previous,
  );
  expect(await store.restoreUnstartedExtension(previous, fresh)).toEqual(
    previous,
  );
  expect(await store.unfinishedRecording(original)).toEqual(previous);
  expect(await store.reviseRecording(previous, { add: fresh })).toEqual(
    continued,
  );
  await store.finish(continued, {
    formatVersion: 1,
    recordingId: continued.recordingId,
    participantId: continued.participantId,
    finishedAt: recordedAt,
    sources: [],
  });
  await expect(store.unfinishedRecording(original)).rejects.toBeInstanceOf(
    UnfinishedRecordingUnavailableError,
  );
  await expect(
    store.reviseRecording(previous, { add: fresh }),
  ).rejects.toThrow();
  await expect(
    store.restoreUnstartedExtension(previous, fresh),
  ).rejects.toThrow();
});
