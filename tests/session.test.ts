import { beforeEach, afterEach, expect, it, vi } from "vitest";
import { RecordingSession } from "../apps/client/src/recorder/session.js";
import type {
  CaptureManager,
  CaptureSource,
} from "../apps/client/src/capture/manager.js";
import type { LocalStore } from "../apps/client/src/storage/store.js";
import type { SessionClock } from "../apps/client/src/core/clock.js";

beforeEach(() =>
  vi.stubGlobal(
    "MediaStreamTrackProcessor",
    class {
      readable = new ReadableStream();
    },
  ),
);

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it("keeps a prepared source recording when another worker cannot initialize", async () => {
  const workers: FakeWorker[] = [];
  let locked = false;
  class FakeWorker {
    onmessage?: (event: any) => void;
    track: any;
    terminated = false;
    stopped = false;
    capturing = false;
    constructor() {
      workers.push(this);
    }
    postMessage(message: any) {
      if (message.type === "init") {
        if (workers.length === 2)
          throw new DOMException("Handle cannot be cloned", "DataCloneError");
        this.track = message.track;
        queueMicrotask(() => this.onmessage?.({ data: { type: "ready" } }));
      }
      if (message.type === "capture") this.capturing = true;
      if (message.type === "stop") {
        this.stopped = true;
        queueMicrotask(() =>
          this.onmessage?.({
            data: {
              type: "finished",
              status: {
                trackId: this.track.trackId,
                label: this.track.label,
                kind: "video",
                state: "failed",
                savedSeconds: 0,
                capturedSeconds: 0,
                bytes: 0,
                segments: 0,
              },
            },
          }),
        );
      }
    }
    terminate() {
      this.terminated = true;
    }
  }
  vi.stubGlobal("Worker", FakeWorker);
  vi.stubGlobal("navigator", {
    locks: {
      async request(
        _name: string,
        _options: unknown,
        callback: (lock: object) => Promise<void>,
      ) {
        locked = true;
        try {
          await callback({});
        } finally {
          locked = false;
        }
      },
    },
  });
  const store = {
    root: {},
    initialize: vi.fn(async () => {}),
    finish: vi.fn(async () => {}),
    // Clock observations run every 10 s while recording.
    observeClock: vi.fn(async () => 0),
  } as unknown as LocalStore;
  const capture = Object.assign(new EventTarget(), {
    audioContext: async () => ({ audioWorklet: { addModule: async () => {} } }),
  }) as unknown as CaptureManager;
  const clock = { snapshot: () => ({}) } as unknown as SessionClock;
  const sources = [0, 1].map((index) => ({
    id: crypto.randomUUID(),
    label: `Camera ${index}`,
    kind: "video",
    track: {
      readyState: "live",
      getSettings: () => ({ width: 640, height: 360, frameRate: 30 }),
    },
  })) as unknown as CaptureSource[];
  const session = new RecordingSession(
    store,
    capture,
    clock,
    sources,
    crypto.randomUUID(),
    crypto.randomUUID(),
    "Test",
    "720",
  );
  await session.start();
  expect(workers).toHaveLength(2);
  expect(workers[0].capturing).toBe(true);
  expect(workers[0].stopped).toBe(false);
  expect(workers[1].terminated).toBe(true);
  expect(locked).toBe(true);
  expect(store.finish).not.toHaveBeenCalled();
  expect(session.status.sources).toContainEqual(
    expect.objectContaining({
      trackId: sources[1].id,
      state: "failed",
      error: "Handle cannot be cloned",
    }),
  );
  await session.stop();
  expect(workers[0].stopped).toBe(true);
  expect(workers.every((worker) => worker.terminated)).toBe(true);
  expect(locked).toBe(false);
  expect(session.status.state).toBe("partial");
  expect(store.finish).toHaveBeenCalledOnce();
});

