import { afterEach, describe, expect, it, vi } from "vitest";
import { storageBusy } from "../apps/client/src/storage/activity.js";
import {
  TransferManager,
  fileEntrySchema,
} from "../apps/client/src/transfer/manager.js";
import {
  inventoryFingerprint,
  LocalStore,
  sha256,
} from "../apps/client/src/storage/store.js";
import { MemoryDirectory, MemoryFile } from "./helpers/memory-files.js";
import { encodeWav } from "../apps/client/src/recorder/wav.js";
import { AutomaticSync } from "../apps/client/src/transfer/sync.js";
import { exportSession } from "../apps/client/src/export/exporter.js";
import type { LiveMesh, Remote } from "../apps/client/src/live/mesh.js";
import type {
  RecordingMeta,
  TrackMeta,
} from "../packages/protocol/src/index.js";

// Crypto and disk acknowledgements can take longer on a busy development host.
const waitFor = (check: () => unknown) =>
  vi.waitFor(check, { timeout: 10_000 });
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

class Channel extends EventTarget {
  readyState = "open";
  bufferedAmount = 0;
  bufferedAmountLowThreshold = 0;
  sent = 0;
  peer!: Channel;
  constructor(readonly label: string) {
    super();
  }
  send(data: string | ArrayBuffer) {
    if (this.readyState !== "open") throw new Error("Closed");
    this.sent++;
    const copy = structuredClone(data);
    queueMicrotask(() =>
      this.peer.dispatchEvent(new MessageEvent("message", { data: copy })),
    );
  }
}
class Mesh extends EventTarget {
  remotes = new Map<string, Remote>();
}
async function fixture(ageDays = 0) {
  const senderId = crypto.randomUUID(),
    receiverId = crypto.randomUUID();
  const a = new Mesh(),
    b = new Mesh();
  let allowed = true;
  let admitted = true;
  const sender = new TransferManager(
      a as unknown as LiveMesh,
      () => allowed,
      () => 0,
      () => admitted,
    ),
    receiver = new TransferManager(
      b as unknown as LiveMesh,
      () => allowed,
      () => 0,
      () => admitted,
    );
  const ac = new Channel("localtake-control"),
    bc = new Channel("localtake-control"),
    af = new Channel("localtake-files"),
    bf = new Channel("localtake-files");
  ac.peer = bc;
  bc.peer = ac;
  af.peer = bf;
  bf.peer = af;
  const ar = {
    id: receiverId,
    pc: { sctp: { maxMessageSize: 16_384 } },
    control: ac,
    files: af,
  } as unknown as Remote;
  const br = {
    id: senderId,
    pc: { sctp: { maxMessageSize: 16_384 } },
    control: bc,
    files: bf,
  } as unknown as Remote;
  a.remotes.set(receiverId, ar);
  b.remotes.set(senderId, br);
  for (const [mesh, remote, channels] of [
    [a, ar, [ac, af]],
    [b, br, [bc, bf]],
  ] as const)
    for (const channel of channels)
      mesh.dispatchEvent(
        new CustomEvent("channel", { detail: { remote, channel } }),
      );
  const source = new LocalStore(
      new MemoryDirectory() as unknown as FileSystemDirectoryHandle,
    ),
    target = new LocalStore(
      new MemoryDirectory() as unknown as FileSystemDirectoryHandle,
    );
  const trackId = crypto.randomUUID();
  const recording: RecordingMeta = {
    formatVersion: 1,
    recordingId: crypto.randomUUID(),
    participantId: senderId,
    participantName: "Source",
    createdAt: new Date(Date.now() - ageDays * 24 * 60 * 60_000).toISOString(),
    appVersion: "test",
    trackIds: [trackId],
    roomId: crypto.randomUUID(),
  };
  const track: TrackMeta = {
    formatVersion: 1,
    trackId,
    epochId: crypto.randomUUID(),
    label: "Mic",
    kind: "audio",
    codec: "pcm-f32",
    sampleRate: 48_000,
    channels: 1,
    localStartMs: 10,
    clock: {
      id: crypto.randomUUID(),
      epoch: "test",
      localMs: 10,
      offsetMs: 0,
      drift: 1,
      uncertaintyMs: 2,
      samples: 1,
    },
    settings: {},
  };
  await source.initialize(recording);
  await source.initializeTrack(recording, track);
  await source.event(recording, { type: "mute", localMs: 42, muted: true });
  const audio = encodeWav(new Float32Array(96_000).fill(0.125), 48_000, 1);
  await source.commit(
    recording,
    track,
    {
      sequence: 0,
      fileName: "000000_000000000000us.wav",
      mediaStartUs: 0,
      mediaDurationUs: 2_000_000,
      sampleStart: 0,
      sampleCount: 96_000,
    },
    audio,
  );
  await source.finish(recording, {
    formatVersion: 1,
    recordingId: recording.recordingId,
    participantId: senderId,
    finishedAt: new Date().toISOString(),
    sources: [
      {
        trackId,
        label: "Mic",
        kind: "audio",
        state: "saved",
        savedSeconds: 2,
        capturedSeconds: 2,
        bytes: audio.byteLength,
        segments: 1,
      },
    ],
  });
  const inventory = await source.scan(recording.recordingId, senderId);
  async function offer() {
    await sender.offer(receiverId, inventory, source);
    const id = [...sender.transfers.keys()].at(-1)!;
    await waitFor(() =>
      expect(receiver.transfers.get(id)?.state).toBe("offered"),
    );
    return id;
  }
  return {
    sender,
    receiver,
    source,
    target,
    inventory,
    offer,
    af,
    bc,
    setAdmission: (value: boolean) => {
      admitted = value;
      sender.reconcileAdmission();
      receiver.reconcileAdmission();
    },
    senderId,
    receiverId,
    replaceChannels: () => {
      const old = [ac, bc, af, bf];
      const nextAC = new Channel("localtake-control"),
        nextBC = new Channel("localtake-control"),
        nextAF = new Channel("localtake-files"),
        nextBF = new Channel("localtake-files");
      nextAC.peer = nextBC;
      nextBC.peer = nextAC;
      nextAF.peer = nextBF;
      nextBF.peer = nextAF;
      const nextAR = {
          ...ar,
          control: nextAC,
          files: nextAF,
        } as unknown as Remote,
        nextBR = { ...br, control: nextBC, files: nextBF } as unknown as Remote;
      a.remotes.set(receiverId, nextAR);
      b.remotes.set(senderId, nextBR);
      for (const [mesh, remote, channels] of [
        [a, nextAR, [nextAC, nextAF]],
        [b, nextBR, [nextBC, nextBF]],
      ] as const)
        for (const channel of channels)
          mesh.dispatchEvent(
            new CustomEvent("channel", { detail: { remote, channel } }),
          );
      return { old, files: nextAF };
    },
    pause: () => {
      allowed = false;
    },
  };
}
describe("P2P file protocol", () => {
  it("keeps originals and requires a fresh offer after signaling admission expires", async () => {
    const f = await fixture();
    const id = await f.offer();
    f.setAdmission(false);
    await expect(f.receiver.accept(id, f.target)).rejects.toThrow();
    expect(f.sender.transfers.get(id)?.state).toBe("error");
    expect(f.af.sent).toBe(0);
    f.setAdmission(true);
    const retry = await f.offer();
    await f.receiver.accept(retry, f.target);
    await waitFor(() =>
      expect(f.sender.transfers.get(retry)?.state).toBe("done"),
    );
  });

  function changeStoredEvent(file: MemoryFile) {
    const event = new TextDecoder().decode(file.bytes);
    file.bytes = new TextEncoder().encode(
      event.replace(
        /("localMs":\s*)42/,
        (_match, field: string) => `${field}43`,
      ),
    );
  }

  it("keeps sender originals when storage changes an event file on commit", async () => {
    const f = await fixture();
    const id = await f.offer();
    const createWritable = MemoryFile.prototype.createWritable;
    const storage = vi.spyOn(MemoryFile.prototype, "createWritable");
    storage.mockImplementation(async function (this: MemoryFile) {
      const writer = await createWritable.call(this);
      if (this.parent.name === "events") {
        const close = writer.close.bind(writer);
        writer.close = async () => {
          await close();
          changeStoredEvent(this);
        };
      }
      return writer;
    });
    try {
      await f.receiver.accept(id, f.target);
      await waitFor(() =>
        expect(f.sender.transfers.get(id)?.state).toBe("error"),
      );
      expect(f.receiver.transfers.get(id)?.error).toContain("Prüfsumme");
      expect(
        (await f.source.scan(f.inventory.recording.recordingId, f.senderId))
          .complete,
      ).toBe(true);
    } finally {
      storage.mockRestore();
    }
  });

  it("rechecks the offered event bytes before confirming final receipt", async () => {
    const f = await fixture();
    const id = await f.offer();
    const scan = f.target.scan.bind(f.target);
    const readback = vi
      .spyOn(f.target, "scan")
      .mockImplementation(async (...args) => {
        const inventory = await scan(...args);
        const participant = await f.target.participant(
          inventory.recording.recordingId,
          f.senderId,
        );
        const events = await participant.getDirectoryHandle("events");
        for await (const event of events.values())
          if (event.kind === "file")
            changeStoredEvent(event as unknown as MemoryFile);
        return inventory;
      });
    try {
      await f.receiver.accept(id, f.target);
      await waitFor(() =>
        expect(f.sender.transfers.get(id)?.state).toBe("error"),
      );
      expect(f.receiver.transfers.get(id)?.error).toContain(
        "Empfangsdatei wurde verändert",
      );
      expect(
        (await f.source.scan(f.inventory.recording.recordingId, f.senderId))
          .complete,
      ).toBe(true);
    } finally {
      readback.mockRestore();
    }
  });

  it("counts each stored file once when receipts arrive out of order", async () => {
    const f = await fixture();
    const id = await f.offer();
    const transfer = f.sender.transfers.get(id)!;
    const files = transfer.files;
    const confirm = (index: number) =>
      f.bc.send(
        JSON.stringify({
          type: "stored",
          id,
          index,
          hash: files[index].hash,
        }),
      );
    const last = files.length - 1;
    confirm(last);
    confirm(last);
    await waitFor(() => expect(transfer.bytes).toBe(files[last].bytes));
    confirm(0);
    confirm(0);
    await waitFor(() =>
      expect(transfer.bytes).toBe(files[last].bytes + files[0].bytes),
    );
    for (let index = 1; index < last; index++) confirm(index);
    f.bc.send(JSON.stringify({ type: "complete", id }));
    await waitFor(() => expect(transfer.state).toBe("done"));
    expect(transfer.bytes).toBe(transfer.total);
    expect(transfer.files).toBe(files);
  });

  it.each(["", "{unfinished", "null"])(
    "re-proves an interrupted transfer receipt %j without sending media again",
    async (contents) => {
      const f = await fixture(),
        id = await f.offer();
      await f.receiver.accept(id, f.target);
      await waitFor(() =>
        expect(f.sender.transfers.get(id)?.state).toBe("done"),
      );
      const fingerprint = await inventoryFingerprint(f.inventory);
      const base = await f.source.participant(
        f.inventory.recording.recordingId,
        f.senderId,
      );
      const metadata = await base.getDirectoryHandle("metadata", {
        create: true,
      });
      const receipts = await metadata.getDirectoryHandle("transfers", {
        create: true,
      });
      const writable = await (
        await receipts.getFileHandle(`${f.receiverId}-${fingerprint}.json`, {
          create: true,
        })
      ).createWritable();
      await writable.write(new TextEncoder().encode(contents));
      await writable.close();
      const reopened = new LocalStore(f.source.root);
      const context = {
        roomId: f.inventory.recording.roomId,
        selfId: f.senderId,
        destinationId: f.receiverId,
        store: reopened,
        library: [f.inventory],
        canWork: true,
        destinationReady: true,
      };
      const sender = new AutomaticSync(f.sender, () => context);
      await sender.refresh();
      expect(sender.status.pending).toBe(1);
      const packets = f.af.sent;
      await sender.tick();
      const retry = [...f.sender.transfers.keys()].at(-1)!;
      await waitFor(() =>
        expect(f.receiver.transfers.get(retry)?.state).toBe("offered"),
      );
      await f.receiver.accept(retry, f.target);
      await waitFor(() =>
        expect(sender.status).toMatchObject({ pending: 0, state: "done" }),
      );
      expect(f.af.sent).toBe(packets);
      expect((await reopened.list())[0].transferredTo).toBe(f.receiverId);
    },
  );
  it("bounds a stalled receipt close and keeps originals until a fresh verified retry", async () => {
    const f = await fixture();
    const fingerprint = await inventoryFingerprint(f.inventory);
    const base = await f.source.participant(
      f.inventory.recording.recordingId,
      f.senderId,
    );
    const metadata = await base.getDirectoryHandle("metadata", {
      create: true,
    });
    const receipts = await metadata.getDirectoryHandle("transfers", {
      create: true,
    });
    const get = receipts.getFileHandle.bind(receipts);
    let release!: () => void,
      entered = false;
    const pending = new Promise<void>((resolve) => {
      release = resolve;
    });
    const wrapped = new WeakSet();
    receipts.getFileHandle = async (name, options) => {
      const file = await get(name, options);
      if (!wrapped.has(file)) {
        wrapped.add(file);
        const create = file.createWritable.bind(file);
        file.createWritable = async () => {
          const writable = await create(),
            close = writable.close.bind(writable);
          writable.close = async () => {
            entered = true;
            await pending;
            await close();
          };
          return writable;
        };
      }
      return file;
    };
    const context = {
      roomId: f.inventory.recording.roomId,
      selfId: f.senderId,
      destinationId: f.receiverId,
      store: f.source,
      library: [f.inventory],
      canWork: true,
      destinationReady: true,
    };
    const sender = new AutomaticSync(f.sender, () => context);
    await sender.refresh();
    await sender.tick();
    const id = [...f.sender.transfers.keys()].at(-1)!;
    await waitFor(() =>
      expect(f.receiver.transfers.get(id)?.state).toBe("offered"),
    );
    vi.useFakeTimers();
    try {
      await f.receiver.accept(id, f.target);
      await waitFor(() => expect(entered).toBe(true));
      await vi.advanceTimersByTimeAsync(30_001);
      expect(sender.items[0].state).toBe("error");
      expect(f.source.pendingError?.name).toBe("StorageTimeoutError");
    } finally {
      release();
      vi.useRealTimers();
    }
    await waitFor(() => expect(storageBusy(f.source.root)).toBe(false));
    expect(
      (await f.source.scan(f.inventory.recording.recordingId, f.senderId))
        .segments,
    ).toEqual(f.inventory.segments);
    expect(sender.items[0].state).toBe("error");
    // Late close may leave a valid receipt, but the cancelled operation cannot
    // retire originals. A new guarded finish re-reads that proof first.
    await sender.tick();
    await waitFor(() => expect(sender.items[0].state).toBe("done"));
    expect(
      await f.source.transferReceipt(f.inventory, f.receiverId, fingerprint),
    ).toBe(true);
    expect((await f.source.list())[0].transferredTo).toBe(f.receiverId);
  });
  it.each(["send", "receive"])(
    "bounds a stalled %s operation without late ACKs or retry accumulation",
    async (direction) => {
      const held = new Map<string, number>();
      vi.stubGlobal("navigator", {
        locks: {
          request: (
            name: string,
            options: unknown,
            callback?: (lock: unknown) => Promise<unknown>,
          ) => {
            const call =
              typeof options === "function"
                ? (options as (lock: unknown) => Promise<unknown>)
                : callback!;
            if (
              (options as { ifAvailable?: boolean })?.ifAvailable &&
              held.has(name)
            )
              return Promise.resolve(call(null));
            held.set(name, (held.get(name) ?? 0) + 1);
            return Promise.resolve()
              .then(() => call({ name }))
              .finally(() => {
                const count = held.get(name)! - 1;
                if (count) held.set(name, count);
                else held.delete(name);
              });
          },
        },
      });
      const f = await fixture(),
        id = await f.offer();
      const store = direction === "send" ? f.source : f.target;
      let release!: () => void,
        entered = false;
      const pending = new Promise<void>((resolve) => {
        release = resolve;
      });
      const read = store.file.bind(store),
        receive = store.receiveStream.bind(store);
      const fault =
        direction === "send"
          ? vi.spyOn(store, "file").mockImplementationOnce(async (...args) => {
              entered = true;
              await pending;
              return read(...args);
            })
          : vi
              .spyOn(store, "receiveStream")
              .mockImplementationOnce(async (...args) => {
                entered = true;
                await pending;
                return receive(...args);
              });
      try {
        vi.useFakeTimers();
        await f.receiver.accept(id, f.target);
        await waitFor(() => expect(entered).toBe(true));
        await vi.advanceTimersByTimeAsync(30_001);
        expect(f.sender.transfers.get(id)?.state).toBe("error");
        expect(f.receiver.transfers.get(id)?.state).toBe("error");
        expect(f.sender.transfers.get(id)?.bytes).toBe(0);
        expect(store.pendingError?.name).toBe("StorageTimeoutError");
        vi.useRealTimers();
        if (direction === "send") {
          await expect(
            f.sender.offer(f.receiverId, f.inventory, f.source),
          ).rejects.toMatchObject({ name: "StorageTimeoutError" });
          // The transfer's ordinary lease has ended. Its still-running read keeps
          // a separate lease, so cleanup must not touch the original participant.
          expect(
            held.get(
              `localtake-original-${f.inventory.recording.recordingId}-${f.senderId}`,
            ),
          ).toBeGreaterThan(0);
          await f.source.removeOriginals(f.inventory);
        } else {
          const retry = await f.offer();
          await expect(
            f.receiver.accept(retry, f.target),
          ).rejects.toMatchObject({ name: "StorageTimeoutError" });
        }
        expect(fault).toHaveBeenCalledTimes(1);
      } finally {
        release();
        vi.useRealTimers();
      }
      await waitFor(() => expect(storageBusy(store.root)).toBe(false));
      expect(f.sender.transfers.get(id)?.state).toBe("error");
      expect(f.sender.transfers.get(id)?.bytes).toBe(0);
      fault.mockRestore();
      const retry = await f.offer();
      await f.receiver.accept(retry, f.target);
      await waitFor(() =>
        expect(f.sender.transfers.get(retry)?.state).toBe("done"),
      );
      expect((await f.target.list())[0].segments).toEqual(f.inventory.segments);
    },
  );
  it("keeps accepting serial retries after a hundred completed transfers without losing active offers", async () => {
    const f = await fixture();
    const pending = await f.offer();
    let blocks: number | undefined;
    for (let attempt = 0; attempt < 105; attempt++) {
      const id = await f.offer();
      await f.receiver.accept(id, f.target);
      await waitFor(() =>
        expect(f.sender.transfers.get(id)?.state).toBe("done"),
      );
      blocks ??= f.af.sent;
      expect(f.af.sent).toBe(blocks);
      expect(f.receiver.transfers.get(pending)?.state).toBe("offered");
      expect(f.sender.transfers.get(pending)?.state).toBe("offered");
      expect(f.receiver.transfers.size).toBeLessThanOrEqual(100);
      expect(f.sender.transfers.size).toBeLessThanOrEqual(100);
    }
    f.sender.cancel(pending);
    await waitFor(() =>
      expect(f.receiver.transfers.get(pending)?.state).toBe("error"),
    );
    expect((await new LocalStore(f.target.root).list())[0].complete).toBe(true);
  }, 30_000);
  it.each([
    ["clocks", ""],
    ["clocks", "{unfinished"],
    ["clocks", "{}"],
    ["events", ""],
    ["events", "{unfinished"],
    ["events", "null"],
  ])(
    "recovers media with interrupted %s metadata %j while preserving its evidence",
    async (area, contents) => {
      const f = await fixture();
      const participant = await f.source.participant(
        f.inventory.recording.recordingId,
        f.senderId,
      );
      const folder = await participant.getDirectoryHandle(area, {
        create: true,
      });
      const name = `${crypto.randomUUID()}.json`;
      const path = `${area}/${name}`;
      const writer = await (
        await folder.getFileHandle(name, { create: true })
      ).createWritable();
      await writer.write(new TextEncoder().encode(contents));
      await writer.close();
      const source = new LocalStore(f.source.root);
      const [partial] = await source.list();
      expect(partial.complete).toBe(false);
      expect(partial.issues).toContainEqual(expect.stringContaining(path));
      const offer = await f.sender.offer(f.receiverId, partial, source);
      await waitFor(() =>
        expect(f.receiver.transfers.get(offer.id)?.state).toBe("offered"),
      );
      expect(offer.files).toContainEqual(
        expect.objectContaining({ path, bytes: contents.length }),
      );
      await f.receiver.accept(offer.id, f.target);
      await waitFor(() => expect(offer.state).toBe("done"));
      const [received] = await new LocalStore(f.target.root).list();
      expect(received.complete).toBe(false);
      expect(received.issues).toEqual(partial.issues);
      expect(received.segments).toEqual(f.inventory.segments);
      for (const store of [source, f.target]) {
        const [inventory] = await store.list();
        const exported = await exportSession(
          store,
          [inventory],
          store.root,
          () => {},
          true,
        );
        const metadata = await exported.getDirectoryHandle("metadata");
        const timeline = JSON.parse(
          await (
            await (
              await metadata.getFileHandle(`${f.senderId}.timeline.json`)
            ).getFile()
          ).text(),
        );
        expect(timeline.complete).toBe(false);
        expect(timeline.auxiliaryIssues).toContainEqual(
          expect.objectContaining({
            path,
            issue: expect.stringContaining(path),
          }),
        );
        expect(timeline.outputs).toHaveLength(1);
        await exportSession(store, [inventory], store.root, () => {}, true);
        expect(
          new TextDecoder().decode(
            await store.fileBytes(inventory.recording, path),
          ),
        ).toBe(contents);
        expect(
          (await store.scan(inventory.recording.recordingId, f.senderId))
            .segments,
        ).toEqual(f.inventory.segments);
      }
      const packets = f.af.sent;
      const retry = await f.sender.offer(f.receiverId, partial, source);
      await waitFor(() =>
        expect(f.receiver.transfers.get(retry.id)?.state).toBe("offered"),
      );
      await f.receiver.accept(retry.id, f.target);
      await waitFor(() => expect(retry.state).toBe("done"));
      expect(f.af.sent).toBe(packets);
    },
  );
  it("refuses a complete inventory after its auxiliary metadata changed until rescanned", async () => {
    const f = await fixture();
    const participant = await f.source.participant(
      f.inventory.recording.recordingId,
      f.senderId,
    );
    const clocks = await participant.getDirectoryHandle("clocks");
    const writer = await (
      await clocks.getFileHandle(`${f.inventory.tracks[0].clock.id}.json`)
    ).createWritable();
    await writer.write(new TextEncoder().encode("{}"));
    await writer.close();
    await expect(
      f.sender.offer(f.receiverId, f.inventory, f.source),
    ).rejects.toThrow("Bestand erneut prüfen");
    expect(f.sender.transfers.size).toBe(0);
    await expect(
      exportSession(f.source, [f.inventory], f.source.root, () => {}, true),
    ).rejects.toThrow("Bestand erneut prüfen");
    expect((await f.source.list())[0].segments).toEqual(f.inventory.segments);
  });
  it.each(["", "{unfinished"])(
    "recovers verified segments when an interrupted completion write left %j",
    async (contents) => {
      const f = await fixture();
      const folder = await f.source.participant(
        f.inventory.recording.recordingId,
        f.senderId,
      );
      const writer = await (
        await folder.getFileHandle("completion.json")
      ).createWritable();
      await writer.write(new TextEncoder().encode(contents));
      await writer.close();
      const source = new LocalStore(f.source.root);
      const [partial] = await source.list();
      expect(partial.complete).toBe(false);
      const offer = await f.sender.offer(f.receiverId, partial, source);
      await waitFor(() =>
        expect(f.receiver.transfers.get(offer.id)?.state).toBe("offered"),
      );
      expect(offer.files.some((file) => file.path === "completion.json")).toBe(
        false,
      );
      await f.receiver.accept(offer.id, f.target);
      await waitFor(() => expect(offer.state).toBe("done"));
      expect((await f.target.list())[0].segments).toEqual(f.inventory.segments);
      expect((await f.target.list())[0].complete).toBe(false);
      expect(
        (await source.scan(partial.recording.recordingId, f.senderId)).segments,
      ).toEqual(f.inventory.segments);
    },
  );
  it("transfers a guest's locally exported originals after reopen and keeps one inventory with both proofs", async () => {
    const f = await fixture();
    await exportSession(
      f.source,
      [f.inventory],
      f.source.root,
      () => {},
      false,
    );
    const reopened = new LocalStore(f.source.root);
    const [local] = await reopened.list();
    expect(local.archive).toBeTruthy();
    expect(
      (await reopened.scan(local.recording.recordingId, f.senderId)).segments,
    ).toEqual(f.inventory.segments);
    const transfer = await f.sender.offer(f.receiverId, local, reopened);
    await waitFor(() =>
      expect(f.receiver.transfers.get(transfer.id)?.state).toBe("offered"),
    );
    await f.receiver.accept(transfer.id, f.target);
    await waitFor(() => expect(transfer.state).toBe("done"));
    const fingerprint = await inventoryFingerprint(local);
    await reopened.transferReceipt(local, f.receiverId, fingerprint, true);
    await reopened.retireTransferred(local, f.receiverId, fingerprint);
    const library = await new LocalStore(f.source.root).list();
    expect(library).toHaveLength(1);
    expect(library[0].archive).toBeTruthy();
    expect(library[0].transferredTo).toBe(f.receiverId);
    expect(
      await reopened.transferReceipt(local, f.receiverId, fingerprint),
    ).toBe(true);
    await exportSession(reopened, library, reopened.root, () => {}, false);
  });
  it("retries retirement after a receipt was saved but the catalog write failed", async () => {
    const f = await fixture();
    const fingerprint = await inventoryFingerprint(f.inventory);
    await f.source.transferReceipt(
      f.inventory,
      f.receiverId,
      fingerprint,
      true,
    );
    vi.spyOn(f.source, "saveCatalog").mockRejectedValueOnce(
      new Error("Disk full"),
    );
    await expect(
      f.source.retireTransferred(f.inventory, f.receiverId, fingerprint),
    ).rejects.toThrow("Disk full");
    expect((await f.source.list())[0].segments).toEqual(f.inventory.segments);
    // Retrying finish writes the same durable receipt before retiring originals.
    await f.source.transferReceipt(
      f.inventory,
      f.receiverId,
      fingerprint,
      true,
    );
    await f.source.retireTransferred(f.inventory, f.receiverId, fingerprint);
    expect((await new LocalStore(f.source.root).list())[0].transferredTo).toBe(
      f.receiverId,
    );
  });
  it("reopens, transfers and repeatedly exports a year-old unconfirmed original with unchanged identities and segment hashes", async () => {
    const f = await fixture(400);
    const reopened = new LocalStore(f.source.root);
    await reopened.housekeeping();
    const [original] = await reopened.list();
    expect(original.recording).toEqual(f.inventory.recording);
    expect(original.segments).toEqual(f.inventory.segments);
    const id = await f.offer();
    await f.receiver.accept(id, f.target);
    await waitFor(() => expect(f.sender.transfers.get(id)?.state).toBe("done"));
    const target = new LocalStore(f.target.root);
    const [received] = await target.list();
    expect(received.segments).toEqual(original.segments);
    const first = await exportSession(
      target,
      [received],
      target.root,
      () => {},
      true,
    );
    const [saved] = await new LocalStore(f.target.root).list();
    const again = await exportSession(
      target,
      [saved],
      target.root,
      () => {},
      true,
    );
    expect(first.name).toBe(again.name);
    expect((await target.list())[0].recording).toEqual(original.recording);
    expect((await target.list())[0].segments).toEqual(original.segments);
  });
  it("isolates late close and invalid messages from replaced channels while resuming", async () => {
    const f = await fixture();
    const oldId = await f.offer();
    const replacement = f.replaceChannels();
    const nextId = await f.offer();
    // Event delivery from a retired RTCPeerConnection can overlap a new offer.
    for (const channel of replacement.old) {
      channel.dispatchEvent(
        new MessageEvent("message", { data: "invalid old data" }),
      );
      channel.dispatchEvent(new Event("close"));
    }
    await Promise.resolve();
    expect(f.sender.transfers.get(oldId)?.state).toBe("error");
    expect(f.receiver.transfers.get(oldId)?.state).toBe("error");
    expect(f.receiver.transfers.get(nextId)?.state).toBe("offered");
    await f.receiver.accept(nextId, f.target);
    await waitFor(() =>
      expect(f.sender.transfers.get(nextId)?.state).toBe("done"),
    );
    expect((await f.target.list())[0].complete).toBe(true);
    expect(replacement.files.sent).toBeGreaterThan(0);
  });
  it("recovers an interrupted take and transfers its verified media and timing metadata", async () => {
    const f = await fixture();
    const participant = await f.source.participant(
      f.inventory.recording.recordingId,
      f.senderId,
    );
    // A reload can leave committed segments without the final completion.
    await participant.removeEntry("completion.json");
    const reopened = new LocalStore(f.source.root);
    const recovered = (await reopened.list())[0];
    expect(recovered.complete).toBe(false);
    expect(recovered.segments).toEqual(f.inventory.segments);
    expect(recovered.tracks).toEqual(f.inventory.tracks);
    const context = {
      roomId: recovered.recording.roomId,
      selfId: f.senderId,
      destinationId: f.receiverId,
      store: reopened,
      library: [recovered],
      canWork: true,
      destinationReady: true,
    };
    const sender = new AutomaticSync(f.sender, () => context);
    const receiver = new AutomaticSync(f.receiver, () => ({
      ...context,
      selfId: f.receiverId,
      store: f.target,
      library: [],
    }));
    await sender.refresh();
    await sender.tick();
    await waitFor(() =>
      expect([...f.receiver.transfers.values()][0]?.state).toBe("offered"),
    );
    await receiver.tick();
    await waitFor(() =>
      expect(sender.status).toMatchObject({ pending: 0, state: "done" }),
    );
    const received = (await f.target.list())[0];
    expect(received.complete).toBe(false);
    expect(received.segments).toEqual(recovered.segments);
    expect(received.tracks).toEqual(recovered.tracks);
    const folder = await exportSession(
      f.target,
      [received],
      f.target.root,
      () => {},
      true,
    );
    const metadata = await folder.getDirectoryHandle("metadata");
    const timeline = JSON.parse(
      await (
        await (
          await metadata.getFileHandle(`${f.senderId}.timeline.json`)
        ).getFile()
      ).text(),
    );
    expect(timeline.complete).toBe(false);
    expect(timeline.tracks).toEqual(recovered.tracks);
    expect(timeline.outputs).toEqual([
      expect.objectContaining({
        mediaStartUs: 0,
        localStartMs: 10,
        durationUs: 2_000_000,
      }),
    ]);
    const clock = recovered.tracks[0].clock;
    expect(timeline.auxiliary).toContainEqual({
      path: `clocks/${clock.id}.json`,
      data: clock,
    });
    expect((await reopened.list())[0].segments).toEqual(recovered.segments);
  });
  it("automatically collects originals once both peers are online and remembers completion in the source folder", async () => {
    const f = await fixture();
    let destinationReady = false;
    const senderContext = {
      roomId: f.inventory.recording.roomId,
      selfId: f.senderId,
      destinationId: f.receiverId,
      store: f.source,
      library: [f.inventory],
      canWork: true,
    };
    const sender = new AutomaticSync(f.sender, () => ({
      ...senderContext,
      destinationReady,
    }));
    const receiver = new AutomaticSync(f.receiver, () => ({
      ...senderContext,
      selfId: f.receiverId,
      store: f.target,
      library: [],
      destinationReady: true,
    }));
    await sender.refresh();
    await sender.tick();
    expect(sender.status).toMatchObject({ pending: 1, state: "waiting" });
    expect(f.sender.transfers.size).toBe(0);
    destinationReady = true;
    await sender.tick();
    await waitFor(() =>
      expect([...f.receiver.transfers.values()][0]?.state).toBe("offered"),
    );
    await receiver.tick();
    await waitFor(() =>
      expect(sender.status).toMatchObject({ pending: 0, state: "done" }),
    );
    expect((await f.target.list())[0].complete).toBe(true);
    await expect(
      f.source.participant(f.inventory.recording.recordingId, f.senderId),
    ).rejects.toMatchObject({ name: "NotFoundError" });
    const restoredLibrary = await new LocalStore(f.source.root).list();
    expect(restoredLibrary).toHaveLength(1);
    expect(restoredLibrary[0].transferredTo).toBe(f.receiverId);
    const reopenedStore = new LocalStore(f.source.root);
    const reopened = new AutomaticSync(f.sender, () => ({
      ...senderContext,
      store: reopenedStore,
      destinationReady: true,
    }));
    await reopened.refresh();
    expect(reopened.status.pending).toBe(0);
    const sent = f.af.sent;
    await reopened.tick();
    expect(f.af.sent).toBe(sent);
  });
  it("acknowledges an upload retried after a lost final ACK using the verified cutter files", async () => {
    const f = await fixture(),
      id = await f.offer();
    await f.receiver.accept(id, f.target);
    await waitFor(() => expect(f.sender.transfers.get(id)?.state).toBe("done"));
    const received = (await f.target.list())[0];
    await exportSession(f.target, [received], f.target.root, () => {}, true);
    await expect(
      f.target.participant(
        received.recording.recordingId,
        received.recording.participantId,
      ),
    ).rejects.toMatchObject({ name: "NotFoundError" });
    const sent = f.af.sent;
    const retried = await f.offer();
    await f.receiver.accept(retried, f.target);
    await waitFor(() =>
      expect(f.sender.transfers.get(retried)?.state).toBe("done"),
    );
    expect(f.af.sent).toBe(sent);
    expect((await f.target.list())[0].complete).toBe(true);
    await expect(
      f.target.participant(
        received.recording.recordingId,
        received.recording.participantId,
      ),
    ).rejects.toMatchObject({ name: "NotFoundError" });
  });
  it("requires a durable matching transfer receipt before clearing a guest's originals", async () => {
    const f = await fixture();
    await expect(
      f.source.retireTransferred(f.inventory, f.receiverId, "a".repeat(64)),
    ).rejects.toThrow("Empfangsbestätigung fehlt");
    expect((await f.source.list())[0].complete).toBe(true);
  });
  it("automatically resumes a pending upload from local files after a storage error and a new sync instance", async () => {
    const f = await fixture();
    const context = {
      roomId: f.inventory.recording.roomId,
      selfId: f.senderId,
      destinationId: f.receiverId,
      store: f.source,
      library: [f.inventory],
      canWork: true,
      destinationReady: true,
    };
    const sender = new AutomaticSync(f.sender, () => context);
    const receiver = new AutomaticSync(f.receiver, () => ({
      ...context,
      selfId: f.receiverId,
      store: f.target,
      library: [],
    }));
    await sender.refresh();
    vi.spyOn(f.target, "receiveStream").mockRejectedValueOnce(
      new Error("Speicher nicht freigegeben"),
    );
    await sender.tick();
    await waitFor(() =>
      expect([...f.receiver.transfers.values()][0]?.state).toBe("offered"),
    );
    await receiver.tick();
    await waitFor(() =>
      expect([...f.sender.transfers.values()][0]?.state).toBe("error"),
    );
    const reopenedStore = new LocalStore(f.source.root);
    const resumed = new AutomaticSync(f.sender, () => ({
      ...context,
      store: reopenedStore,
    }));
    await resumed.refresh();
    expect(resumed.status.pending).toBe(1);
    await resumed.tick();
    await waitFor(() =>
      expect([...f.receiver.transfers.values()].at(-1)?.state).toBe("offered"),
    );
    await receiver.tick();
    await waitFor(() => expect(resumed.status.pending).toBe(0));
    expect((await f.target.list())[0].complete).toBe(true);
  });
  it("reports receiver storage failure to both peers and resumes after repair", async () => {
    const f = await fixture(),
      id = await f.offer();
    const receive = vi
      .spyOn(f.target, "receiveStream")
      .mockRejectedValueOnce(new Error("Disk full"));
    await f.receiver.accept(id, f.target);
    await waitFor(() =>
      expect(f.sender.transfers.get(id)?.state).toBe("error"),
    );
    expect(f.receiver.transfers.get(id)?.error).toBe("Disk full");
    expect(f.sender.transfers.get(id)?.error).toBe("Disk full");
    expect(f.sender.transfers.get(id)?.bytes).toBe(0);
    receive.mockRestore();
    const resumed = await f.offer();
    await f.receiver.accept(resumed, f.target);
    await waitFor(() =>
      expect(f.sender.transfers.get(resumed)?.state).toBe("done"),
    );
    expect((await f.target.list())[0].complete).toBe(true);
  });
  it("does not acknowledge a write completed after cancellation", async () => {
    const f = await fixture(),
      id = await f.offer();
    const receive = f.target.receiveStream.bind(f.target);
    let release!: () => void;
    const pending = new Promise<void>((resolve) => {
      release = resolve;
    });
    let writing = false;
    vi.spyOn(f.target, "receiveStream").mockImplementationOnce(
      async (...args) => {
        writing = true;
        await pending;
        return receive(...args);
      },
    );
    await f.receiver.accept(id, f.target);
    await waitFor(() => expect(writing).toBe(true));
    f.receiver.cancel(id);
    release();
    await waitFor(() =>
      expect(f.sender.transfers.get(id)?.state).toBe("error"),
    );
    expect(f.sender.transfers.get(id)?.bytes).toBe(0);
    const resumed = await f.offer();
    await f.receiver.accept(resumed, f.target);
    await waitFor(() =>
      expect(f.sender.transfers.get(resumed)?.state).toBe("done"),
    );
    expect((await f.target.list())[0].complete).toBe(true);
  });
  it("resumes a receiver interrupted between creating and closing a media file", async () => {
    const f = await fixture();
    const segment = f.inventory.segments[0];
    let dir = await f.target.participant(
      segment.recordingId,
      segment.participantId,
      true,
    );
    for (const part of ["tracks", segment.trackId, segment.epochId])
      dir = await dir.getDirectoryHandle(part, { create: true });
    await dir.getFileHandle(segment.fileName, { create: true });
    const id = await f.offer();
    await f.receiver.accept(id, f.target);
    await waitFor(() => expect(f.sender.transfers.get(id)?.state).toBe("done"));
    expect((await f.target.list())[0].complete).toBe(true);
  });
  it("copies a recording with durable receipts, then resumes with no media retransmission", async () => {
    const f = await fixture(),
      id = await f.offer();
    await f.receiver.accept(id, f.target);
    await waitFor(() => expect(f.sender.transfers.get(id)?.state).toBe("done"));
    const [received] = await f.target.list();
    expect(received.complete).toBe(true);
    expect(received.segments[0].sha256).toBe(f.inventory.segments[0].sha256);
    const blocks = f.af.sent,
      resume = await f.offer();
    await f.receiver.accept(resume, f.target);
    await waitFor(() =>
      expect(f.sender.transfers.get(resume)?.state).toBe("done"),
    );
    expect(f.af.sent).toBe(blocks);
  });
  it("can cancel a transfer while it is paused for live media", async () => {
    const f = await fixture(),
      id = await f.offer();
    f.pause();
    await f.receiver.accept(id, f.target);
    await waitFor(() =>
      expect(f.sender.transfers.get(id)?.state).toBe("paused"),
    );
    f.receiver.cancel(id);
    await waitFor(() =>
      expect(f.sender.transfers.get(id)?.state).toBe("error"),
    );
    expect(f.af.sent).toBe(0);
  });
  it("rejects traversal and uncontrolled media paths before writing", () => {
    for (const path of [
      "../secret.txt",
      "tracks/../../secret.json",
      "C:/secret.json",
      "recording.json/evil",
      "arbitrary.json",
    ])
      expect(
        fileEntrySchema.safeParse({ path, bytes: 4, hash: "a".repeat(64) })
          .success,
      ).toBe(false);
  });
  it("allows empty evidence only for auxiliary metadata, never for media or identity receipts", () => {
    const id = crypto.randomUUID();
    for (const path of [
      "recording.json",
      "completion.json",
      `tracks/${id}/track.json`,
      `tracks/${id}/${id}/epoch.json`,
      `tracks/${id}/${id}/0_0us.wav`,
      `tracks/${id}/${id}/0_0us.segment.json`,
    ])
      expect(
        fileEntrySchema.safeParse({ path, bytes: 0, hash: "a".repeat(64) })
          .success,
      ).toBe(false);
    for (const path of [`clocks/${id}.json`, `events/${id}.json`])
      expect(
        fileEntrySchema.safeParse({ path, bytes: 0, hash: "a".repeat(64) })
          .success,
      ).toBe(true);
  });
  it("never replaces committed auxiliary metadata with an empty recovery placeholder", async () => {
    const f = await fixture();
    const path = `clocks/${f.inventory.tracks[0].clock.id}.json`;
    const original = await f.source.fileBytes(f.inventory.recording, path);
    const empty = new ArrayBuffer(0);
    await expect(
      f.source.receive(f.inventory.recording, path, empty, await sha256(empty)),
    ).rejects.toThrow("Dateikonflikt");
    expect(await f.source.fileBytes(f.inventory.recording, path)).toEqual(
      original,
    );
    expect((await f.source.list())[0].complete).toBe(true);
  });
});
