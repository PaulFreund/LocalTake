import { z } from "zod";
import {
  idSchema,
  completionSchema,
  recordingMetaSchema,
  type Inventory,
  type RecordingMeta,
} from "../../../../packages/protocol/src/index.js";
import {
  auxiliaryPath,
  fileSha256,
  sha256,
  holdOriginals,
  type StoredInventory,
  type LocalStore,
} from "../storage/store.js";
import type { LiveMesh, Remote } from "../live/mesh.js";
import { backgroundStorage, storageActivity } from "../storage/activity.js";

const uuid = "[a-f0-9-]{36}";
const allowedPath = new RegExp(
  `^(recording\\.json|completion\\.json|(clocks|events)/${uuid}\\.json|tracks/${uuid}/track\\.json|tracks/${uuid}/${uuid}/(epoch\\.json|[0-9]+_[0-9]+us\\.(mp4|wav|segment\\.json)))$`,
);
export const fileEntrySchema = z
  .object({
    path: z.string().max(200).regex(allowedPath),
    bytes: z
      .number()
      .int()
      .nonnegative()
      .max(256 * 1024 * 1024),
    hash: z.string().regex(/^[a-f0-9]{64}$/),
  })
  .refine((entry) => entry.bytes > 0 || auxiliaryPath.test(entry.path), {
    message: "Nur unvollständige Zusatzmetadaten dürfen leer sein.",
  });
