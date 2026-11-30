import { afterEach, describe, expect, it, vi } from "vitest";
import {
  LocalStore,
  directory,
  sha256,
  writeJson,
} from "../apps/client/src/storage/store.js";
import { MemoryDirectory } from "./helpers/memory-files.js";
import {
  backgroundStorage,
  storageBusy,
} from "../apps/client/src/storage/activity.js";
import type {
  RecordingMeta,
  TrackMeta,
} from "../packages/protocol/src/index.js";

afterEach(() => vi.unstubAllGlobals());
const fileName = "000000_000000000000us.wav";
const receiptName = "000000_000000000000us.segment.json";
const intentName = "000000_000000000000us.pending.json";
const info = {
  fileName,
  sequence: 0,
  mediaStartUs: 0,
  mediaDurationUs: 1_000_000,
  sampleStart: 0,
  sampleCount: 48_000,
};
async function fixture() {
  const root = new MemoryDirectory(),
    handle = root as unknown as FileSystemDirectoryHandle;
  const store = new LocalStore(handle),
    trackId = crypto.randomUUID();
  const recording: RecordingMeta = {
    formatVersion: 1,
    recordingId: crypto.randomUUID(),
    participantId: crypto.randomUUID(),
    participantName: "Synthetic",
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
    sampleRate: 48_000,
    channels: 1,
    localStartMs: 0,
    settings: {},
    clock: {
      id: crypto.randomUUID(),
      epoch: "test",
      localMs: 0,
      offsetMs: 0,
      drift: 1,
      uncertaintyMs: 1,
      samples: 1,
    },
  };
  await store.initialize(recording);
  await store.initializeTrack(recording, track);
  const dir = (await directory(
    await store.participant(recording.recordingId, recording.participantId),
    ["tracks", track.trackId, track.epochId],
  )) as unknown as MemoryDirectory;
  const bytes = new Uint8Array([1, 2, 3, 4]).buffer;
  const scan = () =>
    new LocalStore(handle).scan(recording.recordingId, recording.participantId);
  const commit = () => store.commit(recording, track, info, bytes);
  const inventory = async () =>
    Promise.all(
      [...dir.entries.values()].map(async (f) => ({
        name: f.name,
        bytes:
          f.kind === "file"
            ? [
                ...new Uint8Array(
                  await (
                    await dir.getFileHandle(f.name)
                  )
                    .getFile()
                    .then((f) => f.arrayBuffer()),
                ),
              ]
            : [],
      })),
    );
  return {
    root,
    handle,
    store,
    recording,
    track,
    dir,
    bytes,
    scan,
    commit,
    inventory,
  };
}