it("terminates a timed-out recorder before scanning and ignores late success messages", async () => {
  vi.useFakeTimers();
  let worker: FakeWorker;
  class FakeWorker {
    onmessage?: (event: any) => void;
    terminated = false;
    constructor() {
      worker = this;
    }
    postMessage(message: any) {
      if (message.type === "init")
        queueMicrotask(() => this.onmessage?.({ data: { type: "ready" } }));
    }
    terminate() {
      this.terminated = true;
    }
  }
  vi.stubGlobal("Worker", FakeWorker);
  vi.stubGlobal("navigator", {
    locks: {
      request: async (
        _: string,
        _options: unknown,
        callback: (lock: object) => Promise<void>,
      ) => callback({}),
    },
  });
  const store = {
    root: {},
    initialize: vi.fn(async () => {}),
    finish: vi.fn(async () => {}),
    // Clock observations run every 10 s while recording.
    observeClock: vi.fn(async () => 0),
  } as unknown as LocalStore;
  const capture = Object.assign(new EventTarget(), {
    audioContext: async () => ({ audioWorklet: { addModule: async () => {} } }),
  }) as unknown as CaptureManager;
  const source = {
    id: crypto.randomUUID(),
    label: "Camera",
    kind: "video",
    track: {
      readyState: "live",
      getSettings: () => ({ width: 640, height: 360 }),
    },
  } as unknown as CaptureSource;
  const session = new RecordingSession(
    store,
    capture,
    { snapshot: () => ({}) } as unknown as SessionClock,
    [source],
    crypto.randomUUID(),
    crypto.randomUUID(),
    "Test",
    "720",
  );
  await session.start();
  const stopped = session.stop();
  await vi.advanceTimersByTimeAsync(30_000);
  await stopped;
  expect(worker!.terminated).toBe(true);
  expect(session.status.state).toBe("partial");
  worker!.onmessage?.({
    data: {
      type: "finished",
      status: { trackId: source.id, state: "saved", bytes: 1000 },
    },
  });
  expect(session.status.sources[0].state).toBe("partial");
  expect(session.status.sources[0].error).toContain(
    "Abschlusszeit überschritten",
  );
  expect(store.finish).toHaveBeenCalledOnce();
});

it("waits for pending session metadata before writing the completion used by automatic uploads", async () => {
  let release: () => void;
  const pending = new Promise<void>((resolve) => {
    release = resolve;
  });
  const store = {
    event: vi.fn(() => pending),
    finish: vi.fn(async () => {}),
  } as unknown as LocalStore;
  const session = new RecordingSession(
    store,
    new EventTarget() as CaptureManager,
    { snapshot: () => ({}) } as unknown as SessionClock,
    [],
    crypto.randomUUID(),
    crypto.randomUUID(),
    "Test",
    "720",
  );
  const event = session.event("mic-mute", { muted: true });
  const stopped = session.stop();
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(store.finish).not.toHaveBeenCalled();
  release!();
  await Promise.all([event, stopped]);
  expect(store.finish).toHaveBeenCalledOnce();
  await session.event("camera-mute", { muted: true });
  expect(store.event).toHaveBeenCalledOnce();
});

async function finalizationFixture(
  activate = true,
  sourceCount = 1,
  holdReplacement = false,
) {
  vi.useFakeTimers();
  const workers: FakeWorker[] = [];
  class FakeWorker {
    onmessage?: (event: any) => void;
    onerror?: (event: { message: string }) => void;
    terminated = false;
    messages: string[] = [];
    constructor() {
      workers.push(this);
    }
    postMessage(message: any) {
      this.messages.push(message.type);
      if (message.type === "init")
        queueMicrotask(() => this.emit({ type: "ready" }));
      if (
        message.type === "capture" &&
        (!holdReplacement || workers.indexOf(this) < sourceCount)
      )
        this.emit({ type: "media-start", localStartMs: performance.now() });
    }
    emit(data: unknown) {
      this.onmessage?.({ data });
    }
    terminate() {
      this.terminated = true;
    }
  }
  vi.stubGlobal("Worker", FakeWorker);
  vi.stubGlobal("navigator", {
    locks: {
      request: async (
        _: string,
        _options: unknown,
        callback: (lock: object) => Promise<void>,
      ) => callback({}),
    },
  });
  const store = {
    root: {},
    initialize: vi.fn(async () => {}),
    finish: vi.fn(async () => {}),
    // Clock observations run every 10 s while recording.
    observeClock: vi.fn(async () => 0),
  } as unknown as LocalStore;
  const capture = Object.assign(new EventTarget(), {
    audioContext: async () => ({ audioWorklet: { addModule: async () => {} } }),
    updateTrackMute: vi.fn(),
  }) as unknown as CaptureManager;
  const source = {
    id: crypto.randomUUID(),
    label: "Slow camera",
    kind: "video",
    track: {
      readyState: "live",
      stop: vi.fn(),
      getSettings: () => ({ width: 640, height: 360 }),
    },
  } as unknown as CaptureSource;
  const sources = Array.from({ length: sourceCount }, (_, index) =>
    index
      ? {
          ...source,
          id: crypto.randomUUID(),
          label: `Camera ${index + 1}`,
          track: { ...source.track },
        }
      : source,
  );
  const session = new RecordingSession(
    store,
    capture,
    { snapshot: () => ({}) } as unknown as SessionClock,
    sources,
    crypto.randomUUID(),
    crypto.randomUUID(),
    "Test",
    "720",
  );
  if (activate) await session.start();
  else await session.prepare();
  const status = (segments: number, state = "finalizing", index = 0) => ({
    trackId: sources[index].id,
    label: sources[index].label,
    kind: "video",
    state,
    savedSeconds: segments * 2,
    capturedSeconds: 6,
    bytes: segments * 1000,
    segments,
  });
  return { worker: workers[0], workers, store, session, source, status };
}

