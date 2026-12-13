import {
  clockMappingSchema,
  clockObservationSchema,
  completionSchema,
  idSchema,
  inventorySchema,
  recordingMetaSchema,
  recordingEventSchema,
  segmentSchema,
  sessionManifestSchema,
  trackMetaSchema,
  type ClockMapping,
  type Completion,
  type Inventory,
  type RecordingMeta,
  type Segment,
  type SessionManifest,
  type TrackMeta,
} from "../../../../packages/protocol/src/index.js";
import {
  cameraGapIssue,
  captureClockIssue,
  coverageIssue,
  inventoryCoverage,
  takeCoverage,
  trackWindow,
} from "../../../../packages/protocol/src/coverage.js";
import { takePath } from "./layout.js";
import {
  inventoryFingerprintJson,
  canonicalFingerprintBytes,
  type InventoryFingerprintProfile,
} from "./inventory-fingerprint.js";
export {
  canonicalInventoryProfile,
  type InventoryFingerprintProfile,
} from "./inventory-fingerprint.js";
import { storageDeadline } from "./deadline.js";
import {
  storageActivity,
  storageStall,
  nativeHandle,
  type StorageActivity,
} from "./activity.js";

type ScannedInventory = Inventory & { incompleteRead?: true };
export type StoredInventory = ScannedInventory & {
  archive?: Catalog;
  transferredTo?: string;
};
export class UnfinishedRecordingUnavailableError extends Error {
  constructor() {
    super(
      "Der Aufnahmeordner enthält keinen offenen Originalbestand für diesen Take.",
    );
    this.name = "UnfinishedRecordingUnavailableError";
  }
}
export type Catalog = {
  formatVersion: 1;
  type: "archive" | "transfer";
  path: [string, string];
  inventory: Inventory;
  fingerprint: string;
  fingerprintProfile?: InventoryFingerprintProfile;
  files: ExportFile[];
  originals: { path: string; bytes: number; hash: string }[];
  metadataFiles?: { path: string; file: string; bytes: number; hash: string }[];
  destinationId?: string;
};
export type ExportFile = { name: string; bytes: number; chunks: string[] };
const CHUNK_BYTES = 16 * 1024 * 1024;
async function entriesOf(folder: FileSystemDirectoryHandle) {
  const entries: FileSystemHandle[] = [];
  for await (const entry of folder.values()) entries.push(entry);
  return entries;
}
export async function describeExportFile(
  folder: FileSystemDirectoryHandle,
  name: string,
): Promise<ExportFile> {
  return retrying(async () => {
    const file = await (await folder.getFileHandle(name)).getFile();
    const chunks: string[] = [];
    for (let offset = 0; offset < file.size; offset += CHUNK_BYTES)
      chunks.push(
        await sha256(
          await file.slice(offset, offset + CHUNK_BYTES).arrayBuffer(),
        ),
      );
    return { name, bytes: file.size, chunks };
  }, `Prüfen der Exportdatei ${name}`);
}
export async function verifyExportFiles(
  folder: FileSystemDirectoryHandle,
  files: ExportFile[],
) {
  for (const item of files) {
    if (
      !/^[a-zA-Z0-9_.-]+$/.test(item.name) ||
      item.name === "." ||
      item.name === ".."
    )
      throw new Error("Ungültiger Exportpfad.");
    const actual = await describeExportFile(folder, item.name);
    if (
      actual.bytes !== item.bytes ||
      JSON.stringify(actual.chunks) !== JSON.stringify(item.chunks)
    )
      throw new Error(
        `Exportdatei verändert oder unvollständig: ${item.name}.`,
      );
  }
}

function fitsTrackWindows(
  recording: RecordingMeta,
  timing: Completion["timing"],
) {
  return (
    recording.trackWindows?.every(
      (track) =>
        timing &&
        track.startMs >= timing.startMs &&
        track.stopMs <= timing.stopMs,
    ) ?? true
  );
}

function recordingLock(
  recording: Pick<RecordingMeta, "recordingId" | "participantId">,
) {
  return `localtake-original-${recording.recordingId}-${recording.participantId}`;
}
export async function holdOriginals(
  recording: RecordingMeta,
  signal?: AbortSignal,
): Promise<() => Promise<void>> {
  if (typeof navigator === "undefined" || !navigator.locks)
    return async () => {};
  return new Promise((resolve, reject) => {
    const held = navigator.locks.request(
      recordingLock(recording),
      { mode: "shared", signal },
      () =>
        new Promise<void>((release) =>
          resolve(async () => {
            release();
            await held;
          }),
        ),
    );
    void held.catch(reject);
  });
}
async function whenUnused(
  recording: RecordingMeta,
  action: () => Promise<void>,
) {
  if (typeof navigator === "undefined" || !navigator.locks) {
    await action();
    return true;
  }
  return navigator.locks.request(
    recordingLock(recording),
    { ifAvailable: true },
    async (lock) => {
      if (!lock) return false;
      await action();
      return true;
    },
  );
}

export const MAX_SEGMENT_BYTES = 256 * 1024 * 1024;
export const auxiliaryPath = /^(clocks|events)\/[a-f0-9-]{36}\.json$/;
type AuxiliaryFile = {
  path: string;
  file: File;
  data?: unknown;
  issue?: string;
};
export type StorageCheckProgress = {
  status: "started" | "finished" | "failed";
  stepMs: number;
  totalMs: number;
  check?: 1 | 2;
};
// Stores for the same selected handle share failures of optional cleanup.
// Do not keep issuing deletes to a native provider that stopped responding.
const cleanupStates = new WeakMap<
  FileSystemDirectoryHandle,
  { error: string; manual: boolean }
>();
const encoder = new TextEncoder();
// Chromium maps generic OS file errors to these names. On Windows they mostly
// mean another process (virus scanner, indexer, cloud sync) briefly holds the
// file, e.g. while the browser moves its .crswap file into place on close().
const TRANSIENT_ERRORS = [
  "InvalidStateError",
  "NotReadableError",
  "NoModificationAllowedError",
];
export const retryPolicy = { delays: [50, 150, 400, 1000, 2000] };
export const transientFileError = (error: unknown) =>
  TRANSIENT_ERRORS.includes((error as DOMException)?.name);
// Every retried operation is idempotent: originals are content-addressed and
// verified, so a repeated write either completes or detects a conflict.
export async function retrying<T>(
  operation: () => Promise<T>,
  label: string,
): Promise<T> {
  for (let attempt = 0; ; attempt++) {
    try {
      return await operation();
    } catch (error) {
      if (!transientFileError(error)) throw error;
      if (attempt >= retryPolicy.delays.length)
        throw new Error(
          `${label}: Datei blieb nach ${attempt + 1} Versuchen gesperrt (${(error as DOMException).name}). Häufig greifen Virenscanner, Indexdienst oder Cloud-Sync gleichzeitig auf den Aufnahmeordner zu.`,
          { cause: error },
        );
      await new Promise((resolve) =>
        setTimeout(resolve, retryPolicy.delays[attempt]),
      );
    }
  }
}
// File objects are snapshots. Native folders can briefly expose stale snapshots
// after close (notably on external disks). Retry reads with a fresh handle/File;
// never treat a failed read as permission to replace an existing original.
export function readStableFile(
  dir: FileSystemDirectoryHandle,
  name: string,
  maxBytes = MAX_SEGMENT_BYTES,
) {
  return retrying(async () => {
    const file = await (await dir.getFileHandle(name)).getFile();
    if (file.size > maxBytes)
      throw new Error("Datei überschreitet das Segmentbudget.");
    const bytes = await file.arrayBuffer();
    return { file, bytes };
  }, `Lesen von ${name}`);
}
export async function sha256(bytes: ArrayBuffer): Promise<string> {
  return [...new Uint8Array(await crypto.subtle.digest("SHA-256", bytes))]
    .map((v) => v.toString(16).padStart(2, "0"))
    .join("");
}
export async function fileSha256(file: Blob) {
  const hash = incrementalSha256.create();
  const reader = file.stream().getReader();
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) return bytesToHex(hash.digest());
      hash.update(value);
    }
  } finally {
    reader.releaseLock();
  }
}
// Recorder workers own their paths for one take. Cache directory handles only;
// file snapshots and durability checks always remain fresh. Bound retained IPC handles.
class WriterDirectories {
  constructor(private readonly progress?: StorageWriteProgress) {}
  private report(stage?: string) {
    try {
      this.progress?.(stage);
    } catch {
      /* Diagnostic only. */
    }
  }
  private readonly children = new WeakMap<
    FileSystemDirectoryHandle,
    Map<string, Promise<FileSystemDirectoryHandle>>
  >();
  private readonly recent = new Map<
    Promise<FileSystemDirectoryHandle>,
    () => void
  >();
  get(parent: FileSystemDirectoryHandle, name: string, create: boolean) {
    let entries = this.children.get(parent);
    if (!entries) {
      entries = new Map();
      this.children.set(parent, entries);
    }
    let result = entries.get(name);
    if (result) {
      const remove = this.recent.get(result)!;
      this.recent.delete(result);
      this.recent.set(result, remove);
      return result;
    }
    this.report(`Ordner ${name} öffnen`);
    result = retrying(
      () => parent.getDirectoryHandle(name, { create }),
      `Ordner ${name}`,
    );
    entries.set(name, result);
    const pending = result;
    const remove = () => {
      if (entries.get(name) === pending) entries.delete(name);
    };
    this.recent.set(result, remove);
    if (this.recent.size > 64) {
      const [oldest, drop] = this.recent.entries().next().value!;
      drop();
      this.recent.delete(oldest);
    }
    void result.then(
      () => this.report(),
      () => {
        remove();
        this.recent.delete(pending);
        this.report();
      },
    );
    return result;
  }
}

export type StorageWriteProgress = (stage?: string) => void;
type LocalStoreOptions = {
  cacheDirectories?: boolean;
  onWriteProgress?: StorageWriteProgress;
};