describe("segment write-boundary recovery", () => {
  it.each(["NotAllowedError", "QuotaExceededError"])(
    "retains an interrupted repair after %s at receipt close and retries from the same verified media",
    async (name) => {
      const f = await fixture();
      const expected = await f.commit();
      const receipt = await f.dir.getFileHandle(receiptName);
      receipt.bytes = new Uint8Array();
      const before = await f.inventory();
      const create = receipt.createWritable.bind(receipt);
      receipt.createWritable = async () => {
        const stream = await create();
        stream.close = async () => {
          throw new DOMException("Repair receipt close failed", name);
        };
        return stream;
      };
      const failed = await f.scan();
      expect(failed.segments).toEqual([]);
      expect(failed.complete).toBe(false);
      expect(failed.issues.join(" ")).toContain(name);
      expect(await f.inventory()).toEqual(before);
      receipt.createWritable = create;
      expect((await f.scan()).segments).toEqual([expected]);
      const repaired = await f.inventory();
      expect((await f.scan()).segments).toEqual([expected]);
      expect(await f.inventory()).toEqual(repaired);
    },
  );
  it("rechecks a receipt whose native close succeeded before its caller reported a failure", async () => {
    const f = await fixture();
    const expected = await f.commit();
    const receipt = await f.dir.getFileHandle(receiptName);
    receipt.bytes = new Uint8Array();
    const create = receipt.createWritable.bind(receipt);
    let closes = 0;
    receipt.createWritable = async () => {
      const stream = await create(),
        close = stream.close.bind(stream);
      stream.close = async () => {
        await close();
        closes++;
        throw new DOMException(
          "Close acknowledgement lost",
          "NotReadableError",
        );
      };
      return stream;
    };
    const first = await f.scan();
    expect(first.complete).toBe(false);
    expect(closes).toBe(1);
    expect(receipt.bytes.byteLength).toBeGreaterThan(0);
    const saved = await f.inventory();
    expect((await f.scan()).segments).toEqual([expected]);
    expect(closes).toBe(1);
    expect(await f.inventory()).toEqual(saved);
  });
  it("keeps a cancelled repair busy until the actual pending receipt close settles, then resumes without rewriting media", async () => {
    const f = await fixture();
    const expected = await f.commit();
    const receipt = await f.dir.getFileHandle(receiptName);
    receipt.bytes = new Uint8Array();
    const mediaBefore = new Uint8Array(
      await (
        await (await f.dir.getFileHandle(fileName)).getFile()
      ).arrayBuffer(),
    );
    const intentBefore = new Uint8Array(
      await (
        await (await f.dir.getFileHandle(intentName)).getFile()
      ).arrayBuffer(),
    );
    let release!: () => void,
      entered!: () => void,
      cancel!: () => void,
      closes = 0;
    const held = new Promise<void>((resolve) => {
        release = resolve;
      }),
      atClose = new Promise<void>((resolve) => {
        entered = resolve;
      });
    const create = receipt.createWritable.bind(receipt);
    receipt.createWritable = async () => {
      const stream = await create(),
        close = stream.close.bind(stream);
      stream.close = async () => {
        closes++;
        entered();
        await held;
        await close();
      };
      return stream;
    };
    const cancelled = new DOMException("Repair cancelled", "AbortError");
    const work = backgroundStorage([f.handle], "Repair", async (activity) => {
      cancel = () => activity.abort(cancelled);
      return f.store
        .withActivity(activity)
        .scan(f.recording.recordingId, f.recording.participantId);
    }).catch((error: unknown) => error);
    await atClose;
    cancel();
    expect(await work).toBe(cancelled);
    expect(storageBusy(f.handle)).toBe(true);
    expect(receipt.bytes).toHaveLength(0);
    const retry = vi.fn();
    await expect(
      backgroundStorage([f.handle], "Premature retry", retry),
    ).rejects.toBe(cancelled);
    expect(retry).not.toHaveBeenCalled();
    release();
    await vi.waitFor(() => expect(storageBusy(f.handle)).toBe(false));
    const recovered = await backgroundStorage(
      [f.handle],
      "Resume",
      (activity) =>
        f.store
          .withActivity(activity)
          .scan(f.recording.recordingId, f.recording.participantId),
    );
    expect(recovered.segments).toEqual([expected]);
    expect(recovered.complete).toBe(false);
    expect(closes).toBe(1);
    expect(
      new Uint8Array(
        await (
          await (await f.dir.getFileHandle(fileName)).getFile()
        ).arrayBuffer(),
      ),
    ).toEqual(mediaBefore);
    expect(
      new Uint8Array(
        await (
          await (await f.dir.getFileHandle(intentName)).getFile()
        ).arrayBuffer(),
      ),
    ).toEqual(intentBefore);
  });
  it("recovers closed media after receipt close failed, then preserves every byte on repeated scans and commits", async () => {
    const f = await fixture();
    f.dir.failCloseFor = ".segment.json";
    await expect(f.commit()).rejects.toThrow("Disk failure");
    const beforeMedia = await (await f.dir.getFileHandle(fileName)).getFile();
    expect(beforeMedia.size).toBe(4);
    expect(
      (await (await f.dir.getFileHandle(receiptName)).getFile()).size,
    ).toBe(0);
    f.dir.failCloseFor = "";
    const first = await f.scan();
    expect(first.segments).toHaveLength(1);
    expect(first.segments[0].sha256).toBe(await sha256(f.bytes));
    expect(first.complete).toBe(false);
    expect(first.coverageVerified).toBeUndefined();
    expect(first.issues).toEqual([
      "Kein gültiger Aufnahmeabschluss: gesicherter Teilbestand.",
    ]);
    const after = await f.inventory();
    expect(await f.scan()).toEqual(first);
    await f.commit();
    expect(await f.inventory()).toEqual(after);
    expect(f.dir.entries.has(intentName)).toBe(true);
  });
  it("never confirms a journal or empty media placeholder left before media close", async () => {
    const f = await fixture();
    f.dir.failCloseFor = ".wav";
    await expect(f.commit()).rejects.toThrow("Disk failure");
    f.dir.failCloseFor = "";
    const before = await f.inventory(),
      found = await f.scan();
    expect(found.segments).toEqual([]);
    expect(found.complete).toBe(false);
    expect(found.issues.join(" ")).toContain("Prüfsumme oder Dateigröße");
    expect(await f.inventory()).toEqual(before);
  });
  it.each(["missing", "truncated", "changed", "legacy"])(
    "preserves %s media without inventing a receipt",
    async (mode) => {
      const f = await fixture();
      await f.commit();
      f.dir.entries.delete(receiptName);
      if (mode === "missing") f.dir.entries.delete(fileName);
      if (mode === "truncated")
        (await f.dir.getFileHandle(fileName)).bytes = new Uint8Array([1]);
      if (mode === "changed")
        (await f.dir.getFileHandle(fileName)).bytes = new Uint8Array([
          9, 2, 3, 4,
        ]);
      if (mode === "legacy") f.dir.entries.delete(intentName);
      const before = await f.inventory(),
        found = await f.scan();
      expect(found.segments).toEqual([]);
      expect(found.complete).toBe(false);
      expect(await f.inventory()).toEqual(before);
      expect(f.dir.entries.has(receiptName)).toBe(false);
    },
  );
  it.each([
    "recordingId",
    "participantId",
    "trackId",
    "epochId",
    "clockMappingId",
    "sequence",
    "mediaStartUs",
    "fileName",
  ])("rejects a journal with mismatched %s", async (field) => {
    const f = await fixture();
    const receipt = await f.commit();
    f.dir.entries.delete(receiptName);
    const bad = {
      ...receipt,
      [field]:
        field === "sequence" || field === "mediaStartUs"
          ? 1
          : field === "fileName"
            ? "000000_000000000000us.mp4"
            : crypto.randomUUID(),
    };
    (await f.dir.getFileHandle(intentName)).bytes = new TextEncoder().encode(
      JSON.stringify(bad),
    );
    const before = await f.inventory(),
      found = await f.scan();
    expect(found.segments).toEqual([]);
    expect(await f.inventory()).toEqual(before);
  });
  it("preserves a conflicting non-empty receipt and ignores a broken journal beside a valid receipt", async () => {
    const f = await fixture();
    await f.commit();
    (await f.dir.getFileHandle(intentName)).bytes = new TextEncoder().encode(
      "broken",
    );
    const before = await f.inventory();
    expect((await f.scan()).segments).toHaveLength(1);
    expect(await f.inventory()).toEqual(before);
    (await f.dir.getFileHandle(receiptName)).bytes = new TextEncoder().encode(
      "conflicting",
    );
    const conflict = await f.inventory();
    expect((await f.scan()).segments).toEqual([]);
    expect(await f.inventory()).toEqual(conflict);
  });
  it("skips an in-flight transaction without blocking and recovers after the actual writer releases it", async () => {
    const f = await fixture();
    await f.commit();
    f.dir.entries.delete(receiptName);
    let held = true;
    vi.stubGlobal("navigator", {
      locks: {
        request: async (
          name: string,
          options: { ifAvailable?: boolean },
          fn: (lock: unknown) => unknown,
        ) => {
          if (
            name.startsWith("localtake-segment-") &&
            options.ifAvailable &&
            held
          )
            return fn(null);
          return fn({ name });
        },
      },
    });
    expect((await f.scan()).segments).toEqual([]);
    expect(f.dir.entries.has(receiptName)).toBe(false);
    held = false;
    expect((await f.scan()).segments).toHaveLength(1);
  });
  it("bounds journal reads before allocating contents and leaves oversized evidence untouched", async () => {
    const f = await fixture();
    await f.commit();
    f.dir.entries.delete(receiptName);
    const file = await f.dir.getFileHandle(intentName);
    file.bytes = new Uint8Array(64 * 1024 + 1);
    const get = file.getFile.bind(file),
      read = vi.fn();
    file.getFile = async () =>
      Object.assign(await get(), { arrayBuffer: read });
    expect((await f.scan()).segments).toEqual([]);
    expect(read).not.toHaveBeenCalled();
    expect(f.dir.entries.has(receiptName)).toBe(false);
  });
});