it("starts the healthy prepared source when another track ends before group Start", async () => {
  const f = await finalizationFixture(false, 2);
  Object.assign(f.source.track, { readyState: "ended" });
  try {
    await f.session.start(performance.now());
    expect(f.workers[0].messages).toContain("stop");
    expect(f.workers[0].messages).not.toContain("capture");
    expect(f.workers[1].messages).toContain("capture");
    expect(f.workers[1].messages).not.toContain("stop");
    expect(f.session.status.state).toBe("recording");
  } finally {
    const stopped = f.session.stop();
    for (const [index, worker] of f.workers.entries())
      worker.emit({ type: "finished", status: f.status(0, "failed", index) });
    await stopped;
  }
  expect(f.session.status.sources[0].error).toContain("Gerät nicht verfügbar");
  expect(vi.getTimerCount()).toBe(0);
});

it.each(["ready", "failed", "group stop"] as const)(
  "holds the old original until the replacement confirms first media (%s)",
  async (outcome) => {
    const f = await finalizationFixture(true, 1, true);
    const replacement: CaptureSource = {
      ...f.source,
      id: crypto.randomUUID(),
      label: "Replacement",
    };
    f.store.reviseRecording = vi.fn<typeof f.store.reviseRecording>(
      async (meta, change) =>
        "add" in change
          ? { ...meta, trackIds: [...meta.trackIds, replacement.id] }
          : { ...meta, trackWindows: change.trackWindows },
    );
    const change = f.session.addSource(replacement, f.source.id);
    const result = change.catch((error: unknown) => error);
    try {
      await vi.advanceTimersByTimeAsync(0);
      const candidate = f.workers[1];
      expect(candidate.messages).toContain("capture");
      expect(f.worker.messages).not.toContain("stop");
      expect(f.session.hasSource(f.source.id)).toBe(true);

      if (outcome === "failed") {
        candidate.onerror?.({ message: "Synthetic camera failure" });
        expect(await result).toBeInstanceOf(Error);
        candidate.emit({
          type: "media-start",
          localStartMs: performance.now(),
        });
        expect(f.worker.messages).not.toContain("stop");
        expect(f.session.hasSource(replacement.id)).toBe(false);
      } else if (outcome === "group stop") {
        void f.session.stop();
        expect(await result).toMatchObject({ name: "AbortError" });
        expect(candidate.messages).toContain("stop");
      } else {
        candidate.emit({
          type: "media-start",
          localStartMs: performance.now(),
        });
        await change;
        expect(f.worker.messages).toContain("stop");
        expect(f.session.hasSource(f.source.id)).toBe(false);
        expect(candidate.messages).not.toContain("stop");
      }
    } finally {
      const stopped = f.session.stop();
      for (const [index, worker] of f.workers.entries())
        if (!worker.terminated)
          worker.emit({
            type: "finished",
            status: f.status(0, "failed", index),
          });
      await stopped;
    }
    expect(vi.getTimerCount()).toBe(0);
  },
);