// Separate from the immutable-file lock: a scan must never publish a receipt
// while a recorder is still inside the journal/media/receipt transaction.
async function segmentTransaction<T>(
  dir: FileSystemDirectoryHandle,
  fileName: string,
  action: () => Promise<T>,
  ifAvailable = false,
): Promise<T | undefined> {
  const locks = typeof navigator === "undefined" ? undefined : navigator.locks;
  if (typeof isSecureContext !== "undefined" && !locks)
    throw new Error("Sicherer Dateizugriff benötigt die Web Locks API.");
  return locks
    ? locks.request(
        `localtake-segment-${dir.name}-${fileName}`,
        ifAvailable
          ? { ifAvailable: true }
          : { signal: storageActivity(dir)?.signal },
        (lock) => (lock ? action() : undefined),
      )
    : action();
}

function checkSegmentContext(
  segment: Segment,
  recording: RecordingMeta,
  track: TrackMeta,
) {
  const [sequence, start] = segment.fileName.split("_");
  if (
    segment.recordingId !== recording.recordingId ||
    segment.participantId !== recording.participantId ||
    !recording.trackIds.includes(track.trackId) ||
    segment.trackId !== track.trackId ||
    segment.epochId !== track.epochId ||
    segment.clockMappingId !== track.clock.id ||
    Number(sequence) !== segment.sequence ||
    Number(start?.split("us.")[0]) !== segment.mediaStartUs ||
    !segment.fileName.endsWith(track.kind === "audio" ? ".wav" : ".mp4")
  )
    throw new Error("Segmentidentität stimmt nicht.");
}

