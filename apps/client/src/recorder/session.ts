import pcmWorkletUrl from "./pcm-worklet.js?url";
import RecorderWorker from "./worker.ts?worker&inline";
import {
  profiles,
  type CaptureManager,
  type CaptureSource,
  type Quality,
} from "../capture/manager.js";
import {
  LocalStore,
  UnfinishedRecordingUnavailableError,
  holdOriginals,
} from "../storage/store.js";
import { SessionClock } from "../core/clock.js";
import { backgroundStorage } from "../storage/activity.js";
import { storageDeadline } from "../storage/deadline.js";
import {
  sharedRecordingStatus,
  sourceKindLabel,
} from "../../../../packages/protocol/src/index.js";
import type {
  RecordingMeta,
  RecordingStatus,
  SourceStatus,
  TakeMarker,
  TrackMeta,
} from "../../../../packages/protocol/src/index.js";
import type { Init, RecorderPerformance } from "./worker.js";
import {
  coverageIssue,
  type CaptureWindow,
  type MediaInterval,
} from "../../../../packages/protocol/src/coverage.js";

const FINALIZE_IDLE_MS = 30_000;
const FINALIZE_MAX_MS = 120_000;
const FINALIZE_METADATA_MS = 30_000;
const CAPTURE_IDLE_MS = 8_000;
const CAPTURE_REPLY_MS = 2_000;
export const GROUP_START_MAX_LATENESS_MS = 250;
const RESTART_GAP =
  "Das erneute Öffnen der Seite hat die lokale Aufnahme unterbrochen.";