it.each(["finished", "error"])(
  "releases a %s source without stopping the remaining recorder or live capture",
  async (outcome) => {
    const f = await finalizationFixture(true, 2);
    f.workers[0].emit({ type: "progress", status: f.status(2, "recording") });
    f.workers[1].emit({
      type: "progress",
      status: f.status(2, "recording", 1),
    });
    if (outcome === "error")
      f.worker.onerror?.({ message: "Synthetic source failure" });
    else
      f.worker.emit({
        type: "finished",
        status: {
          ...f.status(3, "partial"),
          error: "Synthetic source failure",
        },
      });
    expect(f.worker.terminated).toBe(true);
    expect(f.workers[1].terminated).toBe(false);
    expect(f.session.status.state).toBe("recording");
    expect(f.source.track.stop).not.toHaveBeenCalled();
    expect(f.store.finish).not.toHaveBeenCalled();
    const stopped = f.session.stop();
    f.workers[1].emit({ type: "finished", status: f.status(3, "saved", 1) });
    await stopped;
    expect(f.workers.every((w) => w.terminated)).toBe(true);
    expect(f.store.finish).toHaveBeenCalledOnce();
  },
);

it("requests source shutdown on a worker error status and waits for its queued writes", async () => {
  const f = await finalizationFixture(true, 2);
  f.worker.emit({
    type: "progress",
    status: { ...f.status(2, "failed"), error: "Synthetic write failure" },
  });
  expect(f.worker.messages).toContain("stop");
  expect(f.worker.terminated).toBe(false);
  expect(f.workers[1].terminated).toBe(false);
  f.worker.emit({ type: "finished", status: f.status(3, "partial") });
  expect(f.worker.terminated).toBe(true);
  expect(f.session.status.sources[0].error).toBe("Synthetic write failure");
  const stopped = f.session.stop();
  f.workers[1].emit({ type: "finished", status: f.status(3, "saved", 1) });
  await stopped;
});

it("bounds a stalled completion write and never reports saved before durability", async () => {
  const f = await finalizationFixture();
  let release!: () => void;
  vi.mocked(f.store.finish).mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        release = resolve;
      }),
  );
  const errors: string[] = [];
  f.session.addEventListener("error", (event) =>
    errors.push((event as CustomEvent).detail),
  );
  let stopped = false;
  const pending = f.session.stop().then(() => {
    stopped = true;
  });
  f.worker.emit({ type: "finished", status: f.status(3, "saved") });
  await vi.advanceTimersByTimeAsync(0);
  expect(f.store.finish).toHaveBeenCalledOnce();
  expect(f.session.status.state).toBe("finalizing");
  await vi.advanceTimersByTimeAsync(30_000);
  await pending;
  expect(stopped).toBe(true);
  expect(f.session.status.state).toBe("partial");
  expect(errors.join(" ")).toContain("Aufnahmeabschluss speichern");
  release();
  await vi.advanceTimersByTimeAsync(0);
  expect(f.session.status.state).toBe("partial");
});

it("settles a stalled metadata job as partial before completing the local stop", async () => {
  const f = await finalizationFixture();
  let release!: () => void;
  f.store.event = vi.fn(
    () =>
      new Promise<void>((resolve) => {
        release = resolve;
      }),
  );
  const event = f.session.event("mic-mute", { muted: true });
  const pending = f.session.stop();
  f.worker.emit({ type: "finished", status: f.status(3, "saved") });
  await vi.advanceTimersByTimeAsync(29_999);
  expect(f.store.finish).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  await pending;
  expect(f.session.status.state).toBe("partial");
  expect(f.store.finish).toHaveBeenCalledWith(
    expect.anything(),
    expect.objectContaining({
      issues: expect.arrayContaining([
        expect.stringContaining("Aufnahmemetadaten abschließen"),
      ]),
    }),
  );
  release();
  await event;
});

it.each(["io", "segments"])(
  "allows slow but progressing %s to finish after the old 30-second cutoff",
  async (mode) => {
    const f = await finalizationFixture();
    const startMs = performance.now();
    f.worker.emit({ type: "media-start", localStartMs: startMs });
    await vi.advanceTimersByTimeAsync(6000);
    const stopped = f.session.stop();
    for (let step = 1; step <= 3; step++) {
      await vi.advanceTimersByTimeAsync(20_000);
      if (mode === "io")
        f.worker.emit({
          type: "performance",
          metrics: {
            queuedBytes: 1000,
            peakQueuedBytes: 1000,
            savedBehindSeconds: 6,
            ioStage: `segment-${step}: Schließen`,
            ioStartedAtMs: performance.now(),
          },
        });
      else f.worker.emit({ type: "progress", status: f.status(step) });
      expect(f.worker.terminated).toBe(false);
      expect(f.store.finish).not.toHaveBeenCalled();
      f.worker.emit({
        type: "committed-media",
        interval: {
          startMs: startMs + (step - 1) * 2000,
          endMs: startMs + step * 2000,
        },
      });
    }
    f.worker.emit({ type: "finished", status: f.status(3, "saved") });
    await stopped;
    expect(f.session.status.state).toBe("saved");
    expect(f.worker.terminated).toBe(true);
    expect(f.store.finish).toHaveBeenCalledOnce();
    expect(vi.getTimerCount()).toBe(0);
  },
);

