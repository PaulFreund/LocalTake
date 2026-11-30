// Background file work has an inactivity deadline, not a total-duration limit.
// A JS timeout cannot stop native I/O. Keep its actual promise (and the caller's
// locks) alive; reject the UI wait and refuse further work until it settles.
export const storageActivityPolicy = { idleMs: 30_000 };
const active = new WeakMap<FileSystemDirectoryHandle, StorageActivity>();
const handles = new WeakMap<
  FileSystemHandle,
  {
    native: FileSystemHandle;
    activity: StorageActivity;
  }
>();
const blobMethods = new WeakMap<
  Blob,
  Pick<Blob, "arrayBuffer" | "text" | "slice" | "stream">
>();

export function nativeHandle<T extends FileSystemHandle>(handle: T): T {
  return (handles.get(handle)?.native ?? handle) as T;
}
export function storageActivity(handle: FileSystemHandle) {
  return handles.get(handle)?.activity;
}
export function storageBusy(root: FileSystemDirectoryHandle) {
  return active.has(nativeHandle(root));
}
export function storageStall(root: FileSystemDirectoryHandle) {
  return active.get(nativeHandle(root))?.error;
}

export class StorageActivity {
  readonly controller = new AbortController();
  readonly signal = this.controller.signal;
  readonly changed: Promise<void>;
  readonly failed: Promise<never>;
  error?: Error;
  private finished = false;
  private timer?: ReturnType<typeof setTimeout>;
  private notify!: () => void;
  private fail!: (error: Error) => void;
  private wrapped = new WeakMap<FileSystemHandle, FileSystemHandle>();
  private blobs = new WeakSet<Blob>();
  private pending = new Set<Promise<unknown>>();
  private releases = new Set<() => Promise<void>>();
  get running() {
    return !this.finished;
  }
  constructor(
    label: string,
    private readonly idleMs = storageActivityPolicy.idleMs,
  ) {
    this.changed = new Promise((resolve) => {
      this.notify = resolve;
    });
    this.failed = new Promise((_resolve, reject) => {
      this.fail = reject;
    });
    this.progress(label);
  }
  private progress(label: string) {
    if (this.finished || this.signal.aborted) return;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      const error = new Error(
        `${label}: Seit ${this.idleMs / 1000} Sekunden kein Speicherfortschritt. Der Browseraufruf läuft möglicherweise noch. Bitte warten oder die Seite neu öffnen; vorhandene Daten bleiben erhalten.`,
      );
      error.name = "StorageTimeoutError";
      this.abort(error);
    }, this.idleMs);
  }
  check() {
    this.signal.throwIfAborted();
  }
  abort(error: Error) {
    if (this.signal.aborted) return;
    this.error = error;
    this.controller.abort(error);
    clearTimeout(this.timer);
    this.fail(error);
    this.notify();
  }
  hold(release: () => void | Promise<void>) {
    const releaseIfIdle = async () => {
      if (this.pending.size || !this.releases.delete(releaseIfIdle)) return;
      await release();
    };
    this.releases.add(releaseIfIdle);
    return releaseIfIdle;
  }
  private async track<T>(operation: () => Promise<T> | T): Promise<T> {
    const promise = Promise.resolve().then(operation);
    this.pending.add(promise);
    try {
      return await promise;
    } finally {
      this.pending.delete(promise);
    }
  }
  async settle(error?: unknown) {
    if (error)
      this.abort(error instanceof Error ? error : new Error(String(error)));
    while (this.pending.size) await Promise.allSettled([...this.pending]);
  }
  async step<T>(label: string, operation: () => Promise<T> | T): Promise<T> {
    this.check();
    this.progress(label);
    const value = await this.track(operation);
    this.check();
    this.progress(label);
    return value;
  }
  finish() {
    this.finished = true;
    clearTimeout(this.timer);
    this.notify();
  }
  async release() {
    const results = await Promise.allSettled(
      [...this.releases].map((release) => release()),
    );
    const failed = results.find((result) => result.status === "rejected");
    if (failed?.status === "rejected") throw failed.reason;
  }
  private blob<T extends Blob>(blob: T, label: string): T {
    if (this.blobs.has(blob)) return blob;
    this.blobs.add(blob);
    // Keep the real Blob/File brand for MediaBunny, streams and object URLs.
    let methods = blobMethods.get(blob);
    if (!methods) {
      methods = {
        arrayBuffer: blob.arrayBuffer.bind(blob),
        text: blob.text.bind(blob),
        slice: blob.slice.bind(blob),
        stream: blob.stream.bind(blob),
      };
      blobMethods.set(blob, methods);
    }
    const { arrayBuffer, text, slice, stream } = methods;
    Object.defineProperties(blob, {
      arrayBuffer: {
        configurable: true,
        value: () => this.step(label, arrayBuffer),
      },
      text: { configurable: true, value: () => this.step(label, text) },
      slice: {
        configurable: true,
        value: (...args: Parameters<Blob["slice"]>) =>
          this.blob(slice(...args), label),
      },
      stream: {
        configurable: true,
        value: () => {
          const reader = stream().getReader();
          return new ReadableStream({
            pull: async (controller) => {
              try {
                const next = await this.step(label, () => reader.read());
                if (next.done) {
                  reader.releaseLock();
                  controller.close();
                } else controller.enqueue(next.value);
              } catch (error) {
                try {
                  await this.track(() => reader.cancel(error));
                } finally {
                  reader.releaseLock();
                  controller.error(error);
                }
              }
            },
            cancel: async (reason) => {
              try {
                await this.track(() => reader.cancel(reason));
              } finally {
                reader.releaseLock();
              }
            },
          });
        },
      },
    });
    return blob;
  }
  private writable(native: FileSystemWritableFileStream, label: string) {
    const abort = (reason?: unknown) => this.track(() => native.abort(reason));
    const stream = new WritableStream({
      write: (chunk) =>
        this.step(`${label}: Schreiben`, () => native.write(chunk)),
      close: () => this.step(`${label}: Schließen`, () => native.close()),
      abort,
    });
    const write = async (chunk: FileSystemWriteChunkType) => {
      const writer = stream.getWriter();
      try {
        await writer.write(chunk);
      } finally {
        writer.releaseLock();
      }
    };
    return Object.assign(stream, {
      write,
      seek: (position: number) => write({ type: "seek", position }),
      truncate: (size: number) => write({ type: "truncate", size }),
      // Even an errored wrapper must abort the native writable. Cleanup may
      // itself remain pending; the outer activity retains its locks until then.
      abort,
    }) as FileSystemWritableFileStream;
  }
  directory(root: FileSystemDirectoryHandle): FileSystemDirectoryHandle {
    return this.handle(root);
  }
  private handle<T extends FileSystemHandle>(input: T): T {
    const native = nativeHandle(input);
    const cached = this.wrapped.get(native);
    if (cached) return cached as T;
    const wrapped = new Proxy(native, {
      get: (target, property) => {
        const value = Reflect.get(target, property, target);
        const call = <U>(args: unknown[]) =>
          Reflect.apply(value as (...values: unknown[]) => U, target, args);
        const label = `„${target.name}“`;
        if (property === "getDirectoryHandle" || property === "getFileHandle")
          return async (...args: unknown[]) =>
            this.handle(
              await this.step(`${label}: ${String(args[0])} öffnen`, () =>
                call<Promise<FileSystemHandle>>(args),
              ),
            );
        if (property === "getFile")
          return async () =>
            this.blob(
              await this.step(`${label}: Datei lesen`, () =>
                call<Promise<File>>([]),
              ),
              `${label}: Daten lesen`,
            );
        if (property === "createWritable")
          return async (...args: unknown[]) =>
            this.writable(
              await this.step(`${label}: Schreibstream öffnen`, () =>
                call<Promise<FileSystemWritableFileStream>>(args),
              ),
              label,
            );
        if (
          ["values", "entries", "keys"].includes(String(property)) ||
          property === Symbol.asyncIterator
        )
          return () => {
            const iterator = call<AsyncIterableIterator<unknown>>([]);
            const activity = this;
            return (async function* () {
              try {
                for (;;) {
                  const next = await activity.step(
                    `${label}: Ordner lesen`,
                    () => iterator.next(),
                  );
                  if (next.done) return;
                  if (typeof next.value === "string") yield next.value;
                  else if (Array.isArray(next.value))
                    yield [next.value[0], activity.handle(next.value[1])];
                  else yield activity.handle(next.value as FileSystemHandle);
                }
              } finally {
                await iterator.return?.();
              }
            })();
          };
        if (property === "requestPermission")
          return async () => {
            throw new Error(
              "Bitte den Aufnahmeordner vor diesem Vorgang freigeben.",
            );
          };
        if (typeof value === "function")
          return (...args: unknown[]) =>
            this.step(`${label}: ${String(property)}`, () =>
              Reflect.apply(
                value,
                target,
                args.map((arg) =>
                  typeof arg === "object" &&
                  arg !== null &&
                  handles.has(arg as FileSystemHandle)
                    ? nativeHandle(arg as FileSystemHandle)
                    : arg,
                ),
              ),
            );
        return value;
      },
    });
    this.wrapped.set(native, wrapped);
    handles.set(wrapped, { native, activity: this });
    return wrapped;
  }
}