export async function directory(
  root: FileSystemDirectoryHandle,
  parts: string[],
  create = false,
  cache?: WriterDirectories,
) {
  let current = root;
  for (const part of parts) {
    if (!/^[a-zA-Z0-9_.-]+$/.test(part) || part === "." || part === "..")
      throw new Error("Ungültiger Dateipfad.");
    const parent = current;
    current = await (cache
      ? cache.get(parent, part, create)
      : retrying(
          () => parent.getDirectoryHandle(part, { create }),
          `Ordner ${part}`,
        ));
  }
  return current;
}
async function readJson(
  dir: FileSystemDirectoryHandle,
  name: string,
  maxBytes = 16 * 1024 * 1024,
): Promise<unknown> {
  const { file, bytes } = await readStableFile(dir, name, maxBytes);
  if (file.size > maxBytes) throw new Error("Metadaten zu groß.");
  return JSON.parse(new TextDecoder().decode(bytes));
}
async function existingFile(
  dir: FileSystemDirectoryHandle,
  name: string,
): Promise<File | null> {
  try {
    return await (await dir.getFileHandle(name)).getFile();
  } catch (error) {
    if ((error as DOMException).name === "NotFoundError") return null;
    throw error;
  }
}
export async function writeImmutable(
  dir: FileSystemDirectoryHandle,
  name: string,
  bytes: ArrayBuffer,
  progress?: StorageWriteProgress,
  allowEmptyEvidence = false,
): Promise<string> {
  if (!/^[a-zA-Z0-9_.-]+$/.test(name) || name === "." || name === "..")
    throw new Error("Ungültiger Dateiname.");
  if (!bytes.byteLength && !allowEmptyEvidence)
    throw new Error("Leere Dateien sind kein gültiger Aufnahmebestand.");
  const stage = (value?: string) => {
    try {
      progress?.(value ? `${name}: ${value}` : undefined);
    } catch {
      /* Diagnostics must not affect a write. */
    }
  };
  stage("Dateisperre");
  try {
    return await withOriginalFileLock(dir, name, () =>
      writeLocked(dir, name, bytes, stage),
    );
  } finally {
    stage();
  }
}
function withOriginalFileLock<T>(
  dir: FileSystemDirectoryHandle,
  name: string,
  write: () => Promise<T>,
): Promise<T> {
  // UUID directory names make this lock common to tabs and workers for the same original.
  const locks = typeof navigator === "undefined" ? undefined : navigator.locks;
  if (typeof isSecureContext !== "undefined" && !locks)
    throw new Error("Sicherer Dateizugriff benötigt die Web Locks API.");
  return locks
    ? locks.request(
        `localtake-file-${dir.name}-${name}`,
        { signal: storageActivity(dir)?.signal },
        write,
      )
    : write();
}
async function writeLocked(
  dir: FileSystemDirectoryHandle,
  name: string,
  bytes: ArrayBuffer,
  stage: StorageWriteProgress,
): Promise<string> {
  stage("Prüfsumme berechnen");
  const hash = await sha256(bytes);
  return retrying(async () => {
    stage("Vorhandene Datei prüfen");
    const existing = await existingFile(dir, name);
    // getFileHandle(create:true) may leave an empty placeholder after a crash or a
    // failed close. Only a recovered auxiliary placeholder may be copied empty;
    // it remains evidence of missing metadata, never a valid media file.
    // Non-empty originals remain immutable.
    if (existing && existing.size > 0) {
      if (
        existing.size === bytes.byteLength &&
        (await sha256((await readStableFile(dir, name)).bytes)) === hash
      )
        return hash;
      throw new Error(
        `Dateikonflikt: ${name}. Vorhandene Daten bleiben erhalten.`,
      );
    }
    stage("Datei anlegen");
    const handle = await dir.getFileHandle(name, { create: true });
    stage("Schreibstream öffnen");
    const writable = await handle.createWritable();
    try {
      stage("Schreiben");
      await writable.write(bytes);
      stage("Schließen");
      await writable.close();
    } catch (error) {
      stage("Schreibstream abbrechen");
      await writable.abort().catch(() => undefined);
      throw error;
    }
    stage("Zurücklesen und prüfen");
    const { file: saved, bytes: savedBytes } = await readStableFile(dir, name);
    if (saved.size !== bytes.byteLength || (await sha256(savedBytes)) !== hash)
      throw new Error(`Speicherprüfung fehlgeschlagen: ${name}`);
    return hash;
  }, `Speichern von ${name}`);
}
export async function writeJson(
  dir: FileSystemDirectoryHandle,
  name: string,
  value: unknown,
  progress?: StorageWriteProgress,
) {
  return writeImmutable(
    dir,
    name,
    encoder.encode(JSON.stringify(value, null, 2)).buffer,
    progress,
  );
}
// Media and segment receipts always go through writeImmutable. An open
// recorder appends track information through reviseRecording.
export async function replaceJson(
  dir: FileSystemDirectoryHandle,
  name: string,
  value: unknown,
) {
  if (!/^[a-zA-Z0-9_.-]+\.json$/.test(name))
    throw new Error("Ungültiger Metadatenpfad.");
  await retrying(async () => {
    const writable = await (
      await dir.getFileHandle(name, { create: true })
    ).createWritable();
    try {
      await writable.write(encoder.encode(JSON.stringify(value, null, 2)));
      await writable.close();
    } catch (error) {
      await writable.abort().catch(() => undefined);
      throw error;
    }
  }, `Speichern von ${name}`);
}
export async function inventoryFingerprint(
  inventory: Inventory,
  profile?: InventoryFingerprintProfile,
) {
  const bytes = encoder.encode(inventoryFingerprintJson(inventory, profile));
  if (profile && bytes.byteLength > canonicalFingerprintBytes)
    throw new Error("Inventarfingerprint überschreitet das Prüfbudget.");
  return sha256(bytes.buffer);
}
export class LocalStore {
  private readonly writerDirectories?: WriterDirectories;
  private readonly cleanupState: { error: string; manual: boolean };
  get pendingError() {
    return storageStall(this.root);
  }
  private available() {
    if (this.pendingError) throw this.pendingError;
  }
  withActivity(activity: StorageActivity): this {
    // Share receipts, diagnostics and test/fault overrides, but never reuse
    // cached unguarded directory handles from a recorder's writer cache.
    return Object.defineProperties(Object.create(this), {
      root: { value: activity.directory(this.root) },
      writerDirectories: { value: undefined },
    });
  }
  get cleanupError() {
    return this.cleanupState.error;
  }
  get cleanupWarning() {
    if (this.cleanupState.manual)
      return "Automatisches Aufräumen ist auf Android vorläufig deaktiviert. Testdaten unter „temp“ und bereits übertragene Originale bleiben lokal erhalten. Bitte bei Bedarf manuell aufräumen.";
    return this.cleanupError
      ? "Testdateien konnten nicht entfernt werden. Automatisches Aufräumen ist pausiert; Testdaten unter „temp“ und bereits übertragene Originale bleiben lokal erhalten. Bitte bei Bedarf manuell aufräumen."
      : "";
  }
  get cleanupPaused() {
    return this.cleanupState.manual || !!this.cleanupError;
  }
  noteCleanupFailure(error: unknown) {
    this.cleanupState.error = (
      error instanceof Error ? `${error.name}: ${error.message}` : String(error)
    ).slice(0, 1000);
  }
  readonly scanIssues: string[] = [];
  // Device checks that a crash left behind; hidden from the archive.
  readonly leftoverChecks: { recordingId: string; createdAt: string }[] = [];
  private addScanIssue(message: string) {
    if (!this.scanIssues.includes(message)) this.scanIssues.push(message);
  }
  constructor(
    readonly root: FileSystemDirectoryHandle,
    readonly area: "local" | "temp" = "local",
    private readonly options: LocalStoreOptions = {},
  ) {
    if (options.cacheDirectories)
      this.writerDirectories = new WriterDirectories(options.onWriteProgress);
    let state = cleanupStates.get(root);
    if (!state) {
      state = {
        error: "",
        // A stalled native delete cannot be cancelled by a JS timeout and can
        // obstruct later Android folder access. Keep native files, avoid calls.
        manual:
          typeof navigator !== "undefined" &&
          /Android/i.test(navigator.userAgent || ""),
      };
      cleanupStates.set(root, state);
    }
    this.cleanupState = state;
  }
  async preflight(
    onProgress?: (stage: string, progress: StorageCheckProgress) => void,
  ): Promise<void> {
    this.available();
    // Chrome and Edge on Windows are limited to 260 characters per path. Write
    // at the full depth and name length of a real segment receipt; the probe
    // folder has a UUID's length but not its form, so archive scans skip it.
    // temp is one character shorter than local; the extra probe character also
    // checks the real local path budget (including long transfer receipts).
    const probe = `probe-${crypto.randomUUID().replace(/-/g, "").slice(0, 31)}`;
    let stage = "Schreibfreigabe prüfen";
    const started = performance.now();
    let cancelled: unknown;
    let base: FileSystemDirectoryHandle | undefined;
    let verified = false;
    const pending = new Set<Promise<unknown>>();
    const paths = new WeakMap<FileSystemDirectoryHandle, string>();
    paths.set(this.root, "");
    const removals = new Map<
      string,
      { parent: FileSystemDirectoryHandle; name: string }
    >();
    try {
      await storageDeadline(
        async (signal) => {
          let pathCheck: 1 | 2 | undefined;
          const active = () => {
            signal.throwIfAborted();
            if (cancelled) throw cancelled;
          };
          const step = async <T>(
            label: string,
            operation: (signal: AbortSignal) => Promise<T>,
          ) => {
            active();
            stage = label;
            const stepStarted = performance.now();
            const report = (status: StorageCheckProgress["status"]) => {
              if (!signal.aborted && !cancelled)
                onProgress?.(label, {
                  status,
                  stepMs: Math.round(performance.now() - stepStarted),
                  totalMs: Math.round(performance.now() - started),
                  check: pathCheck,
                });
            };
            report("started");
            try {
              const result = await storageDeadline(
                (operationSignal) => {
                  const call = operation(operationSignal);
                  pending.add(call);
                  void call.then(
                    () => pending.delete(call),
                    () => pending.delete(call),
                  );
                  return call;
                },
                `Schreibprüfung für „${this.root.name}“ (${label})`,
                15_000,
                signal,
              );
              report("finished");
              return result;
            } catch (error) {
              report("failed");
              if (
                signal.aborted ||
                (error as Error)?.name === "StorageTimeoutError"
              )
                cancelled = error;
              throw error;
            }
          };
          const folder = async (
            root: FileSystemDirectoryHandle,
            parts: string[],
          ) => {
            let current = root;
            for (const part of parts) {
              const parent = current;
              current = await step("Prüfordner anlegen", () =>
                retrying(() => {
                  active();
                  return parent.getDirectoryHandle(part, { create: true });
                }, "Prüfordner anlegen"),
              );
              const path = `${paths.get(parent) || ""}/${part}`;
              paths.set(current, path);
              if (parts[0] === probe)
                removals.set(path, { parent, name: part });
            }
            return current;
          };
          const writeProbe = async (
            dir: FileSystemDirectoryHandle,
            name: string,
          ) => {
            const bytes = encoder.encode(
              JSON.stringify({ check: "localtake-write-read", at: Date.now() }),
            ).buffer;
            await retrying(async () => {
              const file = await step("Prüfdatei anlegen", () =>
                dir.getFileHandle(name, { create: true }),
              );
              removals.set(`${paths.get(dir)}/${name}`, { parent: dir, name });
              const writable = await step("Schreibstream öffnen", () =>
                file.createWritable(),
              );
              let closed = false;
              try {
                await step("Prüfdatei schreiben", () => writable.write(bytes));
                await step("Prüfdatei schließen", () => writable.close());
                closed = true;
              } finally {
                if (!closed) void writable.abort().catch(() => undefined);
              }
              const savedHandle = await step("Prüfdatei zurücklesen", () =>
                dir.getFileHandle(name),
              );
              const saved = await step("Prüfdatei zurücklesen", () =>
                savedHandle.getFile(),
              );
              if (saved.size !== bytes.byteLength)
                throw new Error(
                  "Die Größe der zurückgelesenen Prüfdatei stimmt nicht.",
                );
              const actual = await step("Prüfdatei zurücklesen", () =>
                saved.arrayBuffer(),
              );
              if ((await sha256(actual)) !== (await sha256(bytes)))
                throw new Error(
                  "Die zurückgelesene Prüfdatei stimmt nicht mit den geschriebenen Daten überein.",
                );
            }, "Prüfdatei schreiben und lesen");
          };
          try {
            const locks =
              typeof navigator === "undefined" ? undefined : navigator.locks;
            if (typeof isSecureContext !== "undefined" && !locks)
              throw new Error(
                "Sicherer Dateizugriff benötigt die Web Locks API.",
              );
            if (locks)
              await step("Dateisperre prüfen", (lockSignal) =>
                locks.request(
                  `localtake-probe-${probe}`,
                  { signal: lockSignal },
                  async () => {},
                ),
              );
            if (
              this.root.queryPermission &&
              (await step("Schreibfreigabe prüfen", () =>
                this.root.queryPermission({ mode: "readwrite" }),
              )) !== "granted"
            )
              throw new Error(
                `Speicherordner „${this.root.name}“ ist nicht freigegeben. Bitte „Ordner freigeben“ bestätigen.`,
              );
            base = await folder(this.root, ["temp"]);
            pathCheck = 1;
            const dir = await folder(base, [
              probe,
              crypto.randomUUID(),
              "tracks",
              crypto.randomUUID(),
              crypto.randomUUID(),
            ]);
            await writeProbe(dir, "000000_000000000000us.segment.json");
            pathCheck = 2;
            const receipts = await folder(base, [
              probe,
              crypto.randomUUID(),
              "metadata",
              "transfers",
            ]);
            await writeProbe(
              receipts,
              `${crypto.randomUUID()}-${"0".repeat(64)}.json`,
            );
          } catch (error) {
            if (
              (error as Error)?.name === "StorageTimeoutError" ||
              signal.aborted
            )
              throw error;
            const hint =
              typeof navigator !== "undefined" &&
              /Windows/.test(navigator.userAgent)
                ? " Unter Windows kann der Pfad zu lang sein; bitte einen kurzen Basispfad wie C:\\LocalTake wählen."
                : " Bitte die Zugriffsrechte prüfen oder einen anderen Ordner im internen Speicher wählen.";
            throw new Error(
              `Schreibprüfung für „${this.root.name}“ fehlgeschlagen (${stage}): ${error instanceof Error ? error.message : String(error)}.${hint}`,
              { cause: error },
            );
          }
          signal.throwIfAborted();
          verified = true;
        },
        () =>
          `Gesamte Schreibprüfung für „${this.root.name}“ (zuletzt: ${stage})`,
        90_000,
      );
    } finally {
      if (base && !this.cleanupPaused) {
        const label = "Prüfdateien entfernen";
        const cleanupStarted = performance.now();
        const report = (status: StorageCheckProgress["status"]) => {
          // A failed write must keep its original stage and error. Optional
          // cleanup cannot replace it or update the UI after failure.
          if (verified)
            onProgress?.(label, {
              status,
              stepMs: Math.round(performance.now() - cleanupStarted),
              totalMs: Math.round(performance.now() - started),
            });
        };
        const cleanup = async () => {
          report("started");
          try {
            await storageDeadline(async (signal) => {
              // Delete only the entries created by this probe, children first.
              // Native Android providers can stall recursive directory removal.
              for (const { parent, name } of [...removals.values()].reverse())
                await retrying(async () => {
                  signal.throwIfAborted();
                  try {
                    // This optional deletion targets only our known probe and
                    // has its own deadline/cleanup pause. It must not block a
                    // successfully verified folder behind the activity gate.
                    await nativeHandle(parent).removeEntry(name);
                  } catch (error) {
                    if ((error as DOMException).name !== "NotFoundError")
                      throw error;
                  }
                }, `Aufräumen von ${probe}`);
            }, `Aufräumen für „${this.root.name}“ (${label})`);
            report("finished");
          } catch (error) {
            this.noteCleanupFailure(error);
            report("failed");
          }
        };
        // Close and byte/hash readback are required. Removing a successfully
        // verified probe is optional and has its own 15-second budget. A write
        // failure is returned immediately, even if cleanup also fails or stalls.
        if (verified) await cleanup();
        else {
          // The deadline cancels our wait, not the browser's native operation.
          // Never queue deletion against a still-open write/close operation.
          void Promise.allSettled([...pending]).then(cleanup);
        }
      }
    }
  }
  // Device checks are recorded like real takes (same path length) and removed
  // afterwards. Only folders whose every participant is marked as a check go.
  async removeCheck(recordingId: string, verify = true, signal?: AbortSignal) {
    this.available();
    signal?.throwIfAborted();
    idSchema.parse(recordingId);
    const base = await directory(this.root, [this.area]);
    if (verify) {
      const take = await directory(base, [recordingId]);
      for await (const entry of take.values()) {
        if (entry.kind !== "directory")
          throw new Error("Keine reine Prüfaufnahme.");
        const meta = recordingMetaSchema.parse(
          await readJson(entry as FileSystemDirectoryHandle, "recording.json"),
        );
        if (meta.purpose !== "check")
          throw new Error("Keine reine Prüfaufnahme.");
      }
    }
    const remove = async (parent: FileSystemDirectoryHandle, name: string) => {
      signal?.throwIfAborted();
      const dir = await parent.getDirectoryHandle(name);
      for await (const entry of dir.values()) {
        signal?.throwIfAborted();
        if (entry.kind === "directory") await remove(dir, entry.name);
        else
          await retrying(() => {
            signal?.throwIfAborted();
            return dir.removeEntry(entry.name);
          }, "Prüfdatei entfernen");
      }
      await retrying(() => {
        signal?.throwIfAborted();
        return parent.removeEntry(name);
      }, `Aufräumen der Prüfaufnahme ${recordingId}`);
    };
    await remove(base, recordingId);
  }
  async participant(
    recordingId: string,
    participantId: string,
    create = false,
  ) {
    this.available();
    idSchema.parse(recordingId);
    idSchema.parse(participantId);
    return directory(
      this.root,
      [this.area, recordingId, participantId],
      create,
      this.writerDirectories,
    );
  }
  async initialize(meta: RecordingMeta) {
    recordingMetaSchema.parse(meta);
    await writeJson(
      await this.participant(meta.recordingId, meta.participantId, true),
      "recording.json",
      meta,
      this.options.onWriteProgress,
    );
  }
  async unfinishedRecording(
    request: Pick<
      RecordingMeta,
      "recordingId" | "participantId" | "roomId" | "sessionStartedAt"
    >,
  ): Promise<RecordingMeta> {
    const dir = await this.participant(
      request.recordingId,
      request.participantId,
    );
    const previous = recordingMetaSchema.parse(
      await readJson(dir, "recording.json"),
    );
    if (
      this.area !== "local" ||
      previous.purpose !== "recording" ||
      previous.recordingId !== request.recordingId ||
      previous.participantId !== request.participantId ||
      !request.roomId ||
      previous.roomId !== request.roomId ||
      !request.sessionStartedAt ||
      previous.sessionStartedAt !== request.sessionStartedAt ||
      previous.trackWindows ||
      (await existingFile(dir, "completion.json"))
    )
      throw new UnfinishedRecordingUnavailableError();
    return previous;
  }
  async reviseRecording(
    recording: RecordingMeta,
    change:
      | { add: string | readonly string[] }
      | { trackWindows: NonNullable<RecordingMeta["trackWindows"]> },
  ): Promise<RecordingMeta> {
    const previous = recordingMetaSchema.parse(recording);
    const additions =
      "add" in change
        ? typeof change.add === "string"
          ? [change.add]
          : change.add
        : [];
    if (
      this.area !== "local" ||
      previous.purpose !== "recording" ||
      previous.trackWindows ||
      ("add" in change &&
        (!additions.length ||
          new Set([...previous.trackIds, ...additions]).size !==
            previous.trackIds.length + additions.length))
    )
      throw new Error("Diese Aufnahmemetadaten können nicht erweitert werden.");
    const updated = recordingMetaSchema.parse(
      "add" in change
        ? { ...previous, trackIds: [...previous.trackIds, ...additions] }
        : { ...previous, trackWindows: change.trackWindows },
    );
    await this.replaceRecordingMetadata(previous, updated);
    return updated;
  }
  async restoreUnstartedExtension(
    recording: RecordingMeta,
    added: readonly string[],
  ) {
    const previous = recordingMetaSchema.parse(recording);
    const staged = recordingMetaSchema.parse({
      ...previous,
      trackIds: [...previous.trackIds, ...added],
    });
    if (
      this.area !== "local" ||
      previous.purpose !== "recording" ||
      previous.trackWindows ||
      !added.length ||
      new Set(staged.trackIds).size !== staged.trackIds.length
    )
      throw new Error(
        "Die ungestartete Spurerweiterung kann nicht zurückgenommen werden.",
      );
    await this.replaceRecordingMetadata(staged, previous);
    return previous;
  }
  private async replaceRecordingMetadata(
    previous: RecordingMeta,
    updated: RecordingMeta,
  ) {
    const dir = await this.participant(
      previous.recordingId,
      previous.participantId,
    );
    const name = "recording.json";
    const read = async () => {
      const { bytes } = await readStableFile(dir, name);
      return JSON.stringify(
        recordingMetaSchema.parse(JSON.parse(new TextDecoder().decode(bytes))),
      );
    };
    const wanted = JSON.stringify(updated);
    await withOriginalFileLock(dir, name, async () => {
      const stored = await read();
      if (
        (await existingFile(dir, "completion.json")) ||
        (stored !== wanted && stored !== JSON.stringify(previous))
      )
        throw new Error("Aufnahmemetadaten wurden zwischenzeitlich geändert.");
      if (stored === wanted) return;
      await replaceJson(dir, name, updated);
      if ((await read()) !== wanted)
        throw new Error(
          "Geänderte Aufnahmemetadaten konnten nicht bestätigt werden.",
        );
    });
  }
  async prepareTrack(recording: RecordingMeta, track: TrackMeta) {
    trackMetaSchema.parse(track);
    const base = await this.participant(
      recording.recordingId,
      recording.participantId,
    );
    const dir = await directory(
      base,
      ["tracks", track.trackId],
      true,
      this.writerDirectories,
    );
    await writeJson(
      dir,
      "track.json",
      {
        formatVersion: 1,
        trackId: track.trackId,
        label: track.label,
        kind: track.kind,
      },
      this.options.onWriteProgress,
    );
    await this.clock(recording, track.clock);
  }
  async startTrack(recording: RecordingMeta, track: TrackMeta) {
    trackMetaSchema.parse(track);
    const base = await this.participant(
      recording.recordingId,
      recording.participantId,
    );
    const dir = await directory(
      base,
      ["tracks", track.trackId],
      false,
      this.writerDirectories,
    );
    await writeJson(
      await directory(dir, [track.epochId], true, this.writerDirectories),
      "epoch.json",
      track,
      this.options.onWriteProgress,
    );
  }
  async initializeTrack(recording: RecordingMeta, track: TrackMeta) {
    await this.prepareTrack(recording, track);
    await this.startTrack(recording, track);
  }
  async clock(recording: RecordingMeta, mapping: ClockMapping) {
    clockMappingSchema.parse(mapping);
    const base = await this.participant(
      recording.recordingId,
      recording.participantId,
    );
    await writeJson(
      await directory(base, ["clocks"], true, this.writerDirectories),
      `${mapping.id}.json`,
      mapping,
      this.options.onWriteProgress,
    );
  }
  async observeClock(
    recording: RecordingMeta,
    tracks: readonly TrackMeta[],
    mapping: ClockMapping,
    localMs: number,
  ): Promise<number> {
    mapping = clockMappingSchema.parse(mapping);
    if (
      !Number.isFinite(localMs) ||
      mapping.localMs < 0 ||
      localMs < mapping.localMs ||
      localMs - mapping.localMs > 15_000 ||
      mapping.samples < 3 ||
      mapping.uncertaintyMs > 50 ||
      mapping.drift < 0.999 ||
      mapping.drift > 1.001 ||
      !mapping.epoch.trim() ||
      mapping.epoch === "offline" ||
      /\p{Cc}/u.test(mapping.epoch)
    )
      return 0;
    if (tracks.length > 16) throw new Error("Zu viele Clock-Spurbindungen.");
    const base = await this.participant(
      recording.recordingId,
      recording.participantId,
    );
    const observations = [];
    for (const track of tracks) {
      trackMetaSchema.parse(track);
      if (!recording.trackIds.includes(track.trackId))
        throw new Error("Clock-Spur gehört nicht zur Aufnahme.");
      if (
        track.clock.epoch !== mapping.epoch ||
        mapping.localMs < track.clock.localMs
      )
        continue;
      const persisted = trackMetaSchema.parse(
        await readJson(
          await directory(base, ["tracks", track.trackId, track.epochId]),
          "epoch.json",
        ),
      );
      if (
        persisted.trackId !== track.trackId ||
        persisted.epochId !== track.epochId ||
        JSON.stringify(persisted.clock) !==
          JSON.stringify(clockMappingSchema.parse(track.clock))
      )
        throw new Error(
          "Clock-Spurbindung stimmt nicht mit dem Original überein.",
        );
      observations.push(
        clockObservationSchema.parse({
          type: "clock-observation",
          formatVersion: 1,
          localMs,
          recordingId: recording.recordingId,
          participantId: recording.participantId,
          trackId: track.trackId,
          epochId: track.epochId,
          anchorClockId: track.clock.id,
          mappingId: mapping.id,
        }),
      );
    }
    if (!observations.length) return 0;
    await this.clock(recording, mapping);
    for (const observation of observations)
      await this.event(recording, observation);
    return observations.length;
  }
  async event(
    recording: RecordingMeta,
    event: { type: string; localMs: number; [key: string]: unknown },
    eventId: string = crypto.randomUUID(),
  ) {
    recordingEventSchema.parse(event);
    const name = `${idSchema.parse(eventId)}.json`;
    const base = await this.participant(
      recording.recordingId,
      recording.participantId,
    );
    const dir = await directory(base, ["events"], true, this.writerDirectories);
    if (event.type === "marker" && (await existingFile(dir, name))?.size) {
      const previous = recordingEventSchema.parse(await readJson(dir, name));
      // The room marker is stable across page origins. Keep its original local time.
      if (
        JSON.stringify(previous) ===
        JSON.stringify({ ...event, localMs: previous.localMs })
      )
        return;
    }
    await writeJson(dir, name, event, this.options.onWriteProgress);
  }
  async commit(
    recording: RecordingMeta,
    track: TrackMeta,
    info: Omit<
      Segment,
      | "formatVersion"
      | "recordingId"
      | "participantId"
      | "trackId"
      | "epochId"
      | "sha256"
      | "byteLength"
      | "clockMappingId"
    >,
    bytes: ArrayBuffer,
  ): Promise<Segment> {
    if (!bytes.byteLength || bytes.byteLength > MAX_SEGMENT_BYTES)
      throw new Error("Segment überschreitet das Speicherbudget.");
    const base = await this.participant(
      recording.recordingId,
      recording.participantId,
    );
    const dir = await directory(
      base,
      ["tracks", track.trackId, track.epochId],
      false,
      this.writerDirectories,
    );
    const hash = await sha256(bytes);
    const receipt = segmentSchema.parse({
      ...info,
      formatVersion: 1,
      recordingId: recording.recordingId,
      participantId: recording.participantId,
      trackId: track.trackId,
      epochId: track.epochId,
      sha256: hash,
      byteLength: bytes.byteLength,
      clockMappingId: track.clock.id,
    });
    checkSegmentContext(receipt, recording, track);
    await segmentTransaction(dir, receipt.fileName, async () => {
      // Persist all identity/timing/hash evidence before opening the media file.
      // Keep this small immutable journal even after success: recovery requires
      // no deletion, and a failed cleanup cannot turn a committed segment red.
      await writeJson(
        dir,
        receipt.fileName.replace(/\.(mp4|wav)$/, ".pending.json"),
        receipt,
        this.options.onWriteProgress,
      );
      await writeImmutable(
        dir,
        receipt.fileName,
        bytes,
        this.options.onWriteProgress,
      );
      await writeJson(
        dir,
        receipt.fileName.replace(/\.(mp4|wav)$/, ".segment.json"),
        receipt,
        this.options.onWriteProgress,
      );
    });
    return receipt;
  }
  async finish(recording: RecordingMeta, completion: Completion) {
    completionSchema.parse(completion);
    if (!fitsTrackWindows(recording, completion.timing))
      throw new Error("Spurzeitraum passt nicht zum Aufnahmeabschluss.");
    const dir = await this.participant(
      recording.recordingId,
      recording.participantId,
    );
    await withOriginalFileLock(dir, "recording.json", async () => {
      const stored = recordingMetaSchema.parse(
        await readJson(dir, "recording.json"),
      );
      if (
        JSON.stringify(stored) !==
        JSON.stringify(recordingMetaSchema.parse(recording))
      )
        throw new Error("Aufnahmemetadaten wurden vor dem Abschluss geändert.");
      await writeJson(
        dir,
        "completion.json",
        completion,
        this.options.onWriteProgress,
      );
    });
  }
  async segmentFile(segment: Segment): Promise<File> {
    segmentSchema.parse(segment);
    const dir = await directory(
      await this.participant(segment.recordingId, segment.participantId),
      ["tracks", segment.trackId, segment.epochId],
    );
    return retrying(
      async () => (await dir.getFileHandle(segment.fileName)).getFile(),
      `Lesen von ${segment.fileName}`,
    );
  }
  async segmentBytes(segment: Segment) {
    return this.fileBytes(
      {
        recordingId: segment.recordingId,
        participantId: segment.participantId,
      } as RecordingMeta,
      `tracks/${segment.trackId}/${segment.epochId}/${segment.fileName}`,
    );
  }
  async fileBytes(recording: RecordingMeta, path: string) {
    const parts = path.split("/");
    const name = parts.pop()!;
    if (!/^[a-zA-Z0-9_.-]+$/.test(name) || name === "." || name === "..")
      throw new Error("Ungültiger Dateiname.");
    const dir = await directory(
      await this.participant(recording.recordingId, recording.participantId),
      parts,
    );
    return (await readStableFile(dir, name)).bytes;
  }
  async transferReceipt(
    inventory: Inventory,
    destinationId: string,
    fingerprint: string,
    write = false,
  ) {
    idSchema.parse(destinationId);
    if (!/^[a-f0-9]{64}$/.test(fingerprint))
      throw new Error("Ungültiger Übertragungsbeleg.");
    if (
      write &&
      (await this.transferReceipt(inventory, destinationId, fingerprint))
    )
      return true;
    if (!write) {
      if (
        (await this.catalogs(false)).some(
          (catalog) =>
            catalog.type === "transfer" &&
            catalog.inventory.recording.recordingId ===
              inventory.recording.recordingId &&
            catalog.inventory.recording.participantId ===
              inventory.recording.participantId &&
            catalog.destinationId === destinationId &&
            catalog.fingerprint === fingerprint,
        )
      )
        return true;
    }
    const base = await this.participant(
      inventory.recording.recordingId,
      inventory.recording.participantId,
    );
    const name = `${destinationId}-${fingerprint}.json`;
    try {
      const dir = await directory(base, ["metadata", "transfers"], write);
      if (write) {
        // write=true follows a fresh verified host ACK. Matching receipts return
        // above unchanged; an interrupted/malformed receipt is regenerable.
        await replaceJson(dir, name, {
          destinationId,
          fingerprint,
        });
        const saved = (await readJson(dir, name)) as {
          destinationId?: string;
          fingerprint?: string;
        };
        if (
          saved?.destinationId !== destinationId ||
          saved?.fingerprint !== fingerprint
        )
          throw new Error(
            "Empfangsbestätigung konnte nicht dauerhaft geprüft werden.",
          );
        return true;
      }
      const receipt = (await readJson(dir, name)) as {
        destinationId?: string;
        fingerprint?: string;
      };
      return (
        receipt?.destinationId === destinationId &&
        receipt?.fingerprint === fingerprint
      );
    } catch (error) {
      if (
        !write &&
        ((error as DOMException).name === "NotFoundError" ||
          error instanceof SyntaxError)
      )
        return false;
      throw error;
    }
  }
  async file(recording: RecordingMeta, path: string): Promise<File> {
    const parts = path.split("/");
    const name = parts.pop()!;
    if (!/^[a-zA-Z0-9_.-]+$/.test(name) || name === "." || name === "..")
      throw new Error("Ungültiger Dateiname.");
    const dir = await directory(
      await this.participant(recording.recordingId, recording.participantId),
      parts,
    );
    return retrying(
      async () => (await dir.getFileHandle(name)).getFile(),
      `Lesen von ${name}`,
    );
  }
  async receive(
    recording: RecordingMeta,
    path: string,
    bytes: ArrayBuffer,
    hash: string,
  ) {
    if ((await sha256(bytes)) !== hash)
      throw new Error("Empfangene Datei hat eine falsche Prüfsumme.");
    const parts = path.split("/");
    const name = parts.pop()!;
    const dir = await directory(
      await this.participant(
        recording.recordingId,
        recording.participantId,
        true,
      ),
      parts,
      true,
    );
    await writeImmutable(dir, name, bytes, undefined, auxiliaryPath.test(path));
  }
  async receiveStream(
    recording: RecordingMeta,
    item: { path: string; bytes: number; hash: string },
    data: ReadableStream<ArrayBuffer>,
    signal: AbortSignal,
  ) {
    const parts = item.path.split("/");
    const name = parts.pop()!;
    if (!/^[a-zA-Z0-9_.-]+$/.test(name) || name === "." || name === "..")
      throw new Error("Ungültiger Dateiname.");
    const dir = await directory(
      await this.participant(
        recording.recordingId,
        recording.participantId,
        true,
      ),
      parts,
      true,
    );
    const reader = data.getReader();
    const cancel = () => {
      void reader.cancel(signal.reason).catch(() => undefined);
    };
    signal.addEventListener("abort", cancel, { once: true });
    try {
      signal.throwIfAborted();
      await withOriginalFileLock(dir, name, async () => {
        signal.throwIfAborted();
        const existing = await existingFile(dir, name);
        if (
          existing?.size &&
          (existing.size !== item.bytes ||
            (await fileSha256(existing)) !== item.hash)
        )
          throw new Error(
            `Dateikonflikt: ${name}. Vorhandene Daten bleiben erhalten.`,
          );
        const handle = existing?.size
          ? null
          : await dir.getFileHandle(name, { create: true });
        const writer = await handle?.createWritable();
        const hash = incrementalSha256.create();
        let length = 0;
        try {
          while (true) {
            const { done, value } = await reader.read();
            if (done) break;
            length += value.byteLength;
            if (length > item.bytes)
              throw new Error("Datei ist größer als angekündigt.");
            hash.update(new Uint8Array(value));
            await writer?.write(value);
          }
          signal.throwIfAborted();
          if (length !== item.bytes || bytesToHex(hash.digest()) !== item.hash)
            throw new Error(
              "Empfangene Datei hat eine falsche Länge oder Prüfsumme.",
            );
          await writer?.close();
          if (handle) {
            const written = await handle.getFile();
            if (
              written.size !== item.bytes ||
              (await fileSha256(written)) !== item.hash
            )
              throw new Error(
                "Gespeicherte Datei hat eine falsche Länge oder Prüfsumme.",
              );
          }
          signal.throwIfAborted();
        } catch (error) {
          await writer?.abort().catch(() => undefined);
          throw error;
        }
      });
    } finally {
      signal.removeEventListener("abort", cancel);
      await reader.cancel().catch(() => undefined);
      reader.releaseLock();
    }
  }
  async auxiliary(recording: RecordingMeta): Promise<AuxiliaryFile[]> {
    const result: AuxiliaryFile[] = [];
    const base = await this.participant(
      recording.recordingId,
      recording.participantId,
    );
    for (const name of ["clocks", "events"]) {
      let dir: FileSystemDirectoryHandle;
      try {
        dir = await directory(base, [name]);
      } catch (error) {
        if ((error as DOMException).name === "NotFoundError") continue;
        throw error;
      }
      for await (const item of dir.values()) {
        if (item.kind !== "file" || !/^[a-f0-9-]{36}\.json$/.test(item.name))
          continue;
        const path = `${name}/${item.name}`;
        const loaded = await retrying(async () => {
          const file = await (await dir.getFileHandle(item.name)).getFile();
          // Read errors still require the user's storage to become accessible;
          // only malformed contents are recoverable auxiliary failures.
          return {
            file,
            bytes: file.size <= 1_000_000 ? await file.arrayBuffer() : null,
          };
        }, `Zusatzmetadaten ${item.name}`);
        const entry: AuxiliaryFile = { path, file: loaded.file };
        try {
          if (!loaded.bytes) throw new Error("Zusatzmetadaten zu groß.");
          let data: unknown;
          try {
            data = JSON.parse(new TextDecoder().decode(loaded.bytes));
          } catch {
            throw new Error(
              "Kein gültiges JSON; unvollständige Zusatzmetadaten.",
            );
          }
          if (name === "clocks") {
            const mapping = clockMappingSchema.safeParse(data);
            if (!mapping.success || `${mapping.data.id}.json` !== item.name)
              throw new Error(
                "Keine gültige Clock-Abbildung mit passender Identität.",
              );
          } else if (!recordingEventSchema.safeParse(data).success) {
            throw new Error("Kein gültiges Aufnahmeereignis.");
          }
          entry.data = data;
        } catch (error) {
          entry.issue = `${path}: ${(error as Error).message}`;
        }
        result.push(entry);
      }
    }
    return result.sort((a, b) => a.path.localeCompare(b.path));
  }
  // The session manifest is regenerable bookkeeping next to the participant
  // folders; it never replaces the per-participant originals and receipts.
  async writeSession(manifest: SessionManifest) {
    this.available();
    sessionManifestSchema.parse(manifest);
    const archived = (await this.catalogs(false)).find(
      (c) =>
        c.type === "archive" &&
        c.inventory.recording.recordingId === manifest.recordingId,
    );
    await replaceJson(
      await directory(
        this.root,
        archived
          ? [...archived.path, "metadata"]
          : [this.area, manifest.recordingId],
        true,
      ),
      archived ? "participants.json" : "session.json",
      manifest,
    );
  }
  async sessions(): Promise<SessionManifest[]> {
    this.available();
    const result: SessionManifest[] = [];
    for (const catalog of await this.catalogs(false)) {
      if (
        catalog.type !== "archive" ||
        result.some(
          (m) => m.recordingId === catalog.inventory.recording.recordingId,
        )
      )
        continue;
      try {
        result.push(
          sessionManifestSchema.parse(
            await readJson(
              await directory(this.root, [...catalog.path, "metadata"]),
              "participants.json",
            ),
          ),
        );
      } catch (error) {
        if ((error as DOMException).name !== "NotFoundError") throw error;
      }
    }
    let root: FileSystemDirectoryHandle;
    try {
      root = await directory(this.root, [this.area]);
    } catch (error) {
      if ((error as DOMException).name === "NotFoundError") return result;
      throw error;
    }
    for await (const entry of root.values()) {
      if (entry.kind !== "directory" || !idSchema.safeParse(entry.name).success)
        continue;
      try {
        const manifest = sessionManifestSchema.parse(
          await readJson(entry as FileSystemDirectoryHandle, "session.json"),
        );
        if (
          manifest.recordingId === entry.name &&
          !result.some((m) => m.recordingId === entry.name)
        )
          result.push(manifest);
      } catch {
        /* Only takes received as host have a manifest. */
      }
    }
    return result;
  }
  async list(verifyArchives = true): Promise<StoredInventory[]> {
    this.available();
    this.scanIssues.length = 0;
    this.leftoverChecks.length = 0;
    const result: StoredInventory[] = [];
    const raw: Inventory[] = [];
    const proven = new Map<string, StoredInventory>();
    for (const catalog of await this.catalogs(verifyArchives)) {
      const recording = catalog.inventory.recording;
      // Profiles authenticate the same inventory with different byte preimages.
      // Compare the parsed inventory through the existing common projection so
      // one local archive plus its legacy transfer proof stays one library row.
      const identity = catalog.fingerprintProfile
        ? await inventoryFingerprint(catalog.inventory)
        : catalog.fingerprint;
      const key = `${recording.recordingId}/${recording.participantId}/${identity}`;
      let inventory = proven.get(key);
      if (!inventory) {
        inventory = { ...catalog.inventory };
        proven.set(key, inventory);
        result.push(inventory);
      }
      if (catalog.type === "archive") inventory.archive = catalog;
      else inventory.transferredTo = catalog.destinationId;
    }
    let root: FileSystemDirectoryHandle;
    try {
      root = await directory(this.root, [this.area]);
    } catch (error) {
      if ((error as DOMException).name === "NotFoundError") return result;
      throw error;
    }
    for await (const entry of root.values()) {
      if (entry.kind !== "directory" || !idSchema.safeParse(entry.name).success)
        continue;
      for await (const participant of (
        entry as FileSystemDirectoryHandle
      ).values()) {
        if (
          participant.kind !== "directory" ||
          !idSchema.safeParse(participant.name).success
        )
          continue;
        try {
          const meta = recordingMetaSchema.safeParse(
            await readJson(
              participant as FileSystemDirectoryHandle,
              "recording.json",
            ).catch(() => null),
          );
          if (meta.success && meta.data.purpose === "check") {
            if (!this.leftoverChecks.some((c) => c.recordingId === entry.name))
              this.leftoverChecks.push({
                recordingId: entry.name,
                createdAt: meta.data.createdAt,
              });
            continue;
          }
          const inventory = await this.scan(entry.name, participant.name);
          raw.push(inventory);
        } catch (error) {
          this.addScanIssue(
            `${entry.name}/${participant.name}: ${String(error)}. Dateien bleiben unverändert erhalten.`,
          );
        }
      }
    }
    // Export inventories already contain take-wide coverage diagnostics. Apply
    // the same context to current raw files *before* comparing fingerprints;
    // otherwise retained partial originals discard their verified archive on
    // every reopen. Compare all media/IDs/issues as before, never ignore them.
    const key = (i: Inventory) =>
      `${i.recording.recordingId}/${i.recording.participantId}`;
    const rawKeys = new Set(raw.map(key));
    const current = [...result.filter((i) => !rawKeys.has(key(i))), ...raw];
    const manifests = await this.sessions();
    const takes = new Map<string, Inventory[]>();
    for (const inventory of current) {
      const id = inventory.recording.recordingId;
      if (!takes.has(id)) takes.set(id, []);
      takes.get(id)!.push(inventory);
    }
    for (const [id, items] of takes) {
      for (const inventory of takeCoverage(
        items,
        manifests.find((m) => m.recordingId === id)?.durationMs,
      )) {
        if (!rawKeys.has(key(inventory))) continue;
        const old = result.findIndex((i) => key(i) === key(inventory));
        if (old < 0) result.push(inventory);
        else if (
          (await inventoryFingerprint(result[old])) !==
          (await inventoryFingerprint(inventory))
        )
          result[old] = inventory;
      }
    }
    return result.sort((a, b) =>
      b.recording.createdAt.localeCompare(a.recording.createdAt),
    );
  }
  async scan(
    recordingId: string,
    participantId: string,
    { firstVerifiedSegment = false } = {},
  ): Promise<ScannedInventory> {
    const base = await this.participant(recordingId, participantId);
    const recording = recordingMetaSchema.parse(
      await readJson(base, "recording.json"),
    );
    if (
      recording.recordingId !== recordingId ||
      recording.participantId !== participantId
    )
      throw new Error("Aufnahmemetadaten passen nicht zum Ordner.");
    const result: ScannedInventory = {
      recording,
      tracks: [],
      segments: [],
      complete: false,
      issues: [],
    };
    const noteIncompleteRead = (error: unknown) => {
      const cause = error instanceof Error ? (error.cause ?? error) : error;
      const name = (cause as DOMException | undefined)?.name;
      if (
        transientFileError(cause) ||
        name === "NotAllowedError" ||
        name === "SecurityError" ||
        name === "StorageTimeoutError"
      )
        result.incompleteRead = true;
    };
    for (const trackId of recording.trackIds) {
      try {
        const trackDir = await directory(base, ["tracks", trackId]);
        for await (const epoch of trackDir.values()) {
          if (
            epoch.kind !== "directory" ||
            !idSchema.safeParse(epoch.name).success
          )
            continue;
          const epochDir = epoch as FileSystemDirectoryHandle;
          let track: TrackMeta;
          try {
            track = trackMetaSchema.parse(
              await readJson(epochDir, "epoch.json"),
            );
            if (track.trackId !== trackId || track.epochId !== epoch.name)
              throw new Error("Spuridentität stimmt nicht.");
          } catch (error) {
            noteIncompleteRead(error);
            // Older recorders created empty epoch directories during preflight.
            // Inspect the succeeding epochs even if one has no valid metadata.
            if (
              (error as DOMException).name !== "NotFoundError" ||
              !(await epochDir.values().next()).done
            )
              result.issues.push(
                `Spur ${trackId}/${epoch.name}: ${String(error)}`,
              );
            continue;
          }
          result.tracks.push(track);
          const names = new Set<string>();
          const receipts: Segment[] = [];
          for await (const entry of epochDir.values()) {
            if (entry.kind !== "file") continue;
            names.add(entry.name);
          }
          // A journal is only intent. Publish the ordinary receipt after a fresh
          // byte/hash check, under the same transaction lock as the recorder.
          // Missing/empty media, old files without journals and conflicts stay
          // untouched. Existing non-empty receipts remain authoritative.
          for (const name of names) {
            if (!/^\d+_\d+us\.pending\.json$/.test(name)) continue;
            const receiptName = name.replace(
              /\.pending\.json$/,
              ".segment.json",
            );
            try {
              const existing = await existingFile(epochDir, receiptName);
              if (existing?.size) continue;
              const candidate = segmentSchema.parse(
                await readJson(epochDir, name, 64 * 1024),
              );
              checkSegmentContext(candidate, recording, track);
              if (
                name !==
                candidate.fileName.replace(/\.(mp4|wav)$/, ".pending.json")
              )
                throw new Error(
                  "Wiederherstellungsbeleg passt nicht zum Namen.",
                );
              await segmentTransaction(
                epochDir,
                candidate.fileName,
                async () => {
                  const { file, bytes } = await readStableFile(
                    epochDir,
                    candidate.fileName,
                  );
                  if (
                    file.size !== candidate.byteLength ||
                    (await sha256(bytes)) !== candidate.sha256
                  )
                    throw new Error(
                      "Wiederherstellung: Prüfsumme oder Dateigröße stimmt nicht.",
                    );
                  await writeJson(epochDir, receiptName, candidate);
                  names.add(receiptName);
                },
                true,
              );
            } catch (error) {
              noteIncompleteRead(error);
              result.issues.push(
                `${track.label}/${name}: ${String(error)}. Dateien bleiben erhalten.`,
              );
            }
          }
          for (const name of names) {
            if (!name.endsWith(".segment.json")) continue;
            try {
              const segment = segmentSchema.parse(
                await readJson(epochDir, name),
              );
              if (
                segment.recordingId !== recordingId ||
                segment.participantId !== participantId ||
                segment.trackId !== trackId ||
                segment.epochId !== track.epochId ||
                name !==
                  segment.fileName.replace(/\.(mp4|wav)$/, ".segment.json")
              )
                throw new Error("Segmentidentität stimmt nicht.");
              const media = await this.file(
                recording,
                `tracks/${trackId}/${track.epochId}/${segment.fileName}`,
              );
              if (
                media.size !== segment.byteLength ||
                (await fileSha256(media)) !== segment.sha256
              )
                throw new Error("Prüfsumme oder Dateigröße stimmt nicht.");
              if (firstVerifiedSegment) {
                result.segments.push(segment);
                return result;
              }
              receipts.push(segment);
            } catch (error) {
              noteIncompleteRead(error);
              result.issues.push(`${track.label}/${name}: ${String(error)}`);
            }
          }
          receipts.sort((a, b) => a.sequence - b.sequence);
          let next = 0,
            lastEnd: number | null = null;
          for (const segment of receipts) {
            if (segment.sequence !== next)
              result.issues.push(
                `${track.label}: Segmentlücke vor ${segment.sequence}.`,
              );
            if (
              lastEnd !== null &&
              Math.abs(segment.mediaStartUs - lastEnd) >
                (track.kind === "audio" ? 100 : 100_000)
            )
              (result.warnings ??= []).push(
                `${track.label}: Zeitlücke/Überlappung vor ${segment.sequence}.`,
              );
            next = segment.sequence + 1;
            lastEnd = segment.mediaStartUs + segment.mediaDurationUs;
          }
          for (const name of names)
            if (
              /\.(mp4|wav)$/.test(name) &&
              !receipts.some((s) => s.fileName === name)
            )
              result.issues.push(
                `${track.label}/${name}: Datei ohne gültigen Speicherbeleg, unverändert erhalten.`,
              );
          result.segments.push(...receipts);
          if (!receipts.length)
            result.issues.push(`${track.label}: keine bestätigten Segmente.`);
        }
        if (!result.tracks.some((t) => t.trackId === trackId))
          result.issues.push(`Spur ${trackId}: Metadaten fehlen.`);
      } catch (error) {
        noteIncompleteRead(error);
        result.issues.push(`Spur ${trackId}: ${String(error)}`);
      }
    }
    if (firstVerifiedSegment) return result;
    let hasCameraGap = false;
    for (const file of await this.auxiliary(recording)) {
      if (file.issue) result.issues.push(file.issue);
      const event = file.data;
      if (
        !event ||
        typeof event !== "object" ||
        !("type" in event) ||
        event.type !== "video-gaps" ||
        !("trackId" in event) ||
        !("epochId" in event) ||
        !("missingUs" in event) ||
        typeof event.missingUs !== "number"
      )
        continue;
      const track = result.tracks.find(
        (track) =>
          track.kind === "video" &&
          track.trackId === event.trackId &&
          track.epochId === event.epochId,
      );
      const issue = track && cameraGapIssue(event.missingUs, track.frameRate);
      if (issue) {
        hasCameraGap = true;
        result.issues.push(issue);
      }
    }
    try {
      const completion = completionSchema.parse(
        await readJson(base, "completion.json"),
      );
      if (
        completion.recordingId !== recordingId ||
        completion.participantId !== participantId
      )
        throw new Error("Abschluss passt nicht zur Aufnahme.");
      result.issues.push(...(completion.issues ?? []));
      const clockIssue = captureClockIssue(result.tracks);
      if (clockIssue) {
        result.coverageVerified = false;
        result.issues.push(clockIssue);
      }
      if (hasCameraGap) result.coverageVerified = false;
      if (!fitsTrackWindows(recording, completion.timing)) {
        result.issues.push("Spurzeitraum passt nicht zum Aufnahmeabschluss.");
      } else if (completion.timing && !clockIssue && !hasCameraGap) {
        result.coverageVerified = true;
        for (const media of inventoryCoverage(result)) {
          const window = trackWindow(recording, media.trackId);
          const issue = coverageIssue(media, window ?? completion.timing);
          if (issue && !result.issues.includes(issue))
            result.issues.push(issue);
        }
      }
      for (const trackId of recording.trackIds) {
        const source = completion.sources.find((s) => s.trackId === trackId);
        const segments = result.segments.filter((s) => s.trackId === trackId);
        const savedSeconds =
          segments.reduce((n, s) => n + s.mediaDurationUs, 0) / 1e6;
        if (source?.warning)
          (result.warnings ??= []).push(`${source.label}: ${source.warning}`);
        if (source?.error)
          result.issues.push(`${source.label}: ${source.error}`);
        if (
          !source ||
          source.state !== "saved" ||
          source.segments !== segments.length ||
          source.bytes !== segments.reduce((n, s) => n + s.byteLength, 0) ||
          Math.abs(source.savedSeconds - savedSeconds) >= 0.001 ||
          source.capturedSeconds + 0.001 < source.savedSeconds ||
          result.tracks.some(
            (track) => track.trackId === trackId && track.kind !== source.kind,
          )
        ) {
          if (result.coverageVerified) result.coverageVerified = false;
          result.issues.push(`Spur ${trackId}: kein vollständiger Abschluss.`);
        }
      }
      result.complete = result.issues.length === 0;
    } catch (error) {
      noteIncompleteRead(error);
      result.issues.push(
        "Kein gültiger Aufnahmeabschluss: gesicherter Teilbestand.",
      );
    }
    return result;
  }