it("does not let unchanged worker heartbeats extend a stalled native write", async () => {
  const f = await finalizationFixture();
  const metrics = {
    queuedBytes: 1000,
    peakQueuedBytes: 1000,
    savedBehindSeconds: 6,
    ioStage: "original.mp4: Schließen",
    ioStartedAtMs: performance.now(),
  };
  f.worker.emit({ type: "performance", metrics });
  const stopped = f.session.stop();
  for (let step = 0; step < 3; step++) {
    await vi.advanceTimersByTimeAsync(10_000);
    f.worker.emit({ type: "performance", metrics: { ...metrics } });
    f.worker.emit({ type: "progress", status: f.status(0) });
  }
  await stopped;
  expect(f.worker.terminated).toBe(true);
  expect(f.session.status.state).toBe("partial");
  expect(f.session.status.sources[0].error).toContain(
    "Abschlusszeit überschritten",
  );
  const frozen = f.session.performance.get(f.source.id)!;
  expect(frozen.ioEndedAtMs).toBeDefined();
  await vi.advanceTimersByTimeAsync(90_000);
  expect(f.session.performance.get(f.source.id)).toEqual(frozen);
  expect(f.store.finish).toHaveBeenCalledOnce();
});

it("prepares once and captures only after activation, without repeating storage initialization", async () => {
  const f = await finalizationFixture(false);
  expect(f.worker.messages).toEqual(["init"]);
  await vi.advanceTimersByTimeAsync(20_000);
  expect(f.worker.messages).toEqual(["init"]);
  await f.session.start();
  expect(f.worker.messages).toEqual(["init", "capture"]);
  expect(f.store.initialize).toHaveBeenCalledOnce();
  const startMs = performance.now();
  f.worker.emit({ type: "media-start", localStartMs: startMs });
  await vi.advanceTimersByTimeAsync(2000);
  const stopped = f.session.stop();
  f.worker.emit({
    type: "committed-media",
    interval: { startMs, endMs: startMs + 2000 },
  });
  f.worker.emit({
    type: "finished",
    status: { ...f.status(1, "saved"), capturedSeconds: 2 },
  });
  await stopped;
  expect(f.session.status.state).toBe("saved");
});
it("cancels a prepared recorder without ever attaching a capture stream", async () => {
  const f = await finalizationFixture(false);
  const stopped = f.session.stop();
  f.worker.emit({
    type: "finished",
    status: { ...f.status(0, "failed"), capturedSeconds: 0 },
  });
  await stopped;
  await expect(f.session.start()).rejects.toMatchObject({ name: "AbortError" });
  expect(f.worker.messages).not.toContain("capture");
  expect(f.worker.terminated).toBe(true);
  expect(f.session.status.state).toBe("partial");
  expect(vi.getTimerCount()).toBe(0);
});

it.each(["late-start", "early-end"])(
  "persists a %s as partial even when the worker certifies its existing bytes",
  async (problem) => {
    const f = await finalizationFixture();
    const started = performance.now();
    await vi.advanceTimersByTimeAsync(4000);
    if (problem === "late-start")
      f.worker.emit({ type: "media-start", localStartMs: started + 3900 });
    const stopped = f.session.stop();
    const mediaStart = problem === "late-start" ? started + 3900 : started;
    const seconds = problem === "late-start" ? 0.033333 : 1;
    f.worker.emit({
      type: "committed-media",
      interval: { startMs: mediaStart, endMs: mediaStart + seconds * 1000 },
    });
    f.worker.emit({
      type: "finished",
      status: {
        ...f.status(1, "saved"),
        savedSeconds: seconds,
        capturedSeconds: seconds,
      },
    });
    await stopped;
    expect(f.session.status.state).toBe("partial");
    expect(f.session.status.sources[0].error).toContain(
      "Aufnahme unvollständig",
    );
    expect(f.store.finish).toHaveBeenCalledWith(
      f.session.meta,
      expect.objectContaining({
        timing: expect.objectContaining({
          startMs: started,
          stopMs: started + 4000,
        }),
        sources: [expect.objectContaining({ state: "partial" })],
        issues: [expect.stringContaining("Aufnahme unvollständig")],
      }),
    );
  },
);