export async function backgroundStorage<T>(
  roots: FileSystemDirectoryHandle[],
  label: string,
  operation: (activity: StorageActivity) => Promise<T>,
  idleMs = storageActivityPolicy.idleMs,
): Promise<T> {
  const nested = roots
    .map(storageActivity)
    .find((activity) => activity?.running);
  if (nested) {
    nested.check();
    return operation(nested);
  }
  const unique = [...new Set(roots.map(nativeHandle))];
  // Serialize normal operations locally. Queued work never starts native I/O
  // after an earlier job stalls; no retry queue can build behind an open close().
  for (;;) {
    const previous = unique.map((root) => active.get(root)).find(Boolean);
    if (!previous) break;
    if (previous.error) throw previous.error;
    await previous.changed;
  }
  const activity = new StorageActivity(label, idleMs);
  for (const root of unique) active.set(root, activity);
  const work = Promise.resolve().then(() => operation(activity));
  const actual = work
    .then(
      async (value) => {
        await activity.settle();
        return value;
      },
      async (error) => {
        await activity.settle(error);
        throw error;
      },
    )
    .finally(async () => {
      try {
        await activity.release();
      } finally {
        for (const root of unique)
          if (active.get(root) === activity) active.delete(root);
        activity.finish();
      }
    });
  return Promise.race([actual, activity.failed]);
}