  // Versioned catalogs live with the cutter's files, so removing staging data
  // does not erase the library or invite another upload after a reconnect.
  async catalogs(verify = true): Promise<Catalog[]> {
    this.available();
    if (this.area === "temp") return [];
    const result: Catalog[] = [];
    for await (const room of this.root.values()) {
      if (
        room.kind !== "directory" ||
        ["local", "temp", "localtake"].includes(room.name)
      )
        continue;
      for await (const take of (room as FileSystemDirectoryHandle).values()) {
        if (
          take.kind !== "directory" ||
          !/^Aufnahme-\d{4}-\d{2}-\d{2}_\d{2}-\d{2}-\d{2}-[a-f0-9-]{12}$/.test(
            take.name,
          )
        )
          continue;
        let metadata: FileSystemDirectoryHandle;
        try {
          metadata = await directory(take as FileSystemDirectoryHandle, [
            "metadata",
          ]);
        } catch (error) {
          if ((error as DOMException).name === "NotFoundError") continue;
          throw error;
        }
        for await (const entry of metadata.values()) {
          if (
            entry.kind !== "file" ||
            !/^[a-f0-9-]{36}\.(archive|transfer)\.json$/.test(entry.name)
          )
            continue;
          try {
            const catalog = (await readJson(
              metadata,
              entry.name,
              MAX_SEGMENT_BYTES,
            )) as Catalog;
            catalog.inventory = inventorySchema.parse(catalog.inventory);
            const recording = catalog.inventory.recording;
            const actualPath = [room.name, take.name];
            let samePath =
              JSON.stringify(catalog.path) === JSON.stringify(actualPath);
            if (
              !samePath &&
              Array.isArray(catalog.path) &&
              catalog.path.length === 2 &&
              catalog.path.every(
                (part) =>
                  typeof part === "string" &&
                  part !== "." &&
                  part !== ".." &&
                  !/[\\/]/.test(part),
              )
            ) {
              // Native Windows/macOS folders may preserve an earlier spelling.
              // Check filesystem identity, not lowercase strings: two different
              // folders on a case-sensitive filesystem must never share a receipt.
              const claimedRoom = await this.root.getDirectoryHandle(
                catalog.path[0],
              );
              const claimedTake = await claimedRoom.getDirectoryHandle(
                catalog.path[1],
              );
              samePath =
                (await (room as FileSystemDirectoryHandle).isSameEntry(
                  claimedRoom,
                )) &&
                (await (take as FileSystemDirectoryHandle).isSameEntry(
                  claimedTake,
                ));
            }
            if (
              catalog.formatVersion !== 1 ||
              !["archive", "transfer"].includes(catalog.type) ||
              entry.name !==
                `${recording.participantId}.${catalog.type}.json` ||
              !samePath ||
              catalog.fingerprint !==
                (await inventoryFingerprint(
                  catalog.inventory,
                  catalog.fingerprintProfile,
                )) ||
              !Array.isArray(catalog.files) ||
              !Array.isArray(catalog.originals) ||
              (catalog.type === "transfer" &&
                !idSchema.safeParse(catalog.destinationId).success)
            )
              throw new Error("Ungültiger Ablagebeleg.");
            catalog.path = [room.name, take.name];
            for (const file of catalog.files)
              if (
                !Number.isSafeInteger(file.bytes) ||
                file.bytes <= 0 ||
                !Array.isArray(file.chunks) ||
                file.chunks.length !== Math.ceil(file.bytes / CHUNK_BYTES) ||
                file.chunks.some((h) => !/^[a-f0-9]{64}$/.test(h))
              )
                throw new Error("Ungültiger Dateibeleg.");
            if (verify && catalog.type === "archive")
              await verifyExportFiles(
                take as FileSystemDirectoryHandle,
                catalog.files,
              );
            if (verify)
              for (const item of catalog.metadataFiles ?? []) {
                const actual = await readStableFile(metadata, item.file);
                if (
                  actual.bytes.byteLength !== item.bytes ||
                  (await sha256(actual.bytes)) !== item.hash
                )
                  throw new Error(`Metadaten verändert: ${item.file}.`);
              }
            result.push(catalog);
          } catch (error) {
            this.addScanIssue(
              `${room.name}/${take.name}/metadata/${entry.name}: ${String(error)}`,
            );
          }
        }
      }
    }
    return result;
  }
  async catalogFor(recording: RecordingMeta, verify = true) {
    const matches = (await this.catalogs(verify)).filter(
      (c) =>
        c.inventory.recording.recordingId === recording.recordingId &&
        c.inventory.recording.participantId === recording.participantId,
    );
    return matches.find((catalog) => catalog.type === "archive") ?? matches[0];
  }
  async originalFiles(recording: RecordingMeta) {
    const result: Catalog["originals"] = [];
    const visit = async (folder: FileSystemDirectoryHandle, prefix = "") => {
      for await (const entry of folder.values()) {
        const path = prefix + entry.name;
        if (entry.kind === "directory") {
          if (prefix === "" && entry.name === "metadata") continue;
          await visit(entry as FileSystemDirectoryHandle, path + "/");
        } else {
          const bytes = (await readStableFile(folder, entry.name)).bytes;
          if (bytes.byteLength)
            result.push({
              path,
              bytes: bytes.byteLength,
              hash: await sha256(bytes),
            });
        }
      }
    };
    await visit(
      await this.participant(recording.recordingId, recording.participantId),
    );
    return result;
  }
  async saveCatalog(catalog: Catalog) {
    this.available();
    catalog = {
      ...catalog,
      inventory: inventorySchema.parse(catalog.inventory),
    };
    if (
      (await inventoryFingerprint(
        catalog.inventory,
        catalog.fingerprintProfile,
      )) !== catalog.fingerprint
    )
      throw new Error("Bestand hat sich vor der Ablage geändert.");
    const metadata = await directory(
      this.root,
      [...catalog.path, "metadata"],
      true,
    );
    const name = `${catalog.inventory.recording.participantId}.${catalog.type}.json`;
    await replaceJson(metadata, name, catalog);
    const saved = (await readJson(
      metadata,
      name,
      MAX_SEGMENT_BYTES,
    )) as Catalog;
    if (JSON.stringify(saved) !== JSON.stringify(catalog))
      throw new Error("Ablagebeleg konnte nicht bestätigt werden.");
  }
  async copyMetadata(
    recording: RecordingMeta,
    target: FileSystemDirectoryHandle,
    originals: Catalog["originals"],
  ) {
    const result: NonNullable<Catalog["metadataFiles"]> = [];
    for (const entry of originals) {
      if (!entry.path.endsWith(".json")) continue;
      const name = `${recording.participantId}-${(await sha256(encoder.encode(entry.path).buffer)).slice(0, 12)}-${entry.path.split("/").at(-1)!.slice(0, -5).slice(0, 40)}.json`;
      const bytes = await this.fileBytes(recording, entry.path);
      if (
        bytes.byteLength !== entry.bytes ||
        (await sha256(bytes)) !== entry.hash
      )
        throw new Error(
          "Originalmetadaten haben sich vor der Ablage geändert.",
        );
      await writeImmutable(target, name, bytes);
      result.push({ ...entry, file: name });
    }
    return result;
  }
  async removeOriginals(inventory: Inventory) {
    if (this.cleanupPaused) return;
    await whenUnused(inventory.recording, async () => {
      const current = await this.scan(
        inventory.recording.recordingId,
        inventory.recording.participantId,
      );
      if (
        (await inventoryFingerprint(current)) !==
        (await inventoryFingerprint(inventory))
      )
        throw new Error(
          "Lokale Originale haben sich verändert und bleiben erhalten.",
        );
      await this.removeParticipant(inventory.recording);
    });
  }
  private async removeParticipant(recording: RecordingMeta) {
    const base = await directory(this.root, [this.area, recording.recordingId]);
    await retrying(
      () => base.removeEntry(recording.participantId, { recursive: true }),
      "Lokale Originale aufräumen",
    );
    const remaining = await entriesOf(base);
    if (remaining.every((e) => e.kind === "file" && e.name === "session.json"))
      await (
        await directory(this.root, [this.area])
      ).removeEntry(recording.recordingId, { recursive: true });
  }
  async retireTransferred(
    inventory: Inventory,
    destinationId: string,
    fingerprint: string,
    releaseOriginals?: () => void | Promise<void>,
  ) {
    if (!inventory.complete) return; // Keep recoverable partial originals, even after a receipt.
    idSchema.parse(destinationId);
    if (!(await this.transferReceipt(inventory, destinationId, fingerprint)))
      throw new Error("Empfangsbestätigung fehlt.");
    await this.saveCatalog({
      formatVersion: 1,
      type: "transfer",
      path: takePath(inventory.recording),
      inventory,
      destinationId,
      fingerprint,
      files: [],
      originals: [],
    });
    await releaseOriginals?.();
    await this.removeOriginals(inventory);
  }