it("enforces the two-minute overall limit even if I/O keeps changing", async () => {
  const f = await finalizationFixture();
  const stopped = f.session.stop();
  for (let step = 1; step <= 5; step++) {
    await vi.advanceTimersByTimeAsync(20_000);
    f.worker.emit({
      type: "performance",
      metrics: {
        queuedBytes: 1000,
        peakQueuedBytes: 1000,
        savedBehindSeconds: 6,
        ioStage: `retry-${step}: Schließen`,
        ioStartedAtMs: performance.now(),
      },
    });
    expect(f.worker.terminated).toBe(false);
  }
  await vi.advanceTimersByTimeAsync(20_000);
  await stopped;
  expect(f.worker.terminated).toBe(true);
  expect(f.session.status.state).toBe("partial");
  f.worker.emit({ type: "finished", status: f.status(3, "saved") });
  expect(f.session.status.state).toBe("partial");
  expect(f.store.finish).toHaveBeenCalledOnce();
  expect(vi.getTimerCount()).toBe(0);
});

it("reports missing media activity during a take and drains only the stalled source", async () => {
  const f = await finalizationFixture(true, 2);
  f.store.clock = vi.fn(async () => {});
  const requests = vi.spyOn(f.worker, "postMessage");
  const frozen = { ...f.status(1, "recording"), capturedSeconds: 2 };
  f.worker.emit({ type: "progress", status: { ...frozen } });
  f.workers[1].emit({
    type: "progress",
    status: { ...f.status(1, "recording", 1), capturedSeconds: 2 },
  });
  try {
    await vi.advanceTimersByTimeAsync(7999);
    expect(f.worker.messages).not.toContain("stop");
    f.workers[1].emit({
      type: "progress",
      status: { ...f.status(4, "recording", 1), capturedSeconds: 8 },
    });
    // Metadata movement, unchanged status and repeated start messages are not
    // proof that this source has captured or committed any new media.
    f.worker.emit({
      type: "performance",
      metrics: {
        queuedBytes: 1000,
        peakQueuedBytes: 1000,
        savedBehindSeconds: 0,
        ioStage: "clock.json: Schließen",
        ioStartedAtMs: performance.now(),
      },
    });
    f.worker.emit({ type: "progress", status: { ...frozen } });
    f.worker.emit({ type: "media-start", localStartMs: performance.now() });
    await vi.advanceTimersByTimeAsync(1);
    expect(f.worker.messages).not.toContain("stop");
    const request = requests.mock.calls.find(([m]) => m.type === "health")![0];
    f.worker.emit({
      type: "health",
      requestId: request.requestId,
      status: { ...frozen },
    });
    expect(f.worker.messages).toContain("stop");
    expect(f.workers[1].messages).not.toContain("stop");
    expect(f.workers.every((worker) => !worker.terminated)).toBe(true);
    expect(f.source.track.stop).not.toHaveBeenCalled();
    expect(f.store.finish).not.toHaveBeenCalled();
    expect(f.session.status.state).toBe("recording");
    expect(f.session.status.sources[0]).toMatchObject({
      ...frozen,
      state: "partial",
      error: expect.stringContaining("Keine neuen Aufnahmedaten"),
    });
    f.worker.emit({
      type: "finished",
      status: { ...f.status(1, "saved"), capturedSeconds: 2 },
    });
    expect(f.worker.terminated).toBe(true);
    expect(f.workers[1].terminated).toBe(false);
    expect(f.session.status.sources[0].state).toBe("partial");
    expect(f.session.status.sources[0].error).toContain(
      "Keine neuen Aufnahmedaten",
    );
  } finally {
    const stopped = f.session.stop();
    for (const [index, worker] of f.workers.entries())
      if (!worker.terminated)
        worker.emit({
          type: "finished",
          status: { ...f.status(4, "saved", index), capturedSeconds: 8 },
        });
    await stopped;
    requests.mockRestore();
    expect(vi.getTimerCount()).toBe(0);
  }
});

