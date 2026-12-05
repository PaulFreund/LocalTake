import { describe, expect, it } from "vitest";
import { LocalStore } from "../apps/client/src/storage/store.js";
import { MemoryDirectory } from "./helpers/memory-files.js";
import {
  clockObservationSchema,
  type ClockMapping,
  type RecordingMeta,
  type TrackMeta,
} from "../packages/protocol/src/index.js";

async function fixture(localStartMs = 0, legacyUnstartedEpoch = false) {
  const root = new MemoryDirectory();
  const handle = root as unknown as FileSystemDirectoryHandle;
  const store = new LocalStore(handle);
  const trackId = crypto.randomUUID();
  const recording: RecordingMeta = {
    formatVersion: 1,
    recordingId: crypto.randomUUID(),
    participantId: crypto.randomUUID(),
    participantName: "Synthetic clock",
    createdAt: new Date().toISOString(),
    appVersion: "test",
    trackIds: [trackId],
  };
  const track: TrackMeta = {
    formatVersion: 1,
    trackId,
    epochId: crypto.randomUUID(),
    kind: "audio",
    label: "Synthetic",
    codec: "pcm-f32",
    sampleRate: 48000,
    channels: 1,
    localStartMs: 0,
    settings: {},
    clock: {
      id: crypto.randomUUID(),
      epoch: "coordinator-a",
      localMs: 0,
      offsetMs: 500,
      drift: 1,
      uncertaintyMs: 1,
      samples: 3,
    },
  };
  const mapping: ClockMapping = {
    ...track.clock,
    id: crypto.randomUUID(),
    localMs: 20000,
  };
  await store.initialize(recording);
  await store.prepareTrack(recording, track);
  if (legacyUnstartedEpoch) {
    const base = await store.participant(
      recording.recordingId,
      recording.participantId,
    );
    const tracks = await base.getDirectoryHandle("tracks");
    const original = await tracks.getDirectoryHandle(trackId);
    await original.getDirectoryHandle(crypto.randomUUID(), { create: true });
  }
  await store.startTrack(recording, { ...track, localStartMs });
  return { root, handle, store, recording, track, mapping };
}

describe("bound periodic clock observations", () => {
  it("persists transferable bindings while retaining the original segment and worker start time", async () => {
    const f = await fixture(123, true);
    // The worker fills this arrival timestamp independently of the main copy.
    const segment = await f.store.commit(
      f.recording,
      f.track,
      {
        fileName: "000000_000000000000us.wav",
        sequence: 0,
        mediaStartUs: 0,
        mediaDurationUs: 1000000,
        sampleStart: 0,
        sampleCount: 48000,
      },
      new Uint8Array([1, 2, 3, 4]).buffer,
    );
    expect(
      await f.store.observeClock(f.recording, [f.track], f.mapping, 21000),
    ).toBe(1);
    const reopened = new LocalStore(f.handle);
    const auxiliary = await reopened.auxiliary(f.recording);
    const observation = auxiliary
      .map((a) => clockObservationSchema.safeParse(a.data))
      .find((a) => a.success);
    expect(observation?.data).toEqual({
      type: "clock-observation",
      formatVersion: 1,
      localMs: 21000,
      recordingId: f.recording.recordingId,
      participantId: f.recording.participantId,
      trackId: f.track.trackId,
      epochId: f.track.epochId,
      anchorClockId: f.track.clock.id,
      mappingId: f.mapping.id,
    });
    expect(
      auxiliary.find((a) => a.path === `clocks/${f.mapping.id}.json`)?.data,
    ).toEqual(f.mapping);
    const inventory = await reopened.scan(
      f.recording.recordingId,
      f.recording.participantId,
    );
    expect(inventory.segments).toEqual([segment]);
    expect(inventory.tracks[0]?.localStartMs).toBe(123);
    expect(inventory.segments[0]?.clockMappingId).toBe(f.track.clock.id);
    expect(inventory.segments[0]?.sha256).toBe(segment.sha256);
    expect(inventory.issues).toEqual([
      "Kein gültiger Aufnahmeabschluss: gesicherter Teilbestand.",
    ]);
  });
  it.each([
    { localMs: 5000 },
    { localMs: 21001 },
    { samples: 2 },
    { uncertaintyMs: 50.001 },
    { drift: 1.001001 },
    { epoch: "offline" },
    { epoch: "another-epoch" },
  ])(
    "does not publish stale, future, unqualified or changed-epoch evidence: %j",
    async (change) => {
      const f = await fixture();
      const before = (await f.store.auxiliary(f.recording)).map((a) => a.path);
      expect(
        await f.store.observeClock(
          f.recording,
          [f.track],
          { ...f.mapping, ...change },
          21000,
        ),
      ).toBe(0);
      expect((await f.store.auxiliary(f.recording)).map((a) => a.path)).toEqual(
        before,
      );
    },
  );
  it("rejects a changed anchor and missing epoch before publishing an auxiliary clock", async () => {
    const f = await fixture();
    const before = (await f.store.auxiliary(f.recording)).map((a) => a.path);
    await expect(
      f.store.observeClock(
        f.recording,
        [
          {
            ...f.track,
            clock: { ...f.track.clock, offsetMs: 501 },
          },
        ],
        f.mapping,
        21000,
      ),
    ).rejects.toThrow("Original");
    await expect(
      f.store.observeClock(
        f.recording,
        [
          {
            ...f.track,
            epochId: crypto.randomUUID(),
          },
        ],
        f.mapping,
        21000,
      ),
    ).rejects.toMatchObject({ name: "NotFoundError" });
    expect((await f.store.auxiliary(f.recording)).map((a) => a.path)).toEqual(
      before,
    );
  });
});