  async housekeeping() {
    this.available();
    if (this.area !== "local" || this.cleanupPaused) return false;
    let changed = await this.migrateLegacy();
    // Age proves neither transfer nor export. Pending originals have no expiry;
    // only their verified transfer/export workflow may retire them.
    for (const area of ["temp"] as const) {
      let base: FileSystemDirectoryHandle;
      try {
        base = await directory(this.root, [area]);
      } catch (error) {
        if ((error as DOMException).name === "NotFoundError") continue;
        throw error;
      }
      const scoped = new LocalStore(this.root, area);
      for (const take of await entriesOf(base)) {
        if (take.kind !== "directory" || !idSchema.safeParse(take.name).success)
          continue;
        let participants: FileSystemHandle[];
        try {
          participants = await entriesOf(
            await base.getDirectoryHandle(take.name),
          );
        } catch (error) {
          // A finished device check can retire this temporary directory between
          // enumeration and opening it. Permission/I/O failures still surface.
          if ((error as DOMException).name === "NotFoundError") continue;
          throw error;
        }
        for (const participant of participants) {
          if (
            participant.kind !== "directory" ||
            !idSchema.safeParse(participant.name).success
          )
            continue;
          let recording: RecordingMeta;
          try {
            recording = recordingMetaSchema.parse(
              await readJson(
                participant as FileSystemDirectoryHandle,
                "recording.json",
              ),
            );
          } catch {
            continue;
          } // Unknown user data is never a cleanup target.
          if (
            recording.recordingId !== take.name ||
            recording.participantId !== participant.name
          )
            continue;
          if (recording.purpose !== "check") continue;
          try {
            if (
              await whenUnused(recording, () =>
                scoped.removeParticipant(recording),
              )
            )
              changed = true;
          } catch (error) {
            // The check's own cleanup may have won the same race. This branch
            // is restricted to validated purpose=check metadata under temp.
            if ((error as DOMException).name !== "NotFoundError") throw error;
          }
        }
      }
    }
    return changed;
  }
  private async migrateLegacy() {
    let legacy: FileSystemDirectoryHandle;
    try {
      legacy = await directory(this.root, ["localtake"]);
    } catch (error) {
      if ((error as DOMException).name === "NotFoundError") return false;
      throw error;
    }
    // Older clients do not hold the new per-take lease; do not move files while
    // any old or current recorder is active in this browser origin.
    if (
      typeof navigator !== "undefined" &&
      navigator.locks &&
      (await navigator.locks.query()).held?.some((l) =>
        l.name?.startsWith("localtake-recorder-"),
      )
    )
      return false;
    let changed = false;
    const copy = async (
      source: FileSystemDirectoryHandle,
      target: FileSystemDirectoryHandle,
    ) => {
      for await (const entry of source.values()) {
        if (entry.kind === "directory")
          await copy(
            entry as FileSystemDirectoryHandle,
            await directory(target, [entry.name], true),
          );
        else
          await writeImmutable(
            target,
            entry.name,
            (await readStableFile(source, entry.name)).bytes,
          );
      }
    };
    for (const take of await entriesOf(legacy)) {
      if (take.kind !== "directory" || !idSchema.safeParse(take.name).success)
        continue;
      for (const participant of await entriesOf(
        take as FileSystemDirectoryHandle,
      )) {
        if (
          participant.kind !== "directory" ||
          !idSchema.safeParse(participant.name).success
        )
          continue;
        const recording = recordingMetaSchema.safeParse(
          await readJson(
            participant as FileSystemDirectoryHandle,
            "recording.json",
          ).catch(() => null),
        );
        if (
          !recording.success ||
          recording.data.recordingId !== take.name ||
          recording.data.participantId !== participant.name
        )
          continue;
        if (
          await whenUnused(recording.data, async () => {
            if (recording.data.purpose !== "check") {
              const destination = await this.participant(
                take.name,
                participant.name,
                true,
              );
              await copy(participant as FileSystemDirectoryHandle, destination);
            }
            await (take as FileSystemDirectoryHandle).removeEntry(
              participant.name,
              { recursive: true },
            );
          })
        )
          changed = true;
      }
      const manifest = sessionManifestSchema.safeParse(
        await readJson(take as FileSystemDirectoryHandle, "session.json").catch(
          () => null,
        ),
      );
      if (manifest.success && manifest.data.recordingId === take.name) {
        await this.writeSession(manifest.data);
        await (take as FileSystemDirectoryHandle).removeEntry("session.json");
      }
      if (!(await entriesOf(take as FileSystemDirectoryHandle)).length)
        await legacy.removeEntry(take.name);
    }
    await legacy.removeEntry("checks", { recursive: true }).catch((error) => {
      if ((error as DOMException).name !== "NotFoundError") throw error;
    });
    if (!(await entriesOf(legacy)).length)
      await this.root.removeEntry("localtake");
    return changed;
  }
}
import { sha256 as incrementalSha256 } from "@noble/hashes/sha2.js";
import { bytesToHex } from "@noble/hashes/utils.js";