it("bounds missing media activity before the first sample and preserves its cause through a stalled drain", async () => {
  const f = await finalizationFixture();
  f.store.clock = vi.fn(async () => {});
  try {
    await vi.advanceTimersByTimeAsync(7999);
    expect(f.worker.messages).not.toContain("stop");
    await vi.advanceTimersByTimeAsync(1);
    expect(f.worker.messages).toContain("health");
    expect(f.worker.messages).not.toContain("stop");
    await vi.advanceTimersByTimeAsync(1999);
    expect(f.worker.messages).not.toContain("stop");
    await vi.advanceTimersByTimeAsync(1);
    expect(f.worker.messages).toContain("stop");
    expect(f.worker.terminated).toBe(false);
    expect(f.session.status.sources[0]).toMatchObject({
      state: "failed",
      savedSeconds: 0,
      capturedSeconds: 0,
      bytes: 0,
      segments: 0,
      error: expect.stringContaining("antwortet nicht auf die Zustandsprüfung"),
    });
    await vi.advanceTimersByTimeAsync(29_999);
    expect(f.worker.terminated).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(f.worker.terminated).toBe(true);
    const error = f.session.status.sources[0].error;
    expect(error).toContain("antwortet nicht auf die Zustandsprüfung");
    expect(error).toContain("Abschlusszeit überschritten");
    expect(f.store.finish).not.toHaveBeenCalled();
    f.worker.emit({ type: "finished", status: f.status(20, "saved") });
    expect(f.session.status.sources[0].error).toBe(error);
    expect(f.session.status.sources[0].segments).toBe(0);
  } finally {
    const stopped = f.session.stop();
    if (!f.worker.terminated)
      f.worker.emit({ type: "finished", status: f.status(0, "failed") });
    await stopped;
    expect(vi.getTimerCount()).toBe(0);
  }
});

it("renews media activity on actual capture or verified segment progress and cancels it on stop", async () => {
  const f = await finalizationFixture();
  f.store.clock = vi.fn(async () => {});
  try {
    for (let step = 1; step <= 4; step++) {
      await vi.advanceTimersByTimeAsync(7999);
      f.worker.emit({
        type: "progress",
        status: {
          ...f.status(step * 4, "recording"),
          capturedSeconds: step * 8,
        },
      });
      expect(f.worker.messages).not.toContain("stop");
      expect(f.worker.terminated).toBe(false);
      expect(f.session.status.sources[0].error).toBeUndefined();
    }
  } finally {
    const stopped = f.session.stop();
    f.worker.emit({
      type: "finished",
      status: { ...f.status(16, "saved"), capturedSeconds: 32 },
    });
    await stopped;
    expect(vi.getTimerCount()).toBe(0);
  }
});

it("checks fresh media activity after delayed notifications and ignores an old health reply", async () => {
  const f = await finalizationFixture();
  f.store.clock = vi.fn(async () => {});
  const requests = vi.spyOn(f.worker, "postMessage");
  f.worker.emit({
    type: "progress",
    status: { ...f.status(1, "recording"), capturedSeconds: 2 },
  });
  try {
    await vi.advanceTimersByTimeAsync(8000);
    const request = requests.mock.calls.find(([m]) => m.type === "health")![0];
    await vi.advanceTimersByTimeAsync(1999);
    expect(f.worker.messages).not.toContain("stop");
    f.worker.emit({
      type: "health",
      requestId: request.requestId,
      status: { ...f.status(1, "recording"), capturedSeconds: 8 },
    });
    expect(f.session.status.sources[0].capturedSeconds).toBe(8);
    await vi.advanceTimersByTimeAsync(8000);
    const latest = requests.mock.calls
      .filter(([m]) => m.type === "health")
      .at(-1)![0];
    expect(latest.requestId).not.toBe(request.requestId);
    f.worker.emit({
      type: "health",
      requestId: request.requestId,
      status: { ...f.status(1, "recording"), capturedSeconds: 2 },
    });
    expect(f.session.status.sources[0].capturedSeconds).toBe(8);
    f.worker.emit({
      type: "health",
      requestId: latest.requestId,
      status: { ...f.status(4, "recording"), capturedSeconds: 8 },
    });
    expect(f.session.status.sources[0].savedSeconds).toBe(8);
    expect(f.worker.messages).not.toContain("stop");
    expect(f.worker.terminated).toBe(false);
  } finally {
    const stopped = f.session.stop();
    f.worker.emit({
      type: "finished",
      status: { ...f.status(4, "saved"), capturedSeconds: 8 },
    });
    await stopped;
    requests.mockRestore();
    expect(vi.getTimerCount()).toBe(0);
  }
});