type Entry = z.infer<typeof fileEntrySchema>;
const MAX_OFFER_FILES = 300_000;
const MAX_ACTIVE_FILES = 2 * MAX_OFFER_FILES;
const offerSchema = z.object({
  type: z.literal("offer"),
  id: idSchema,
  recording: recordingMetaSchema,
  count: z.number().int().min(1).max(MAX_OFFER_FILES),
  total: z
    .number()
    .int()
    .positive()
    .max(2 ** 40),
  complete: z.boolean(),
});
const controlSchema = z.discriminatedUnion("type", [
  offerSchema,
  z.object({
    type: z.literal("page"),
    id: idSchema,
    files: z.array(fileEntrySchema).min(1).max(8),
  }),
  z.object({ type: z.literal("offer-end"), id: idSchema }),
  z.object({
    type: z.literal("get"),
    id: idSchema,
    index: z.number().int().nonnegative(),
  }),
  z.object({
    type: z.literal("stored"),
    id: idSchema,
    index: z.number().int().nonnegative(),
    hash: z.string().regex(/^[a-f0-9]{64}$/),
  }),
  z.object({ type: z.literal("complete"), id: idSchema }),
  z.object({
    type: z.literal("cancel"),
    id: idSchema,
    reason: z.string().max(300),
  }),
]);
export type Transfer = {
  id: string;
  peerId: string;
  recording: RecordingMeta;
  files: Entry[];
  count: number;
  total: number;
  bytes: number;
  completeRecording: boolean;
  direction: "send" | "receive";
  state:
    | "offering"
    | "offered"
    | "transferring"
    | "paused"
    | "verifying"
    | "done"
    | "error";
  error?: string;
  index: number;
  releaseOriginals?: () => void;
};
export class TransferManager extends EventTarget {
  transfers = new Map<string, Transfer>();
  private sendingStore = new Map<string, LocalStore>();
  private receivingStore = new Map<string, LocalStore>();
  private connections = new Map<string, Remote>();
  private attached = new WeakSet<RTCDataChannel>();
  private incoming = new Map<
    string,
    {
      id: string;
      index: number;
      writer: WritableStreamDefaultWriter<ArrayBuffer>;
      committed: Promise<void>;
      abort: (reason: unknown) => void;
      bytes: number;
      remote: Remote;
    }
  >();
  private chains = new WeakMap<RTCDataChannel, Promise<void>>();
  private serving = new Set<Remote>();
  private receipts = new Map<string, Set<number>>();
  private preparingFiles = 0;
  private nextSendAt = 0;
  private queuedFileBytes = new WeakMap<RTCDataChannel, number>();
  private discardedFiles = new WeakSet<Remote>();
  constructor(
    readonly mesh: LiveMesh,
    readonly canTransfer: (peerId: string) => boolean,
    readonly bytesPerSecond: (peerId: string) => number = () => 0,
    private readonly admitted: (remote: Remote) => boolean = () => true,
  ) {
    super();
    mesh.addEventListener("channel", (event) => {
      const { remote, channel } = (
        event as CustomEvent<{ remote: Remote; channel: RTCDataChannel }>
      ).detail;
      this.attach(remote, channel);
    });
  }
  private changed() {
    this.dispatchEvent(new Event("change"));
  }
  reconcileAdmission() {
    for (const [id, remote] of this.connections)
      if (!this.admitted(remote))
        this.error(
          id,
          "Raumverbindung unterbrochen. Gespeicherter Bestand bleibt erhalten.",
          false,
        );
  }
  private withStore<T>(
    store: LocalStore,
    recording: RecordingMeta,
    label: string,
    work: (scoped: LocalStore) => Promise<T>,
  ) {
    return backgroundStorage([store.root], label, async (activity) => {
      const release = await holdOriginals(recording, activity.signal);
      activity.hold(release);
      return work(store.withActivity(activity));
    });
  }
  private reserveTransfer() {
    // Durable files and receipts carry resume state. A terminal UI history must
    // not exhaust the offer budget on either side of a long-lived session.
    if (this.transfers.size >= 80)
      for (const [id, transfer] of this.transfers)
        if (["done", "error"].includes(transfer.state))
          this.transfers.delete(id);
    if (this.transfers.size >= 100)
      throw new Error("Zu viele laufende Übertragungen.");
  }
  private makeManifestSpace(count: number) {
    if (count > MAX_OFFER_FILES) return false;
    let reserved = this.preparingFiles + count;
    for (const transfer of this.transfers.values()) {
      reserved +=
        transfer.state === "done" || transfer.state === "error"
          ? transfer.files.length
          : transfer.count;
    }
    // Keep the manifests in ordinary history for inspection. Retire the
    // oldest terminal records first when an active offer needs the space.
    for (const [id, transfer] of this.transfers) {
      if (reserved <= MAX_ACTIVE_FILES) break;
      if (transfer.state === "done" || transfer.state === "error") {
        this.transfers.delete(id);
        reserved -= transfer.files.length;
      }
    }
    return reserved <= MAX_ACTIVE_FILES;
  }
  private error(id: string, error: unknown, notify = true) {
    const transfer = this.transfers.get(id);
    if (transfer && transfer.state !== "error" && transfer.state !== "done") {
      transfer.state = "error";
      transfer.error = error instanceof Error ? error.message : String(error);
      const incoming = this.incoming.get(transfer.peerId);
      if (incoming?.id === id) {
        this.incoming.delete(transfer.peerId);
        this.discardedFiles.add(incoming.remote);
        incoming.abort(error);
      }
      this.receivingStore.delete(id);
      this.sendingStore.delete(id);
      this.receipts.delete(id);
      transfer.releaseOriginals?.();
      const remote = this.connections.get(id);
      this.connections.delete(id);
      if (notify && remote?.control?.readyState === "open") {
        try {
          this.control(remote, {
            type: "cancel",
            id,
            reason: transfer.error.slice(0, 300),
          });
        } catch {
          /* A closed channel is already reported locally. */
        }
      }
      this.changed();
    }
  }
  private control(remote: Remote, value: z.infer<typeof controlSchema>) {
    if (!this.admitted(remote) || remote.control?.readyState !== "open")
      throw new Error(
        "Dateikanal nicht verbunden. Bestand später erneut freigeben.",
      );
    const text = JSON.stringify(value);
    if (text.length > 15_000) throw new Error("Kontrollnachricht zu groß.");
    remote.control.send(text);
  }
  private attach(remote: Remote, channel: RTCDataChannel) {
    if (this.attached.has(channel)) return;
    this.attached.add(channel);
    channel.addEventListener("close", () => {
      for (const transfer of this.transfers.values())
        if (
          this.connections.get(transfer.id) === remote &&
          !["done", "error"].includes(transfer.state)
        )
          this.error(
            transfer.id,
            new Error(
              "Übertragung unterbrochen. Erneute Freigabe setzt am gespeicherten Bestand fort.",
            ),
          );
      if (this.incoming.get(remote.id)?.remote === remote)
        this.incoming.delete(remote.id);
    });
    channel.addEventListener("message", ({ data }) => {
      if (this.mesh.remotes.get(remote.id) !== remote || !this.admitted(remote))
        return;
      const bytes = data instanceof ArrayBuffer ? data.byteLength : 0;
      const queued = this.queuedFileBytes.get(channel) ?? 0;
      if (bytes && queued + bytes > 8 * 1024 * 1024) {
        for (const transfer of this.transfers.values())
          if (
            this.connections.get(transfer.id) === remote &&
            transfer.direction === "receive"
          )
            this.error(
              transfer.id,
              "Empfangsspeicher zu langsam. Übertragung erneut freigeben.",
            );
        return;
      }
      if (bytes) this.queuedFileBytes.set(channel, queued + bytes);
      // Keep control and file processing separate; a sender waiting for backpressure must not block receipts.
      const next = (this.chains.get(channel) ?? Promise.resolve())
        .then(() => {
          if (
            this.mesh.remotes.get(remote.id) !== remote ||
            !this.admitted(remote)
          )
            return;
          return channel.label === "localtake-control"
            ? this.onControl(remote, data)
            : this.onFile(remote, data);
        })
        .catch((error) => {
          for (const transfer of this.transfers.values())
            if (
              this.connections.get(transfer.id) === remote &&
              !["done", "error"].includes(transfer.state)
            )
              this.error(transfer.id, error);
          if (this.incoming.get(remote.id)?.remote === remote)
            this.incoming.delete(remote.id);
        })
        .finally(() => {
          if (bytes)
            this.queuedFileBytes.set(
              channel,
              (this.queuedFileBytes.get(channel) ?? 0) - bytes,
            );
        });
      this.chains.set(channel, next);
    });
  }
  async offer(peerId: string, inventory: Inventory, store: LocalStore) {
    return this.withStore(
      store,
      inventory.recording,
      "Originalbestand anbieten",
      (scoped) => this.offerFromStore(peerId, inventory, scoped),
    );
  }
  private async offerFromStore(
    peerId: string,
    inventory: Inventory,
    store: LocalStore,
  ) {
    if ((inventory as StoredInventory).transferredTo)
      throw new Error(
        "Originale sind bereits im Cutter-Ordner oder beim Master gesichert.",
      );
    const remote = this.mesh.remotes.get(peerId);
    if (!remote || !this.admitted(remote))
      throw new Error("Empfänger nicht verbunden.");
    const releaseOriginals = await holdOriginals(
      inventory.recording,
      storageActivity(store.root)?.signal,
    );
    let offeredId: string | undefined;
    let reserved = 0;
    try {
      // A guest may keep a local editing export before its host is available.
      // That archive is not a host receipt; retained raw originals remain sendable.
      await store.participant(
        inventory.recording.recordingId,
        inventory.recording.participantId,
      );
      const auxiliary = await store.auxiliary(inventory.recording);
      const tracks = new Set(inventory.tracks.map((track) => track.trackId));
      const count =
        2 +
        tracks.size +
        inventory.tracks.length +
        auxiliary.length +
        2 * inventory.segments.length;
      if (!this.makeManifestSpace(count))
        throw new Error(
          "Dateiinventar zu groß oder zu viele laufende Übertragungen.",
        );
      this.preparingFiles += count;
      reserved = count;
      const files: Entry[] = [];
      const add = async (path: string) => {
        const file = await store.file(inventory.recording, path);
        files.push(
          fileEntrySchema.parse({
            path,
            bytes: file.size,
            hash: await fileSha256(file),
          }),
        );
      };
      await add("recording.json");
      for (const track of inventory.tracks) {
        const path = `tracks/${track.trackId}`;
        if (tracks.delete(track.trackId)) await add(`${path}/track.json`);
        await add(`${path}/${track.epochId}/epoch.json`);
      }
      for (const file of auxiliary) {
        if (file.issue && !inventory.issues.includes(file.issue))
          throw new Error(
            "Zusatzmetadaten haben sich verändert. Bestand erneut prüfen.",
          );
        await add(file.path);
      }
      for (const segment of inventory.segments) {
        const path = `tracks/${segment.trackId}/${segment.epochId}/${segment.fileName}`;
        files.push(
          fileEntrySchema.parse({
            path,
            bytes: segment.byteLength,
            hash: segment.sha256,
          }),
        );
        await add(path.replace(/\.(mp4|wav)$/, ".segment.json"));
      }
      try {
        const bytes = await store.fileBytes(
          inventory.recording,
          "completion.json",
        );
        let complete;
        try {
          complete = completionSchema.safeParse(
            JSON.parse(new TextDecoder().decode(bytes)),
          );
        } catch {
          /* An interrupted close can leave empty or invalid JSON. */
        }
        if (
          complete?.success &&
          complete.data.recordingId === inventory.recording.recordingId &&
          complete.data.participantId === inventory.recording.participantId
        ) {
          files.push(
            fileEntrySchema.parse({
              path: "completion.json",
              bytes: bytes.byteLength,
              hash: await sha256(bytes),
            }),
          );
        } else if (inventory.complete)
          throw new Error(
            "Aufnahmeabschluss wurde nach der Prüfung verändert. Originale bleiben erhalten.",
          );
      } catch (error) {
        if (
          (error as DOMException).name !== "NotFoundError" ||
          inventory.complete
        )
          throw error;
      }
      storageActivity(store.root)?.check();
      this.reserveTransfer();
      const transfer: Transfer = {
        id: crypto.randomUUID(),
        peerId,
        recording: inventory.recording,
        files,
        count: files.length,
        total: files.reduce((n, f) => n + f.bytes, 0),
        bytes: 0,
        completeRecording: inventory.complete,
        direction: "send",
        state: "offered",
        index: 0,
        releaseOriginals,
      };
      if (this.mesh.remotes.get(peerId) !== remote || !this.admitted(remote))
        throw new Error(
          "Dateiverbindung wurde während des Angebots ersetzt. Erneut versuchen.",
        );
      offeredId = transfer.id;
      this.transfers.set(transfer.id, transfer);
      this.preparingFiles -= reserved;
      reserved = 0;
      this.connections.set(transfer.id, remote);
      this.sendingStore.set(transfer.id, store);
      this.changed();
      this.control(remote, {
        type: "offer",
        id: transfer.id,
        recording: transfer.recording,
        count: transfer.count,
        total: transfer.total,
        complete: inventory.complete,
      });
      for (let i = 0; i < files.length; i += 8) {
        await storageActivity(store.root)!.step("Dateiinventar senden", () =>
          this.drain(remote.control!),
        );
        if (transfer.state === "error") throw new Error("Angebot abgebrochen.");
        this.control(remote, {
          type: "page",
          id: transfer.id,
          files: files.slice(i, i + 8),
        });
      }
      this.control(remote, { type: "offer-end", id: transfer.id });
      return transfer;
    } catch (error) {
      if (offeredId) this.error(offeredId, error);
      releaseOriginals();
      throw error;
    } finally {
      this.preparingFiles -= reserved;
    }
  }
  private async onControl(remote: Remote, data: unknown) {
    if (typeof data !== "string" || data.length > 16_384)
      throw new Error("Ungültige Transfernachricht.");
    const message = controlSchema.parse(JSON.parse(data));
    if (message.type === "offer") {
      const active = [...this.transfers.values()].filter(
        (t) =>
          t.peerId === remote.id &&
          t.direction === "receive" &&
          !["done", "error"].includes(t.state),
      );
      if (active.length >= 3) throw new Error("Zu viele Übernahmeangebote.");
      if (this.transfers.has(message.id))
        throw new Error("Doppelte Transferidentität.");
      this.reserveTransfer();
      const fits = this.makeManifestSpace(message.count);
      this.transfers.set(message.id, {
        ...message,
        peerId: remote.id,
        files: [],
        bytes: 0,
        direction: "receive",
        state: "offering",
        completeRecording: message.complete,
        index: 0,
      });
      this.connections.set(message.id, remote);
      if (fits) this.changed();
      else
        this.error(
          message.id,
          "Zu viele große Dateiinventare. Angebot später erneut freigeben.",
        );
      return;
    }
    const transfer = this.transfers.get(message.id);
    if (!transfer || transfer.peerId !== remote.id)
      throw new Error("Transfer ist nicht freigegeben.");
    if (transfer.state === "done" || transfer.state === "error") return;
    if (message.type === "page") {
      if (
        transfer.direction !== "receive" ||
        transfer.state !== "offering" ||
        transfer.files.length + message.files.length > transfer.count
      )
        throw new Error("Ungültiges Dateiinventar.");
      transfer.files.push(...message.files);
      return;
    }
    if (message.type === "offer-end") {
      if (
        transfer.direction !== "receive" ||
        transfer.state !== "offering" ||
        transfer.files.length !== transfer.count ||
        transfer.files.reduce((n, f) => n + f.bytes, 0) !== transfer.total ||
        new Set(transfer.files.map((f) => f.path)).size !== transfer.count
      )
        throw new Error("Unvollständiges Dateiinventar.");
      transfer.state = "offered";
      this.changed();
      this.dispatchEvent(new CustomEvent("offered", { detail: transfer }));
      return;
    }
    if (message.type === "cancel") {
      this.error(transfer.id, message.reason, false);
      return;
    }
    if (message.type === "get") {
      if (
        transfer.direction !== "send" ||
        message.index >= transfer.files.length
      )
        throw new Error("Dateianfrage nicht erlaubt.");
      if (this.serving.has(remote))
        throw new Error("Eine Datei wird bereits übertragen.");
      this.serving.add(remote);
      // Never block the control channel while paused: CANCEL/receipts must remain deliverable.
      void this.sendFile(remote, transfer, message.index)
        .catch((error) => {
          this.error(transfer.id, error);
        })
        .finally(() => this.serving.delete(remote));
      return;
    }
    if (message.type === "stored") {
      const file = transfer.files[message.index];
      if (transfer.direction !== "send" || !file || file.hash !== message.hash)
        throw new Error("Ungültige Empfangsbestätigung.");
      if (!this.receipts.has(transfer.id))
        this.receipts.set(transfer.id, new Set());
      const receipts = this.receipts.get(transfer.id)!;
      if (receipts.has(message.index)) return;
      receipts.add(message.index);
      transfer.index = Math.max(transfer.index, message.index + 1);
      transfer.bytes += file.bytes;
      this.changed();
      return;
    }
    if (message.type === "complete") {
      if (
        transfer.direction !== "send" ||
        this.receipts.get(transfer.id)?.size !== transfer.count
      )
        throw new Error("Abschluss ohne vollständige Speicherbestätigungen.");
      transfer.state = "done";
      transfer.bytes = transfer.total;
      this.sendingStore.delete(transfer.id);
      this.receipts.delete(transfer.id);
      this.connections.delete(transfer.id);
      transfer.releaseOriginals?.();
      this.changed();
      this.dispatchEvent(new CustomEvent("sent", { detail: transfer }));
    }
  }
  async accept(id: string, store: LocalStore) {
    const transfer = this.transfers.get(id);
    if (
      !transfer ||
      transfer.direction !== "receive" ||
      transfer.state !== "offered"
    )
      throw new Error("Angebot ist nicht bereit.");
    if (
      [...this.transfers.values()].some(
        (t) =>
          t.direction === "receive" &&
          ["transferring", "paused", "verifying"].includes(t.state),
      )
    )
      throw new Error("Zuerst die laufende Übernahme abschließen.");
    this.receivingStore.set(id, store);
    transfer.state = "verifying";
    this.changed();
    try {
      await this.withStore(
        store,
        transfer.recording,
        "Übernahme vorbereiten",
        async (store) => {
          transfer.releaseOriginals = await holdOriginals(
            transfer.recording,
            storageActivity(store.root)?.signal,
          );
          await store.preflight();
          const archived = await store.catalogFor(transfer.recording);
          const archivedByPath =
            archived?.type === "archive"
              ? new Map(archived.originals.map((file) => [file.path, file]))
              : undefined;
          if (
            archived?.type === "archive" &&
            archived.inventory.complete &&
            transfer.completeRecording &&
            transfer.files.length === archived.originals.length &&
            transfer.files.every((file) => {
              const original = archivedByPath?.get(file.path);
              return (
                original?.bytes === file.bytes && original.hash === file.hash
              );
            })
          ) {
            const remote = this.mesh.remotes.get(transfer.peerId)!;
            // Retry after the guest missed the final ACK: verified cutter files
            // prove the originals without recreating already-cleared staging data.
            for (let index = 0; index < transfer.files.length; index++) {
              await this.drain(remote.control!);
              if ((transfer.state as Transfer["state"]) === "error") return;
              this.control(remote, {
                type: "stored",
                id,
                index,
                hash: transfer.files[index].hash,
              });
            }
            this.control(remote, { type: "complete", id });
            transfer.state = "done";
            transfer.bytes = transfer.total;
            this.receivingStore.delete(id);
            this.connections.delete(id);
            transfer.releaseOriginals?.();
            this.changed();
            this.dispatchEvent(new Event("received"));
            return;
          }
          await this.next(transfer, store);
        },
      );
    } catch (error) {
      this.error(id, error);
      throw error;
    }
  }
  cancel(id: string) {
    this.error(
      id,
      "Übernahme angehalten. Gespeicherter Bestand bleibt erhalten.",
    );
  }
  private async next(transfer: Transfer, store: LocalStore) {
    const remote = this.mesh.remotes.get(transfer.peerId)!;
    while (
      transfer.index < transfer.files.length &&
      transfer.state !== "error"
    ) {
      const item = transfer.files[transfer.index];
      try {
        const file = await store.file(transfer.recording, item.path);
        if (file.size === 0 && item.bytes !== 0)
          throw new DOMException(
            "Uncommitted empty placeholder",
            "NotFoundError",
          );
        if (file.size !== item.bytes || (await fileSha256(file)) !== item.hash)
          throw new Error(
            `Dateikonflikt: ${item.path}. Bitte anderen Empfangsordner wählen; Original bleibt erhalten.`,
          );
        if ((transfer.state as Transfer["state"]) === "error") return;
        this.control(remote, {
          type: "stored",
          id: transfer.id,
          index: transfer.index,
          hash: item.hash,
        });
        transfer.bytes += item.bytes;
        transfer.index++;
        this.changed();
        continue;
      } catch (error) {
        if ((error as DOMException).name !== "NotFoundError") throw error;
      }
      if ((transfer.state as Transfer["state"]) === "error") return;
      transfer.state = this.canTransfer(remote.id) ? "transferring" : "paused";
      this.changed();
      this.control(remote, {
        type: "get",
        id: transfer.id,
        index: transfer.index,
      });
      return;
    }
    if (transfer.state === "error") return;
    transfer.state = "verifying";
    this.changed();
    // A complete byte inventory is distinct from an originally partial recording.
    const inventory = await store.scan(
      transfer.recording.recordingId,
      transfer.recording.participantId,
    );
    if (transfer.completeRecording && !inventory.complete)
      throw new Error(
        `Empfangener Bestand ist noch nicht vollständig: ${inventory.issues.join(" · ")}`,
      );
    // Files can change between their individual receipts and the final scan.
    // Prove the offered bytes again before the sender may retire originals.
    for (const item of transfer.files) {
      if ((transfer.state as Transfer["state"]) === "error") return;
      const file = await store.file(transfer.recording, item.path);
      if (file.size !== item.bytes || (await fileSha256(file)) !== item.hash)
        throw new Error(`Empfangsdatei wurde verändert: ${item.path}.`);
    }
    if ((transfer.state as Transfer["state"]) === "error") return;
    this.control(remote, { type: "complete", id: transfer.id });
    transfer.state = "done";
    this.receivingStore.delete(transfer.id);
    this.connections.delete(transfer.id);
    transfer.releaseOriginals?.();
    this.changed();
    this.dispatchEvent(new Event("received"));
  }
  private async allowed(transfer: Transfer, remote: Remote) {
    while (!this.canTransfer(remote.id)) {
      if (
        transfer.state === "error" ||
        !this.admitted(remote) ||
        remote.files?.readyState !== "open"
      )
        throw new Error("Übertragung unterbrochen.");
      if (transfer.state !== "paused") {
        transfer.state = "paused";
        this.changed();
      }
      await new Promise((resolve) => setTimeout(resolve, 250));
    }
    if (transfer.state === "error" || !this.admitted(remote))
      throw new Error("Übertragung angehalten.");
    if (transfer.state !== "transferring") {
      transfer.state = "transferring";
      this.changed();
    }
  }
  private async drain(channel: RTCDataChannel) {
    if (channel.readyState !== "open")
      throw new Error("Dateikanal geschlossen.");
    if (channel.bufferedAmount < 512 * 1024) return;
    channel.bufferedAmountLowThreshold = 128 * 1024;
    await new Promise<void>((resolve, reject) => {
      const cleanup = () => {
        clearTimeout(timer);
        channel.removeEventListener("bufferedamountlow", low);
        channel.removeEventListener("close", close);
      };
      const low = () => {
          cleanup();
          resolve();
        },
        close = () => {
          cleanup();
          reject(new Error("Dateikanal geschlossen."));
        };
      const timer = setTimeout(() => {
        cleanup();
        reject(new Error("Dateikanal antwortet nicht."));
      }, 15_000);
      channel.addEventListener("bufferedamountlow", low);
      channel.addEventListener("close", close);
    });
  }
  private requireAdmission(remote: Remote) {
    if (!this.admitted(remote)) throw new Error("Raumverbindung unterbrochen.");
  }
  private async sendFile(remote: Remote, transfer: Transfer, index: number) {
    const channel = remote.files;
    if (!channel || channel.readyState !== "open")
      throw new Error("Dateikanal nicht bereit.");
    await this.allowed(transfer, remote);
    const item = transfer.files[index],
      file = await this.withStore(
        this.sendingStore.get(transfer.id)!,
        transfer.recording,
        "Originaldatei lesen",
        async (store) => {
          const file = await store.file(transfer.recording, item.path);
          if (
            file.size !== item.bytes ||
            (await fileSha256(file)) !== item.hash
          )
            throw new Error("Quelldatei hat sich geändert.");
          return file;
        },
      );
    await this.drain(channel);
    await this.allowed(transfer, remote);
    this.requireAdmission(remote);
    channel.send(JSON.stringify({ type: "begin", id: transfer.id, index }));
    const limit = Math.min(16_384, remote.pc.sctp?.maxMessageSize || 16_384);
    for (let offset = 0; offset < file.size; offset += limit) {
      await this.allowed(transfer, remote);
      await this.drain(channel);
      const chunk = await file.slice(offset, offset + limit).arrayBuffer();
      const rate = this.bytesPerSecond(remote.id);
      if (rate > 0) {
        const now = performance.now();
        const at = Math.max(now, this.nextSendAt);
        this.nextSendAt = at + (chunk.byteLength / rate) * 1000;
        if (at > now)
          await new Promise((resolve) => setTimeout(resolve, at - now));
      }
      await this.allowed(transfer, remote);
      this.requireAdmission(remote);
      channel.send(chunk);
    }
    await this.drain(channel);
    await this.allowed(transfer, remote);
    this.requireAdmission(remote);
    channel.send(JSON.stringify({ type: "end", id: transfer.id, index }));
  }
  private async onFile(remote: Remote, data: unknown) {
    if (typeof data === "string") {
      if (data.length > 1024) throw new Error("Dateimarker zu groß.");
      const marker = z
        .object({
          type: z.enum(["begin", "end"]),
          id: idSchema,
          index: z.number().int().nonnegative(),
        })
        .parse(JSON.parse(data));
      const transfer = this.transfers.get(marker.id);
      if (transfer?.state === "error") {
        this.discardedFiles.add(remote);
        return;
      }
      if (
        !transfer ||
        transfer.direction !== "receive" ||
        transfer.peerId !== remote.id ||
        !this.receivingStore.has(marker.id) ||
        transfer.index !== marker.index
      )
        throw new Error("Dateiübernahme nicht freigegeben.");
      const entry = transfer.files[marker.index];
      if (!entry)
        throw new Error("Datei gehört nicht zum vereinbarten Inventar.");
      if (marker.type === "begin") {
        if (this.incoming.has(remote.id))
          throw new Error("Überlappende Dateiübertragung.");
        const stream = new TransformStream<ArrayBuffer, ArrayBuffer>();
        const writer = stream.writable.getWriter();
        const cancel = new AbortController();
        this.discardedFiles.delete(remote);
        const committed = this.withStore(
          this.receivingStore.get(marker.id)!,
          transfer.recording,
          "Originaldatei speichern",
          (store) =>
            store.receiveStream(
              transfer.recording,
              entry,
              stream.readable,
              cancel.signal,
            ),
        );
        void committed.catch((error) => this.error(transfer.id, error));
        this.incoming.set(remote.id, {
          remote,
          id: marker.id,
          index: marker.index,
          writer,
          committed,
          abort: (reason) => {
            cancel.abort(reason);
            if (!stream.readable.locked)
              void stream.readable.cancel(reason).catch(() => undefined);
            void writer.abort(reason).catch(() => undefined);
          },
          bytes: 0,
        });
        return;
      }
      const incoming = this.incoming.get(remote.id);
      if (
        !incoming ||
        incoming.id !== marker.id ||
        incoming.index !== marker.index ||
        incoming.bytes !== entry.bytes
      )
        throw new Error("Datei ist unvollständig.");
      transfer.state = "verifying";
      this.changed();
      await incoming.writer.close();
      await incoming.committed;
      this.incoming.delete(remote.id);
      if ((transfer.state as Transfer["state"]) === "error") return;
      this.control(remote, {
        type: "stored",
        id: marker.id,
        index: marker.index,
        hash: entry.hash,
      });
      transfer.bytes += entry.bytes;
      transfer.index++;
      await this.withStore(
        this.receivingStore.get(marker.id)!,
        transfer.recording,
        "Empfang prüfen",
        (store) => this.next(transfer, store),
      );
      return;
    }
    if (!(data instanceof ArrayBuffer) || data.byteLength > 16_384)
      throw new Error("Ungültiger Dateiblock.");
    const incoming = this.incoming.get(remote.id);
    if (!incoming && this.discardedFiles.has(remote)) return;
    if (!incoming) throw new Error("Dateiblock ohne Anfang.");
    const transfer = this.transfers.get(incoming.id)!;
    incoming.bytes += data.byteLength;
    if (incoming.bytes > transfer.files[incoming.index].bytes)
      throw new Error("Datei überschreitet die freigegebene Größe.");
    try {
      await incoming.writer.write(data);
    } catch (error) {
      this.error(transfer.id, error);
    }
  }
}