type Runner = {
  sourceId: string;
  stop: (reason?: string) => void;
  finished: Promise<SourceStatus>;
  ready: Promise<void>;
  firstMedia: Promise<number | undefined>;
  enroll: () => void;
  activate: () => void;
  cleanup: () => void;
};
export class RecordingSession extends EventTarget {
  status: RecordingStatus;
  meta: RecordingMeta;
  readonly performance = new Map<string, RecorderPerformance>();
  private runners: Runner[] = [];
  private releaseLock: (() => void) | null = null;
  private releaseOriginals: (() => void) | null = null;
  private stopping: Promise<void> | null = null;
  private preparation: Promise<void> | null = null;
  private active = false;
  private stopRequested = false;
  private sourceChange: Promise<void> | null = null;
  private candidate: Runner | null = null;
  private readonly sourceTimes = new Map<string, Partial<CaptureWindow>>();
  private readonly preparationFailures = new Map<string, SourceStatus>();
  private predecessor: RecordingMeta | null = null;
  private resuming: Promise<void> | null = null;
  private resumeCommitted = false;
  private timing: CaptureWindow | null = null;
  private readonly mediaStarts = new Map<string, number>();
  private readonly committedMedia = new Map<string, MediaInterval[]>();
  private issues: string[] = [];
  private statusTimer: ReturnType<typeof setInterval> | null = null;
  private startedAtMs = performance.now();
  private timelineStartMs = this.startedAtMs;
  private lastClockAt = 0;
  private clockWriting = false;
  private readonly clockTracks: TrackMeta[] = [];
  private reportedErrors = new Set<string>();
  private metadataJobs = new Set<Promise<unknown>>();
  get elapsedSeconds() {
    return (performance.now() - this.timelineStartMs) / 1000;
  }
  get savedThroughSeconds() {
    const progress = this.status.sources.map((source) => ({
      active: this.hasSource(source.trackId),
      end:
        ((this.mediaStarts.get(source.trackId) ??
          this.sourceTimes.get(source.trackId)?.startMs ??
          this.startedAtMs) -
          this.startedAtMs) /
          1000 +
        source.savedSeconds,
    }));
    const active = progress.filter((source) => source.active);
    return active.length
      ? Math.max(0, Math.min(...active.map((source) => source.end)))
      : Math.max(0, ...progress.map((source) => source.end));
  }
  get sourcesEditable() {
    return this.active && !this.stopRequested && !this.sourceChange;
  }
  get resumePending() {
    return !!this.resumeAt && !this.resumeCommitted;
  }
  get resumed() {
    return this.resumeCommitted;
  }
  hasSource(id: string) {
    return (
      this.meta.trackIds.includes(id) &&
      !this.predecessor?.trackIds.includes(id) &&
      !this.preparationFailures.has(id) &&
      this.sourceTimes.get(id)?.stopMs === undefined
    );
  }
  private ended = (event: Event) => {
    const source = (event as CustomEvent<CaptureSource>).detail;
    if (this.hasSource(source.id)) {
      void this.event("device-ended", { trackId: source.id });
      this.runners
        .find((r) => r.sourceId === source.id)
        ?.stop("Gerät wurde getrennt. Gesicherte Segmente bleiben erhalten.");
    }
  };
  constructor(
    readonly store: LocalStore,
    readonly capture: CaptureManager,
    readonly clock: SessionClock,
    readonly sources: CaptureSource[],
    recordingId: string,
    participantId: string,
    participantName: string,
    readonly quality: Quality,
    context?: Pick<
      RecordingMeta,
      "roomId" | "sessionName" | "sessionStartedAt" | "purpose"
    >,
    private readonly resumeAt?: () => number,
  ) {
    super();
    this.meta = {
      formatVersion: 1,
      recordingId,
      participantId,
      participantName,
      createdAt: new Date().toISOString(),
      appVersion: "0.1.0",
      trackIds: sources.map((s) => s.id),
      ...context,
    };
    this.status = { recordingId, state: "recording", sources: [] };
  }
  private publish() {
    this.dispatchEvent(new Event("change"));
  }
  prepare(sourceDeadline?: number): Promise<void> {
    const operation = (this.preparation ??= this.initialize(sourceDeadline));
    return operation.catch(async (error) => {
      await this.stop();
      throw error;
    });
  }
  private checkOpen() {
    if (this.stopRequested)
      throw new DOMException("Aufnahmevorbereitung abgebrochen.", "AbortError");
  }
  async addSource(source: CaptureSource, previousId?: string) {
    if (!this.sourcesEditable)
      throw new Error(
        "Quellenwechsel ist während des Aufnahmeabschlusses nicht möglich.",
      );
    if (this.meta.trackIds.includes(source.id))
      throw new Error("Diese Aufnahmespur wurde bereits verwendet.");
    if (this.meta.trackIds.length >= 16)
      throw new Error("Dieser Take enthält bereits 16 Aufnahmespuren.");
    const operation = this.enrollSource(source, previousId);
    this.sourceChange = operation;
    try {
      await operation;
    } finally {
      this.sourceChange = null;
    }
  }
  private async enrollSource(source: CaptureSource, previousId?: string) {
    const context = await this.capture.audioContext();
    if (source.kind === "audio") await prepareAudioClock(context);
    this.checkOpen();
    const proposed = {
      ...this.meta,
      trackIds: [...this.meta.trackIds, source.id],
    };
    const runner = this.createRunner(source, context, proposed, false);
    this.candidate = runner;
    let committed = false;
    try {
      await runner.ready;
      this.checkOpen();
      if (source.track.readyState !== "live")
        throw new Error(`${source.label}: Gerät nicht verfügbar.`);
      this.meta = await this.store.reviseRecording(this.meta, {
        add: source.id,
      });
      this.runners.push(runner);
      this.sources.push(source);
      committed = true;
      runner.enroll();
      const startMs = performance.now();
      this.sourceTimes.set(source.id, { startMs });
      this.checkOpen();
      this.capture.updateTrackMute(source);
      runner.activate();
      if (previousId) {
        const firstMedia = await runner.firstMedia;
        this.checkOpen();
        if (firstMedia === undefined || source.track.readyState !== "live")
          throw new Error(
            `${source.label}: Keine Aufnahmedaten vom Ersatzgerät.`,
          );
        this.sourceTimes.set(source.id, {
          startMs: Math.max(startMs, firstMedia),
        });
        this.removeSource(previousId);
      }
    } catch (error) {
      if (committed) {
        this.removeSource(
          source.id,
          performance.now(),
          error instanceof Error ? error.message : String(error),
        );
      } else {
        runner.cleanup();
      }
      throw error;
    } finally {
      this.candidate = null;
    }
  }
  removeSource(id: string, at = performance.now(), reason?: string) {
    if (this.stopRequested || !this.hasSource(id)) return;
    this.sourceTimes.set(id, { ...this.sourceTimes.get(id), stopMs: at });
    this.runners.find((runner) => runner.sourceId === id)?.stop(reason);
  }
  private async initialize(sourceDeadline?: number) {
    if (!this.sources.length)
      throw new Error("Keine Aufnahmequellen ausgewählt.");
    await new Promise<void>((resolve, reject) => {
      void navigator.locks
        .request(
          `localtake-recorder-${this.meta.participantId}`,
          { ifAvailable: true },
          async (lock) => {
            if (!lock) {
              reject(
                new Error(
                  "Ein anderer Tab zeichnet bereits für diesen Teilnehmer auf.",
                ),
              );
              return;
            }
            await new Promise<void>((release) => {
              this.releaseLock = release;
              resolve();
            });
          },
        )
        .catch(reject);
    });
    this.checkOpen();
    this.releaseOriginals = await holdOriginals(this.meta);
    this.checkOpen();
    let recording = this.meta;
    await storageDeadline(
      async (signal) => {
        if (this.resumeAt) {
          const previous = await this.store.unfinishedRecording(this.meta);
          signal.throwIfAborted();
          this.resumeAt();
          const trackIds = [...previous.trackIds, ...this.meta.trackIds];
          if (
            trackIds.length > 16 ||
            new Set(trackIds).size !== trackIds.length
          )
            throw new Error(
              "Für diese Quellen sind im Take keine freien Aufnahmespuren verfügbar.",
            );
          this.predecessor = previous;
          recording = { ...previous, trackIds };
        } else {
          await this.store.initialize(this.meta);
        }
      },
      "Aufnahmemetadaten vorbereiten",
      30_000,
    );
    this.checkOpen();
    const context = await this.capture.audioContext();
    let audioError: string | undefined;
    if (
      this.sources.some(
        (source) =>
          source.kind === "audio" && source.track.readyState === "live",
      )
    ) {
      try {
        await context.audioWorklet.addModule(pcmWorkletUrl);
        await prepareAudioClock(context);
      } catch (error) {
        audioError = error instanceof Error ? error.message : String(error);
      }
    }
    this.checkOpen();
    this.capture.addEventListener("ended", this.ended);
    const prepared = await Promise.allSettled(
      this.sources.map(async (source) => {
        if (source.track.readyState !== "live")
          throw new Error("Gerät nicht verfügbar.");
        if (source.kind === "audio" && audioError !== undefined)
          throw new Error(audioError);
        const runner = this.createRunner(
          source,
          context,
          recording,
          true,
          sourceDeadline,
        );
        this.runners.push(runner);
        try {
          await runner.ready;
          if (source.track.readyState !== "live")
            throw new Error("Gerät nicht verfügbar.");
        } catch (error) {
          runner.stop(error instanceof Error ? error.message : String(error));
          throw error;
        }
      }),
    );
    this.checkOpen();
    for (const [index, result] of prepared.entries()) {
      if (result.status !== "rejected") continue;
      const source = this.sources[index];
      const error =
        result.reason instanceof Error
          ? result.reason.message
          : String(result.reason);
      const failed: SourceStatus = {
        trackId: source.id,
        label: source.label,
        kind: source.kind,
        state: "failed",
        capturedSeconds: 0,
        savedSeconds: 0,
        bytes: 0,
        segments: 0,
        error: (
          error || "Aufnahmequelle konnte nicht vorbereitet werden."
        ).slice(0, 300),
      };
      this.preparationFailures.set(source.id, failed);
      this.status.sources = [
        ...this.status.sources.filter((status) => status.trackId !== source.id),
        failed,
      ];
    }
    if (
      this.runners.every((runner) =>
        this.status.sources.some(
          (status) => status.trackId === runner.sourceId && status.error,
        ),
      )
    )
      throw new Error("Keine vorbereitete Aufnahmequelle ist verfügbar.");
  }
  async start(expectedStartMs?: number) {
    try {
      await this.prepare();
      this.checkOpen();
      if (this.active) return;
      if (
        expectedStartMs !== undefined &&
        (!Number.isFinite(expectedStartMs) ||
          performance.now() - expectedStartMs > GROUP_START_MAX_LATENESS_MS)
      )
        throw new Error("Gemeinsamer Aufnahmestart verpasst.");
      const failures = new Map<string, string>();
      for (const source of this.sources) {
        const status = this.status.sources.find((s) => s.trackId === source.id);
        const error =
          this.preparationFailures.get(source.id)?.error ??
          status?.error ??
          (source.track.readyState === "live"
            ? undefined
            : "Gerät nicht verfügbar.");
        if (error) failures.set(source.id, error);
      }
      if (this.runners.every((runner) => failures.has(runner.sourceId)))
        throw new Error("Keine vorbereitete Aufnahmequelle ist verfügbar.");
      if (this.resumeAt && this.predecessor) {
        const resuming = this.activateResume(
          this.predecessor,
          this.resumeAt,
          failures,
        );
        this.resuming = resuming;
        try {
          await resuming;
        } finally {
          this.resuming = null;
        }
      } else {
        this.startedAtMs = expectedStartMs ?? performance.now();
        this.timelineStartMs = this.startedAtMs;
        this.activateRunners(failures);
      }
      this.checkOpen();
      this.statusTimer = setInterval(() => {
        this.publish();
        if (
          !this.clockWriting &&
          performance.now() - this.lastClockAt >= 10_000
        ) {
          this.lastClockAt = performance.now();
          this.clockWriting = true;
          void this.writeMetadata(
            this.store.observeClock(
              this.meta,
              this.clockTracks.filter(
                (t) =>
                  this.mediaStarts.has(t.trackId) && this.hasSource(t.trackId),
              ),
              this.clock.snapshot(),
              performance.now(),
            ),
          ).finally(() => {
            this.clockWriting = false;
          });
        }
      }, 500);
      this.publish();
    } catch (error) {
      await this.stop();
      throw error;
    }
  }
  private async activateResume(
    previous: RecordingMeta,
    resumeAt: () => number,
    failures: ReadonlyMap<string, string>,
  ) {
    resumeAt();
    await backgroundStorage(
      [this.store.root],
      "Originalsegmente vor der Wiederaufnahme prüfen",
      async (activity) => {
        const store = this.store.withActivity(activity);
        const originals = await store.scan(
          previous.recordingId,
          previous.participantId,
          { firstVerifiedSegment: true },
        );
        activity.check();
        if (originals.incompleteRead && !originals.segments.length)
          throw new Error(
            "Die Originalsegmente sind gerade nicht vollständig lesbar.",
          );
        if (
          !originals.segments.some((segment) =>
            previous.trackIds.includes(segment.trackId),
          )
        )
          throw new UnfinishedRecordingUnavailableError();
      },
    );
    this.checkOpen();
    resumeAt();
    const additions = this.sources.map((source) => source.id);
    try {
      this.meta = await this.store.reviseRecording(previous, {
        add: additions,
      });
      // Recheck the room after writing the extension. Until activation no new
      // samples can exist, so a failed admission can restore the open take.
      this.checkOpen();
      this.timelineStartMs = resumeAt();
      this.startedAtMs = performance.now();
      this.activateRunners(failures);
      this.resumeCommitted = true;
      this.issues.push(RESTART_GAP);
    } catch (error) {
      this.meta = await this.store.restoreUnstartedExtension(
        previous,
        additions,
      );
      throw error;
    }
  }
  private activateRunners(failures: ReadonlyMap<string, string>) {
    this.timing = { startMs: this.startedAtMs, stopMs: this.startedAtMs };
    let activated = false;
    for (const runner of this.runners) {
      const failure = failures.get(runner.sourceId);
      if (failure) {
        this.removeSource(runner.sourceId, this.startedAtMs, failure);
        continue;
      }
      try {
        runner.activate();
        activated = true;
      } catch (error) {
        this.removeSource(
          runner.sourceId,
          this.startedAtMs,
          error instanceof Error ? error.message : String(error),
        );
      }
    }
    if (!activated)
      throw new Error("Keine vorbereitete Aufnahmequelle konnte starten.");
    this.active = true;
  }
  private createRunner(
    source: CaptureSource,
    context: AudioContext,
    recording = this.meta,
    enrolled = true,
    sourceDeadline?: number,
  ): Runner {
    const settings = source.track.getSettings();
    const channels =
      source.kind === "audio"
        ? Math.max(1, Math.min(32, settings.channelCount || 1))
        : undefined;
    const track: TrackMeta = {
      formatVersion: 1,
      trackId: source.id,
      epochId: crypto.randomUUID(),
      label: sourceKindLabel(source.kind),
      kind: source.kind,
      codec: source.kind === "audio" ? "pcm-f32" : "avc",
      width: settings.width,
      height: settings.height,
      frameRate:
        settings.frameRate || (source.kind === "audio" ? undefined : 30),
      bitrate:
        source.kind === "audio" ? undefined : profiles[this.quality].bitrate,
      sampleRate: source.kind === "audio" ? context.sampleRate : undefined,
      channels,
      localStartMs: performance.now(),
      clock: this.clock.snapshot(),
      settings: {
        ...Object.fromEntries(
          Object.entries(settings).filter(
            ([key, value]) =>
              [
                "width",
                "height",
                "frameRate",
                "sampleRate",
                "sampleSize",
                "channelCount",
                "echoCancellation",
                "noiseSuppression",
                "autoGainControl",
                "resizeMode",
              ].includes(key) &&
              ["string", "number", "boolean"].includes(typeof value),
          ),
        ),
        synthetic: Boolean(source.synthetic),
        encoderAccelerationPreference:
          source.encoderPreference || "prefer-hardware",
        timing:
          source.kind === "audio"
            ? "AudioContext clock with monotonic render-frame correction; input hardware latency uncalibrated"
            : "first-frame arrival estimate; capture latency uncalibrated",
      },
    };
    // A long-lived tab must retain the recorder of its own release. Loading a
    // hashed worker URL only at record time fails after that release is removed.
    const worker = new RecorderWorker();
    let node: AudioWorkletNode | undefined,
      input: MediaStreamAudioSourceNode | undefined,
      silent: GainNode | undefined,
      channel: MessageChannel | undefined,
      processor: MediaStreamTrackProcessor | undefined;
    let resolveFinished: (status: SourceStatus) => void;
    let timeout: ReturnType<typeof setTimeout> | undefined;
    let captureTimeout: ReturnType<typeof setTimeout> | undefined;
    let maximumTimeout: ReturnType<typeof setTimeout> | undefined;
    let readyTimeout: ReturnType<typeof setTimeout> | undefined;
    let resolveReady: () => void;
    let rejectReady: (error: Error) => void;
    let resolveFirstMedia: (at: number | undefined) => void;
    let ready = false;
    const prepared = new Promise<void>((resolve, reject) => {
      resolveReady = resolve;
      rejectReady = reject;
    });
    void prepared.catch(() => undefined);
    const firstMedia = new Promise<number | undefined>((resolve) => {
      resolveFirstMedia = resolve;
    });
    const readyBy = Math.min(
      performance.now() + 35_000,
      sourceDeadline ?? Infinity,
    );
    const rejectUnready = () =>
      rejectReady(
        new Error(
          `${source.label}: Aufnahmequelle antwortet beim Start nicht.`,
        ),
      );
    readyTimeout = setTimeout(
      rejectUnready,
      Math.max(0, readyBy - performance.now()),
    );
    const markReady = () => {
      if (performance.now() > readyBy) {
        rejectUnready();
        return;
      }
      ready = true;
      clearTimeout(readyTimeout);
      resolveReady();
    };
    let done = false,
      stopRequested = false,
      cleaned = false,
      activated = false,
      mediaStarted = false,
      healthRequest = 0,
      awaitingHealth: number | undefined,
      forcedError: string | undefined;
    const clearDeadline = () => {
      clearTimeout(timeout);
      clearTimeout(maximumTimeout);
    };
    const cleanup = () => {
      if (cleaned) return;
      cleaned = true;
      resolveFirstMedia(undefined);
      clearDeadline();
      clearTimeout(captureTimeout);
      clearTimeout(readyTimeout);
      const metrics = this.performance.get(source.id);
      if (
        metrics?.ioStartedAtMs !== undefined &&
        metrics.ioEndedAtMs === undefined
      )
        this.performance.set(source.id, {
          ...metrics,
          ioEndedAtMs: performance.now(),
        });
      input?.disconnect();
      node?.disconnect();
      silent?.disconnect();
      node?.port.postMessage({ type: "dispose" });
      node?.port.close();
      channel?.port1.close();
      channel?.port2.close();
      processor = undefined;
      worker.terminate();
    };
    const finished = new Promise<SourceStatus>((resolve) => {
      resolveFinished = resolve;
    });
    void finished.then(() => {
      if (
        enrolled &&
        this.active &&
        !this.stopRequested &&
        this.hasSource(source.id)
      ) {
        this.sourceTimes.set(source.id, {
          ...this.sourceTimes.get(source.id),
          stopMs: performance.now(),
        });
        this.publish();
      }
    });
    let buffered: SourceStatus | undefined;
    const update = (status: SourceStatus) => {
      if (!enrolled) {
        buffered = status;
        return false;
      }
      const index = this.status.sources.findIndex(
        (s) => s.trackId === status.trackId,
      );
      const previous = this.status.sources[index];
      if (
        status.bytes > (previous?.bytes || 0) ||
        status.segments > (previous?.segments || 0)
      )
        progress();
      const advancing =
        status.capturedSeconds > (previous?.capturedSeconds || 0) ||
        status.savedSeconds > (previous?.savedSeconds || 0) ||
        status.bytes > (previous?.bytes || 0) ||
        status.segments > (previous?.segments || 0);
      if (advancing) mediaProgress();
      if (index < 0) this.status.sources.push(status);
      else this.status.sources[index] = status;
      if (status.error && !this.reportedErrors.has(status.trackId)) {
        this.reportedErrors.add(status.trackId);
        this.dispatchEvent(
          new CustomEvent("error", {
            detail: `${status.label}: ${status.error}`,
          }),
        );
      }
      this.publish();
      return advancing;
    };
    const expire = () => {
      if (done) return;
      done = true;
      const current = this.status.sources.find((s) => s.trackId === source.id);
      const failed: SourceStatus = {
        trackId: source.id,
        label: source.label,
        kind: source.kind,
        savedSeconds: 0,
        capturedSeconds: 0,
        bytes: 0,
        segments: 0,
        ...current,
        state: "partial",
        error: [
          forcedError || current?.error,
          "Abschlusszeit überschritten. Bestand über Wiederherstellung prüfen.",
        ]
          .filter(Boolean)
          .join(" ")
          .slice(0, 300),
      };
      update(failed);
      cleanup();
      resolveFinished(failed);
    };
    const stop = (reason?: string) => {
      if (done || stopRequested) return;
      stopRequested = true;
      resolveFirstMedia(undefined);
      clearTimeout(captureTimeout);
      awaitingHealth = undefined;
      forcedError = reason;
      if (!ready)
        rejectReady(
          new DOMException("Aufnahmevorbereitung abgebrochen.", "AbortError"),
        );
      maximumTimeout = setTimeout(expire, FINALIZE_MAX_MS);
      progress();
      if (node) node.port.postMessage({ type: "stop" });
      else worker.postMessage({ type: "stop" });
    };
    // A slow native provider may need more than 30s for all queued segments.
    // Extend only for actual I/O transitions or verified segments, never a
    // repeated heartbeat. A separate hard limit still bounds a busy/retrying worker.
    const progress = () => {
      if (!stopRequested || done) return;
      clearTimeout(timeout);
      timeout = setTimeout(expire, FINALIZE_IDLE_MS);
    };
    // The worker's media-time guard cannot run when input itself falls silent.
    // Keep this deadline independent of metadata I/O and repeated heartbeats.
    const missingMedia = (error: string) => {
      if (done || stopRequested) return;
      stop(error);
      const current = this.status.sources.find((s) => s.trackId === source.id);
      update({
        trackId: source.id,
        label: source.label,
        kind: source.kind,
        savedSeconds: 0,
        capturedSeconds: 0,
        bytes: 0,
        segments: 0,
        ...current,
        state: current?.segments ? "partial" : "failed",
        error,
      });
    };
    const mediaProgress = () => {
      if (!activated || stopRequested || done) return;
      awaitingHealth = undefined;
      clearTimeout(captureTimeout);
      captureTimeout = setTimeout(() => {
        if (done || stopRequested) return;
        awaitingHealth = ++healthRequest;
        // Ask for a fresh snapshot before judging delayed main-thread messages.
        // A blocked worker must also have a finite response deadline.
        captureTimeout = setTimeout(
          () =>
            missingMedia(
              "Aufnahmequelle antwortet nicht auf die Zustandsprüfung. Die Quelle wird beendet; gesicherte Segmente bleiben erhalten.",
            ),
          CAPTURE_REPLY_MS,
        );
        worker.postMessage({ type: "health", requestId: awaitingHealth });
      }, CAPTURE_IDLE_MS);
    };
    worker.onmessage = ({
      data,
    }: MessageEvent<{
      type: string;
      status: SourceStatus;
      metrics?: RecorderPerformance;
      localStartMs?: number;
      requestId?: number;
      interval?: MediaInterval;
    }>) => {
      if (done) return;
      if (data.type === "committed-media" && data.interval) {
        const intervals = this.committedMedia.get(source.id) ?? [];
        intervals.push(data.interval);
        this.committedMedia.set(source.id, intervals);
        return;
      }
      if (data.type === "media-start") {
        if (
          typeof data.localStartMs === "number" &&
          Number.isFinite(data.localStartMs)
        ) {
          this.mediaStarts.set(source.id, data.localStartMs);
          if (!mediaStarted && activated && !stopRequested) {
            mediaStarted = true;
            resolveFirstMedia(data.localStartMs);
            mediaProgress();
          }
        }
        return;
      }
      if (data.type === "performance") {
        if (data.metrics) {
          const previous = this.performance.get(source.id);
          if (
            previous?.ioStage !== data.metrics.ioStage ||
            previous?.ioStartedAtMs !== data.metrics.ioStartedAtMs
          )
            progress();
          this.performance.set(source.id, data.metrics);
        }
        return;
      }
      if (data.type === "ready") {
        markReady();
        return;
      }
      if (data.type === "capture-ready") {
        if (stopRequested) {
          worker.postMessage({ type: "stop" });
          return;
        }
        markReady();
        return;
      }
      if (data.type === "health") {
        if (
          awaitingHealth === undefined ||
          data.requestId !== awaitingHealth ||
          stopRequested
        )
          return;
        awaitingHealth = undefined;
        if (data.status.error) stop(data.status.error);
        if (!update(data.status))
          missingMedia(
            "Keine neuen Aufnahmedaten seit acht Sekunden. Die Quelle wird beendet; gesicherte Segmente bleiben erhalten.",
          );
        return;
      }
      if (data.status.error && ready) stop(data.status.error);
      if (forcedError) {
        data.status.error = forcedError;
        data.status.state = data.status.segments ? "partial" : "failed";
      }
      update(data.status);
      if (data.type === "finished") {
        if (!ready)
          rejectReady(
            new Error(
              `${source.label}: ${data.status.error || "Quelle konnte nicht gestartet werden."}`,
            ),
          );
        done = true;
        cleanup();
        resolveFinished(data.status);
      }
    };
    worker.onerror = (event) => {
      rejectReady(
        new Error(
          `${source.label}: ${event.message || "Recorder-Worker beendet."}`,
        ),
      );
      const current = this.status.sources.find((s) => s.trackId === source.id);
      const failed: SourceStatus = {
        trackId: source.id,
        label: source.label,
        kind: source.kind,
        savedSeconds: 0,
        capturedSeconds: 0,
        bytes: 0,
        segments: 0,
        ...current,
        state: current?.segments ? "partial" : "failed",
        error: event.message || "Recorder-Worker beendet.",
      };
      done = true;
      cleanup();
      update(failed);
      resolveFinished(failed);
    };
    const message: Init = {
      type: "init",
      root: this.store.root,
      area: this.store.area,
      recording,
      track,
      mainTimeOrigin: performance.timeOrigin,
      deferredStart: true,
    };
    const transfers: Transferable[] = [];
    try {
      if (source.kind === "audio") {
        channel = new MessageChannel();
        node = new AudioWorkletNode(context, "localtake-pcm", {
          numberOfInputs: 1,
          numberOfOutputs: 1,
          outputChannelCount: [1],
          channelCount: channels,
          channelCountMode: "explicit",
          processorOptions: { channels },
        });
        input = context.createMediaStreamSource(source.stream);
        silent = context.createGain();
        silent.gain.value = 0;
        input.connect(node);
        node.connect(silent);
        silent.connect(context.destination);
        message.port = channel.port1;
        message.audioAnchor = {
          contextTime: context.currentTime,
          localMs: performance.now(),
        };
        transfers.push(channel.port1);
        worker.postMessage(message, transfers);
        node.port.postMessage(
          { type: "connect", port: channel.port2, deferredStart: true },
          [channel.port2],
        );
      } else {
        worker.postMessage(message);
      }
    } catch (error) {
      // This runner has not entered the session's cleanup list yet.
      cleanup();
      throw error;
    }
    this.clockTracks.push(track);
    return {
      sourceId: source.id,
      finished,
      ready: prepared,
      firstMedia,
      enroll: () => {
        enrolled = true;
        if (buffered) update(buffered);
      },
      activate: () => {
        if (done || stopRequested || source.track.readyState !== "live")
          throw new Error(
            `${source.label}: Aufnahmequelle konnte nicht gestartet werden.`,
          );
        activated = true;
        mediaProgress();
        if (node) node.port.postMessage({ type: "start" });
        else {
          processor = new MediaStreamTrackProcessor({
            track: source.track,
            maxBufferSize: 3,
          });
          worker.postMessage(
            { type: "capture", readable: processor.readable },
            [processor.readable],
          );
        }
      },
      stop,
      cleanup,
    };
  }
  marker(marker: TakeMarker) {
    if (!this.timing || this.stopping) return Promise.resolve(false);
    const recording = this.meta;
    const event = {
      type: "marker",
      formatVersion: 1,
      localMs: this.timelineStartMs + marker.seconds * 1000,
      recordingId: recording.recordingId,
      markerId: marker.id,
      kind: marker.kind,
      name: marker.name ?? "",
      seconds: marker.seconds,
      by: marker.by,
    };
    const write = () => this.store.event(recording, event, marker.id);
    // Keep both attempts in the metadata job awaited by the finalizer.
    return this.writeMetadata(write().catch(write));
  }
  async event(
    type: string,
    fields: Record<string, unknown> = {},
    eventId?: string,
  ) {
    if (this.stopping) return false;
    return this.writeMetadata(
      this.store.event(
        this.meta,
        {
          type,
          localMs: performance.now(),
          ...fields,
        },
        eventId,
      ),
    );
  }
  private writeMetadata(operation: Promise<unknown>) {
    const job = operation.then(
      () => true,
      (error) => {
        this.metadataError(error);
        return false;
      },
    );
    this.metadataJobs.add(job);
    void job.then(() => this.metadataJobs.delete(job));
    return job;
  }
  private metadataError(error: unknown) {
    if (this.issues.length < 1000)
      this.issues.push(`Metadaten: ${String(error).slice(0, 480)}`);
    this.dispatchEvent(new CustomEvent("error", { detail: String(error) }));
  }
  stop(expectedStopMs = performance.now()): Promise<void> {
    if (!this.stopRequested) {
      this.stopRequested = true;
      if (this.timing)
        this.timing.stopMs = Math.max(this.timing.startMs, expectedStopMs);
      this.runners.forEach((r) => r.stop());
      this.candidate?.stop();
    }
    return (this.stopping ??= this.finalize());
  }
  private async finalize() {
    if (this.statusTimer) clearInterval(this.statusTimer);
    this.capture.removeEventListener("ended", this.ended);
    this.status.state = "finalizing";
    this.publish();
    await this.preparation?.catch(() => undefined);
    await this.resuming?.catch(() => undefined);
    let sourceChangeSettled = true;
    try {
      const change = this.sourceChange;
      if (change) {
        await storageDeadline(
          () => change.catch(() => undefined),
          "Quellenwechsel abschließen",
          FINALIZE_METADATA_MS,
        );
      }
    } catch (error) {
      sourceChangeSettled = false;
      this.metadataError(error);
    }
    const sources = await Promise.all(this.runners.map((r) => r.finished));
    for (const failed of this.preparationFailures.values()) {
      if (!sources.some((source) => source.trackId === failed.trackId))
        sources.push(failed);
    }
    try {
      await storageDeadline(
        () => Promise.all([...this.metadataJobs]),
        "Aufnahmemetadaten abschließen",
        FINALIZE_METADATA_MS,
      );
    } catch (error) {
      this.metadataError(error);
    }
    this.status.sources = sources;
    if (!this.active)
      this.issues.push("Aufnahme wurde vor dem Start abgebrochen.");
    const trackWindows: NonNullable<RecordingMeta["trackWindows"]> = [];
    if (this.timing)
      for (const source of sources) {
        const times = this.sourceTimes.get(source.trackId);
        const start = Math.min(
          this.timing.stopMs,
          Math.max(this.timing.startMs, times?.startMs ?? this.timing.startMs),
        );
        const stop = Math.max(
          start,
          Math.min(this.timing.stopMs, times?.stopMs ?? this.timing.stopMs),
        );
        const window = {
          trackId: source.trackId,
          startMs: start,
          stopMs: stop,
        };
        if (times) trackWindows.push(window);
        const startMs = this.mediaStarts.get(source.trackId);
        const track = this.clockTracks.find(
          (t) => t.trackId === source.trackId,
        );
        const issue = coverageIssue(
          {
            label: source.label,
            startMs,
            endMs:
              startMs === undefined
                ? undefined
                : startMs + source.capturedSeconds * 1000,
            savedMs: source.savedSeconds * 1000,
            frameRate: track?.frameRate,
            intervals: this.committedMedia.get(source.trackId) ?? [],
          },
          window,
        );
        if (issue) {
          this.issues.push(issue);
          source.state = "partial";
          source.error = (
            source.error ? `${source.error} · ${issue}` : issue
          ).slice(0, 300);
        }
      }
    const finalState =
      !this.issues.length &&
      sources.length === this.sources.length &&
      sources.every((s) => s.state === "saved")
        ? "saved"
        : "partial";
    try {
      if (!sourceChangeSettled || this.resumePending) {
        this.status.state = "partial";
        return;
      }
      await storageDeadline(
        async (signal) => {
          if (this.predecessor) {
            const previousIds = new Set(this.predecessor.trackIds);
            const inventory = await this.store.scan(
              this.meta.recordingId,
              this.meta.participantId,
            );
            signal.throwIfAborted();
            const verified = new Map<string, SourceStatus>();
            for (const track of inventory.tracks) {
              if (
                !previousIds.has(track.trackId) ||
                verified.has(track.trackId)
              )
                continue;
              verified.set(track.trackId, {
                trackId: track.trackId,
                label: track.label,
                kind: track.kind,
                state: "partial",
                capturedSeconds: 0,
                savedSeconds: 0,
                segments: 0,
                bytes: 0,
                error: RESTART_GAP,
              });
            }
            for (const segment of inventory.segments) {
              const status = verified.get(segment.trackId);
              if (!status) continue;
              status.savedSeconds += segment.mediaDurationUs / 1e6;
              status.capturedSeconds = status.savedSeconds;
              status.segments++;
              status.bytes += segment.byteLength;
            }
            sources.unshift(...verified.values());
          } else if (trackWindows.length) {
            this.meta = await this.store.reviseRecording(this.meta, {
              trackWindows,
            });
          }
          signal.throwIfAborted();
          const stored = sharedRecordingStatus({
            recordingId: this.meta.recordingId,
            state: finalState,
            sources,
          });
          const hardwareLabels = [
            ...new Set(this.sources.map((source) => source.label)),
          ].filter(Boolean);
          await this.store.finish(this.meta, {
            formatVersion: 1,
            recordingId: this.meta.recordingId,
            participantId: this.meta.participantId,
            finishedAt: new Date().toISOString(),
            sources: stored.sources,
            issues: this.issues.map((issue) =>
              hardwareLabels.reduce(
                (text, label) => text.replaceAll(label, "Aufnahmequelle"),
                issue,
              ),
            ),
            // A page restart changes the monotonic origin. The track clocks
            // retain both sets of timestamps without asserting a shared window.
            ...(this.timing && !this.predecessor
              ? { timing: this.timing }
              : {}),
          });
        },
        "Aufnahmeabschluss speichern",
        FINALIZE_METADATA_MS,
      );
      this.status.state = finalState;
    } catch (error) {
      this.status.state = "partial";
      this.dispatchEvent(new CustomEvent("error", { detail: String(error) }));
    } finally {
      this.runners.forEach((r) => r.cleanup());
      this.releaseLock?.();
      this.releaseOriginals?.();
      this.publish();
    }
  }
}

// Chromium can switch audio render clocks when its first worklet starts.
// Establish a continuous clock before attaching any actual recording sources.
async function prepareAudioClock(context: AudioContext) {
  const node = new AudioWorkletNode(context, "localtake-pcm", {
    numberOfInputs: 0,
    numberOfOutputs: 1,
    outputChannelCount: [1],
    processorOptions: { channels: 1, warmup: true },
  });
  let silent: GainNode | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    silent = context.createGain();
    silent.gain.value = 0;
    await new Promise<void>((resolve, reject) => {
      node.port.onmessage = ({ data }) => {
        if (data.type === "ready") resolve();
      };
      node.onprocessorerror = () =>
        reject(new Error("Audio-Vorbereitung fehlgeschlagen."));
      timer = setTimeout(
        () =>
          reject(
            new Error(
              "Die Audiozeitbasis ist nicht bereit. Geräte prüfen und Probe erneut starten.",
            ),
          ),
        3000,
      );
      node.connect(silent!);
      silent!.connect(context.destination);
    });
  } finally {
    clearTimeout(timer);
    node.port.postMessage({ type: "dispose" });
    node.port.close();
    node.disconnect();
    silent?.disconnect();
  }
}
