import {
  CaptureManager,
  profiles,
  type AdmitSource,
  type Quality,
} from "../capture/manager.js";
import { preferredDevice, rememberDevice } from "../capture/preferences.js";
import {
  LocalStore,
  UnfinishedRecordingUnavailableError,
  retrying,
  type StoredInventory,
} from "../storage/store.js";
import { storageDeadline } from "../storage/deadline.js";
import { backgroundStorage, storageBusy } from "../storage/activity.js";
import {
  BROWSER_STORAGE_ENABLED,
  savedStorage,
  storagePermission,
  openBrowserStorage,
  browserStorageStatus,
  type StorageKind,
  type StorageSelection,
  type BrowserStorageStatus,
} from "../storage/selection.js";
import {
  GROUP_START_MAX_LATENESS_MS,
  RecordingSession,
} from "../recorder/session.js";
import { takeCoverage } from "../../../../packages/protocol/src/coverage.js";
// Keep export code with the loaded release, including in long-lived tabs.
import { exportSession, exportScreenPreviews } from "../export/exporter.js";
import type { ScreenPreviewSource } from "../export/screen-preview-color.js";
import { RoomClient } from "../room/client.js";
import {
  interruptedActiveTake,
  lostCoordinatedTake,
  reconnectedRecordingStatus,
  unreportedAdmittedTake,
} from "../room/recovery.js";
import { LiveMesh } from "../live/mesh.js";
import { PlaybackOutput } from "../live/output.js";
import { TransferManager } from "../transfer/manager.js";
import { AutomaticSync } from "../transfer/sync.js";
import { roomFromLink, savedRooms, sessionLink } from "../room/session-link.js";
import { readRoomAccess } from "../room/room-access.js";
import {
  buildSessions,
  hostUploadPending,
  type SessionView,
} from "./sessions.js";
import { DiagnosticLog, diagnosticBuild } from "./diagnostics.js";
import { TelemetryUploader } from "./telemetry.js";
import {
  qualitySchema,
  sharedRecordingStatus,
  type Inventory,
  type RecordingStatus,
  type RoomState,
  type RoomTake,
  type TakeMarker,
  type ServerMessage,
  type SessionManifest,
} from "../../../../packages/protocol/src/index.js";
import {
  KINDS,
  loadMarkers,
  markerEnabled,
  saveMarkers,
  type MarkerSettings,
} from "./markers.js";

// Sources and storage are checked again after every change; a passing setup is
// re-verified rarely, because each check records a few seconds to disk.
const RECHECK_MS = 5 * 60_000;
const GROUP_START_MAX_DELAY_MS = 5000;
const MISSING_ROOM_ACCESS =
  "Für diesen Raum ist kein Zugang gespeichert. Bitte den vollständigen Einladungslink öffnen.";
type RecoveryTake = {
  roomId: string;
  participantId: string;
  take: RoomTake;
};
// Draining after stop proves durability, but hides an accumulating write queue.
// Require two independently confirmed segments from every source while capture
// is still running. A late catch-up alone must never arm a slow configuration.
const PROBE_MIN_LIVE_SEGMENTS = 2;
// getUserMedia reports causes as bare DOMException names; say what to do.
const mediaError = (error: unknown) => {
  const name = (error as DOMException)?.name;
  const detail = error instanceof Error ? error.message : String(error);
  return name === "NotReadableError" || name === "AbortError"
    ? `Gerät ist belegt oder startet nicht (${detail}). Andere Programme oder Tabs schließen, die es verwenden, etwa OBS, die Herstellersoftware oder einen älteren LocalTake-Tab.`
    : name === "NotAllowedError"
      ? "Zugriff verweigert. Kamera und Mikrofon für diese Seite über das Symbol in der Adressleiste erlauben."
      : name === "NotFoundError"
        ? "Gerät nicht gefunden. Ist es angeschlossen?"
        : name === "OverconstrainedError"
          ? "Gerät unterstützt das gewählte Profil nicht."
          : detail;
};
const savedQuality = (): Quality => {
  try {
    return qualitySchema.parse(localStorage.getItem("localtake-quality"));
  } catch {
    return "1080";
  }
};

export class StudioRuntime extends EventTarget {
  revision = 0;
  readonly capture = new CaptureManager();
  readonly room = new RoomClient();
  readonly mesh = new LiveMesh(this.room, this.capture);
  readonly output = new PlaybackOutput(() => this.changed());
  readonly diagnostics = new DiagnosticLog();
  readonly telemetry: TelemetryUploader;
  readonly transfer = new TransferManager(
    this.mesh,
    (peerId) =>
      this.storageWritable &&
      !this.directoryToReconnect &&
      !this.recording &&
      !this.pendingStart &&
      !this.probing &&
      !this.groupRecording &&
      Boolean(this.mesh.remotes.get(peerId)?.peer.archiveReady) &&
      !["recording", "finalizing"].includes(
        this.mesh.remotes.get(peerId)?.peer.recording?.state || "",
      ),
    (peerId) => {
      if (this.mesh.paused) return 0;
      const peer = this.mesh.remotes.get(peerId);
      if (
        (peer?.reception?.audioBufferMs ?? 0) > 160 ||
        (peer?.stats.rtt ?? 0) > 300
      )
        return 96_000;
      return 2_000_000;
    },
    (remote) => this.mesh.isAdmitted(remote),
  );
  readonly sync = new AutomaticSync(this.transfer, () => ({
    roomId: this.room.credentials?.roomId,
    selfId: this.room.credentials?.participantId,
    destinationId: this.archiveDestinationId,
    store: this.store,
    library: this.library,
    canWork:
      this.room.connected &&
      this.storageWritable &&
      !this.directoryToReconnect &&
      !this.recording &&
      !this.pendingStart &&
      !this.probing &&
      !this.groupRecording &&
      !this.busy &&
      !this.storageChoosing &&
      !this.store?.pendingError,
    destinationReady: Boolean(
      this.archiveDestination?.connected &&
      this.archiveDestination.archiveReady &&
      this.mesh.remotes.get(this.archiveDestination.id)?.files?.readyState ===
        "open",
    ),
  }));
  store: LocalStore | null = null;
  storageKind: StorageKind | null = null;
  // True until the remembered folder has been checked, so the folder dialog
  // does not flash open for a folder that is still granted.
  storageRestoring = true;
  storageChoosing = false;
  browserStorage: BrowserStorageStatus | null = null;
  private lastQuotaCheck = 0;
  get browserRecordingBudget() {
    const storage = this.browserStorage;
    if (
      this.storageKind !== "browser" ||
      storage?.quota == null ||
      storage.usage == null
    )
      return "";
    const free = Math.max(0, storage.quota - storage.usage);
    const seconds = this.recording?.elapsedSeconds ?? 0;
    const committed =
      this.recording?.status.sources.reduce(
        (total, source) => total + source.bytes,
        0,
      ) ?? 0;
    const nominal = this.sources.reduce((total, source) => {
      if (source.kind === "audio")
        return (
          total +
          (source.settings.sampleRate || 48_000) *
            (source.settings.channelCount || 1) *
            4
        );
      return total + profiles[this.quality].bitrate / 8;
    }, 0);
    const rate = seconds >= 10 && committed > 0 ? committed / seconds : nominal;
    return rate > 0
      ? `${(free / 1e9).toFixed(1)} GB frei · etwa ${Math.floor(free / rate / 60)} Min. Aufnahme`
      : "";
  }
  readonly folderSupported = typeof window.showDirectoryPicker === "function";
  readonly browserStorageSupported =
    BROWSER_STORAGE_ENABLED &&
    typeof navigator.storage?.getDirectory === "function";
  directoryToReconnect: FileSystemDirectoryHandle | null = null;
  recording: RecordingSession | null = null;
  lastRecording: RecordingSession | null = null;
  library: StoredInventory[] = [];
  manifests: SessionManifest[] = [];
  devices: MediaDeviceInfo[] = [];
  sourceErrors: Partial<Record<"audio" | "video", string>> = {};
  openingDefaults = false;
  quality: Quality = savedQuality();
  name = localStorage.getItem("localtake-name") || "";
  roomName = "";
  ownerId = localStorage.getItem("localtake-owner") || crypto.randomUUID();
  armed = false;
  // Paul 30.11.: no separate consent step. A passed device/folder check makes
  // the person ready to record; only an explicit opt-out in the settings
  // keeps them out of a take.
  optedOut = false;
  probePassed = false;
  probing = false;
  readinessError = "";
  lastProbeAt = 0;
  syncDialog = false;
  leaveRequested = false;
  archiveError = "";
  recordScreen = false;
  busy = "";
  notice = "";
  error = "";
  testStorage = false;
  testFolders: FileSystemDirectoryHandle[] = [];
  exported: {
    name: string;
    url: string;
    size: number;
    screenPreview?: ScreenPreviewSource;
  }[] = [];
  pendingStart = false;
  chat: { id: string; name: string; text: string }[] = [];
  invite = new URLSearchParams(location.hash.slice(1)).get("invite") || "";
  private roomLinkPending = false;
  private roomLinkNeedsConfirmation = false;
  private restoringRoomLink: { hash: string } | null = null;
  // Settles once the remembered folder has been checked (granted or not).
  private storageRestored: Promise<void> = Promise.resolve();
  private roomAccessRevision = 0;
  private startTimer?: ReturnType<typeof setTimeout>;
  private startClockTimer?: ReturnType<typeof setTimeout>;
  private wakeLock: WakeLockSentinel | null = null;
  private initializing: Promise<void> | null = null;
  private preparationRevision = 0;
  private preparation: {
    roomId: string;
    participantId: string;
    take: RoomTake;
    session?: RecordingSession;
    ready: boolean;
  } | null = null;
  private takeRecovery:
    | (RecoveryTake & {
        inspection?: { store: LocalStore };
        verifiedStore?: LocalStore;
        retryNeeded?: true;
      })
    | null = null;
  private pendingGroupStop: {
    roomId: string;
    serverEpoch: string | null;
    recordingId: string;
    commandId: string;
  } | null = null;
  private stoppingLocal: Promise<void> | null = null;
  private storageRevision = 0;
  private checkRevision = 0;
  private nextCheckAt = 0;
  private cleanupLimitedProbeRevision = -1;
  private probeOperation: Promise<void> | null = null;
  private currentProbe: RecordingSession | null = null;
  private probePhase = "idle";
  private lastProbeSnapshot: unknown = null;
  private probeIo: { stage: string; started: number } | null = null;
  private cancelProbeDelay: (() => void) | null = null;
  private presenceSent = "";
  /** Take markers (Paul 04.12.): this device's names/shortcuts. */
  markers: MarkerSettings = loadMarkers();
  private storedMarkers = new WeakMap<RecordingSession, Set<string>>();
  /** Markers per recording id, read from the library's event files. */
  sessionMarkers = new Map<string, TakeMarker[]>();
  private markerScanned = new Set<string>();
  private uploadSent = "";
  private lastPeerDiagnostics = -Infinity;
  private showedUpload = false;
  private syncRefreshing = false;
  private syncRefreshAgain = false;
  private exportPending = false;
  private archiveWriting = false;
  private maintenanceRunning = false;
  private maintenanceStage = "";
  private maintenanceStartedAt = 0;
  private lastHousekeepingAt = 0;
  private storageWritable = false;
  private lastPermissionCheck = 0;
  private lastSyncContext = "";
  private defaultSources: Promise<void> | null = null;
  private manifestWrites = Promise.resolve();
  private manifestKeys = new Map<string, string>();
  private sessionCache: { revision: number; value: SessionView[] } | null =
    null;
  constructor() {
    super();
    this.telemetry = new TelemetryUploader(
      this.diagnostics,
      () => ({
        credentials: this.room.credentials,
        enabled: this.room.telemetryEnabled,
      }),
      () => this.telemetrySample(),
    );
    this.room.addEventListener("change", () => {
      this.transfer.reconcileAdmission();
      this.telemetry.refresh();
    });
    this.diagnostics.record("app", "started");
    for (const [scope, source] of [
      ["signaling", this.room],
      ["live", this.mesh],
    ] as const)
      source.addEventListener("diagnostic", (event) => {
        const detail = (event as CustomEvent).detail;
        this.diagnostics.record(scope, detail.event, detail.detail);
      });
    window.addEventListener("error", (event) =>
      this.diagnostics.record("browser", "error", {
        message: event.message,
        file: event.filename,
        line: event.lineno,
        column: event.colno,
      }),
    );
    window.addEventListener("unhandledrejection", (event) =>
      this.diagnostics.record("browser", "unhandledrejection", {
        message:
          event.reason instanceof Error
            ? event.reason.message
            : String(event.reason),
      }),
    );
    for (const name of ["online", "offline"])
      window.addEventListener(name, () => {
        this.diagnostics.record("browser", name);
        if (name === "online") this.room.resume();
      });
    window.addEventListener("pageshow", () => this.room.resume());
    window.addEventListener("hashchange", () => this.onRoomLinkChange());
    localStorage.setItem("localtake-owner", this.ownerId);
    for (const source of [
      this.capture,
      this.room,
      this.mesh,
      this.transfer,
      this.sync,
    ])
      source.addEventListener("change", () => this.changed());
    for (const source of [this.room, this.mesh])
      source.addEventListener("error", (e) =>
        this.report((e as CustomEvent).detail),
      );
    this.capture.addEventListener("change", () => this.publishPresence());
    this.capture.addEventListener("ended", () => {
      if (!this.recording) this.invalidate();
    });
    this.room.addEventListener("message", (event) => {
      void this.message((event as CustomEvent<ServerMessage>).detail).catch(
        (error) => this.report(error),
      );
    });
    this.transfer.addEventListener("received", () => {
      this.exportPending = true;
      void this.scan().catch((error) => this.report(error));
    });
    this.sync.addEventListener("retired", (event) => {
      const { recording, destinationId } = (event as CustomEvent).detail;
      const inventory = this.library.find(
        (i) =>
          i.recording.recordingId === recording.recordingId &&
          i.recording.participantId === recording.participantId,
      );
      if (inventory) inventory.transferredTo = destinationId;
      this.changed();
    });
    navigator.mediaDevices?.addEventListener("devicechange", () => {
      void this.devicesRefresh(true);
    });
    window.addEventListener("beforeunload", (event) => {
      if (this.recording || this.pendingStart || this.uploadPending) {
        event.preventDefault();
        event.returnValue = "";
      }
    });
    document.addEventListener("visibilitychange", () => {
      this.diagnostics.record("browser", "visibility", {
        state: document.visibilityState,
      });
      if (!document.hidden) {
        this.room.resume();
        if (this.recording) void this.wake();
        else this.nextCheckAt = 0;
      }
    });
    void this.devicesRefresh();
    const storageRevision = this.storageRevision;
    this.storageRestored = savedStorage()
      .then(async (selection) => {
        if (
          !selection ||
          (selection.kind === "diagnostic" && !import.meta.env.DEV)
        )
          return;
        if (this.store || this.storageRevision !== storageRevision) return;
        if (selection.kind === "browser" && !BROWSER_STORAGE_ENABLED) {
          this.notice =
            "Browserspeicher ist vorübergehend deaktiviert. Bitte einen Aufnahmeordner wählen. Vorhandene Browseraufnahmen bleiben erhalten.";
          this.changed();
          return;
        }
        const permission = await storagePermission(selection);
        if (this.store || this.storageRevision !== storageRevision) return;
        if (permission === "granted") {
          const store = new LocalStore(selection.root);
          if (selection.kind === "folder") await this.checkFolder(store);
          else await store.preflight();
          const status =
            selection.kind === "browser" ? await browserStorageStatus() : null;
          if (this.store || this.storageRevision !== storageRevision) return;
          this.selectStorage(store, selection.kind);
          this.browserStorage = status;
          if (selection.kind === "folder")
            this.notice =
              "Aufnahmeordner ist wieder verfügbar. Quellen werden automatisch geprüft.";
          this.changed();
          await this.scan();
        } else {
          // Requesting permission requires a user gesture, so expose a reconnect
          // control instead of silently discarding the saved directory.
          this.directoryToReconnect = selection.root;
          this.readinessError = `Speicherordner „${selection.root.name}“ ist nicht freigegeben. Bitte „Erneut freigeben“ wählen.`;
        }
        this.changed();
      })
      .catch((error) => {
        if (this.storageRevision === storageRevision)
          this.report(
            `Gespeicherte Ablage konnte nicht geöffnet werden: ${String(error)}`,
          );
      })
      .finally(() => {
        this.storageRestoring = false;
        this.changed();
      });
    if (import.meta.env.DEV)
      void navigator.storage
        .getDirectory()
        .then(async (root) => {
          for await (const entry of root.values())
            if (
              entry.kind === "directory" &&
              entry.name.startsWith("diagnostic-")
            )
              this.testFolders.push(entry as FileSystemDirectoryHandle);
          this.changed();
        })
        .catch(() => undefined);
    setInterval(() => {
      void this.maintain();
      this.sendPeerDiagnostics();
    }, 1000);
    queueMicrotask(() => void this.restoreLinkedRoom());
  }
  private sendPeerDiagnostics() {
    const now = performance.now();
    if (
      !this.room.connected ||
      !this.room.diagnosticsSupported ||
      this.isHost ||
      now - this.lastPeerDiagnostics < 3000 ||
      !this.room.state?.peers.some(
        (peer) => peer.role === "host" && peer.connected,
      )
    )
      return;
    const recent = [...this.mesh.remotes.values()]
      .filter(
        (remote) =>
          remote.connection === "connected" &&
          now - remote.lastTime <= 7500 &&
          this.room.state?.peers.some(
            (peer) =>
              peer.connected &&
              peer.id === remote.id &&
              peer.connectionId === remote.peer.connectionId,
          ),
      )
      .slice(0, 16);
    const sendKbps = Math.min(
      1_000_000,
      Math.round(
        recent.reduce(
          (sum, remote) =>
            sum +
            (Number.isFinite(remote.stats.bitrate) ? remote.stats.bitrate : 0),
          0,
        ) / 1000,
      ),
    );
    const cameraTrack = this.capture.cameraTrack;
    if (
      this.room.send({
        type: "diag",
        diag: {
          platform: "Web",
          version: diagnosticBuild()?.version.slice(0, 40),
          mic: this.capture.sources.some((source) => source.kind === "audio")
            ? "Mikrofon"
            : undefined,
          camera: cameraTrack ? "Kamera" : undefined,
          output: this.output.device ? "Audioausgabe" : "Systemstandard",
          rttMs: this.room.clock.recentRoundTripMs(now),
          sendKbps,
          peers: recent.flatMap((remote) =>
            remote.reception ? [remote.reception.received] : [],
          ),
        },
      })
    )
      this.lastPeerDiagnostics = now;
  }
  private telemetrySample() {
    const recording = this.recording ?? this.lastRecording;
    return {
      build: diagnosticBuild(),
      browser: {
        userAgent: navigator.userAgent,
        online: navigator.onLine,
        visibility: document.visibilityState,
      },
      signaling: this.room.diagnosticState(),
      connectionId: this.room.state?.peers.find(
        (p) => p.id === this.room.credentials?.participantId,
      )?.connectionId,
      clock: this.room.clock.snapshot(),
      iceServers: this.mesh.diagnosticIceServers(),
      iceTransportPolicy: this.mesh.diagnosticIceTransportPolicy(),
      livePaused: this.mesh.paused,
      peers: [...this.mesh.remotes.values()].map((remote) => ({
        id: remote.id,
        connectionId: remote.peer.connectionId,
        linkId: remote.linkId,
        connection: remote.pc.connectionState,
        ice: remote.pc.iceConnectionState,
        gathering: remote.pc.iceGatheringState,
        signaling: remote.pc.signalingState,
        localDescription: remote.pc.localDescription?.type,
        remoteDescription: remote.pc.remoteDescription?.type,
        control: {
          state: remote.control?.readyState,
          bufferedAmount: remote.control?.bufferedAmount,
        },
        files: {
          state: remote.files?.readyState,
          bufferedAmount: remote.files?.bufferedAmount,
        },
        stats: remote.stats,
        rtc: remote.telemetryStats,
      })),
      capture: {
        quality: this.quality,
        armed: this.armed,
        probePassed: this.probePassed,
        probing: this.probing,
        probe: this.probeSnapshot(),
        readinessError: Boolean(this.readinessError),
        sourceErrors: Object.keys(this.sourceErrors),
        storageKind: this.storageKind,
        storageWritable: this.storageWritable,
        storageCleanupError: this.store?.cleanupError || "",
        storageCleanupPaused: this.store?.cleanupPaused || false,
        audioContextState: this.capture.context?.state,
        sources: this.sources.map((source) => ({
          id: source.id,
          kind: source.kind,
          enabled: source.track.enabled,
          muted: source.track.muted,
          state: source.track.readyState,
          settings: Object.fromEntries(
            Object.entries(source.track.getSettings()).filter(([key]) =>
              [
                "width",
                "height",
                "frameRate",
                "sampleRate",
                "channelCount",
              ].includes(key),
            ),
          ),
        })),
      },
      recording: recording
        ? {
            ...sharedRecordingStatus(recording.status),
            performance: Object.fromEntries(recording.performance),
          }
        : null,
      upload: this.sync.status,
      archive: {
        pending: this.uploadPending,
        finalizing: this.archiveFinalizing,
        error: this.archiveError,
        libraryCount: this.library.length,
        scanIssues: this.store?.scanIssues.slice(-5) ?? [],
        session: this.currentSession
          ? {
              id: this.currentSession.id,
              settled: this.currentSession.settled,
              participants: this.currentSession.participants.map((p) => ({
                id: p.id,
                self: p.self,
                state: p.state,
                bytes: p.bytes,
                total: p.total,
              })),
            }
          : null,
      },
      error: this.error,
    };
  }
  changed = () => {
    this.revision++;
    this.dispatchEvent(new Event("change"));
  };
  subscribe = (listener: () => void) => {
    this.addEventListener("change", listener);
    return () => this.removeEventListener("change", listener);
  };
  snapshot = () => this.revision;
  report(error: unknown) {
    this.error = error instanceof Error ? error.message : String(error);
    this.diagnostics.record("app", "error", { message: this.error });
    this.changed();
  }
  clearError() {
    this.error = "";
    this.changed();
  }
  get groupActive() {
    return Boolean(
      this.room.state?.take &&
      ["preparing", "recording", "stopping"].includes(
        this.room.state.take.phase,
      ),
    );
  }
  get groupRecording() {
    return Boolean(
      this.room.state?.take &&
      ["preparing", "recording"].includes(this.room.state.take.phase),
    );
  }
  get interruptedTake() {
    const { connected, credentials, state } = this.room;
    if (!connected || !credentials || state?.roomId !== credentials.roomId)
      return null;
    const take = this.resumableTake(state, credentials.participantId);
    return take &&
      !this.recording &&
      this.lastRecording?.meta.recordingId !== take.id
      ? take
      : null;
  }
  get recoveryNeedingFolder() {
    if (this.store || this.storageRestoring || this.directoryToReconnect)
      return null;
    const take = this.currentRecoveryTake();
    return take?.phase === "recording" ? take : null;
  }
  get recoveryReadState() {
    const recovery = this.takeRecovery;
    if (
      !this.store ||
      !recovery ||
      this.currentRecoveryTake()?.phase !== "recording"
    )
      return null;
    if (recovery.inspection?.store === this.store) return "checking";
    return recovery.retryNeeded ? "retry" : null;
  }
  private resumableTake(state: RoomState, participantId: string) {
    if (
      !this.store ||
      this.takeRecovery?.verifiedStore !== this.store ||
      this.currentRecoveryTake() !== state.take
    )
      return null;
    return interruptedActiveTake(state, participantId, true);
  }
  get resumeBlocked() {
    if (this.optedOut) return "Lokale Aufnahmefreigabe einschalten.";
    if (this.directoryToReconnect || !this.store || !this.storageWritable)
      return "Aufnahmeordner freigeben.";
    if (this.store.pendingError) return this.store.pendingError.message;
    if (this.sourcesChanging) return "Gerätewechsel zuerst abschließen.";
    if (!this.sources.length) return "Kamera oder Mikrofon wählen.";
    if (!this.resumeClockReady()) return "Raumzeit wird gemessen.";
    if (
      this.stoppingLocal ||
      this.storageChoosing ||
      this.pendingStart ||
      this.busy
    )
      return "Laufenden Vorgang abwarten.";
    return "";
  }
  private resumeClockReady() {
    const epoch = this.room.serverEpoch;
    return (
      !!epoch &&
      this.room.clock.recentRoundTripMs(undefined, epoch) !== undefined
    );
  }
  get archiveDestination() {
    return this.room.state?.peers.find(
      (p) => p.id === this.archiveDestinationId,
    );
  }
  // The host receives every participant's originals.
  get archiveDestinationId() {
    return (
      this.room.state?.archiveDestinationId ||
      this.room.state?.peers.find((p) => p.role === "host")?.id
    );
  }
  get isDestination() {
    return Boolean(
      this.room.credentials &&
      this.archiveDestinationId === this.room.credentials.participantId,
    );
  }
  get sessions(): SessionView[] {
    if (this.sessionCache?.revision !== this.revision) {
      const rooms = savedRooms();
      const credentials = this.room.credentials;
      this.sessionCache = {
        revision: this.revision,
        value: buildSessions({
          library: this.library,
          manifests: this.manifests,
          room: this.room.state,
          selfFor: (roomId) =>
            !roomId
              ? this.ownerId
              : roomId === credentials?.roomId
                ? credentials.participantId
                : rooms[roomId]?.credentials.participantId,
          transfers: [...this.transfer.transfers.values()],
          sync: this.sync.items,
          local: [this.recording, this.lastRecording].flatMap((s) =>
            s
              ? [
                  {
                    recordingId: s.meta.recordingId,
                    createdAt: s.meta.createdAt,
                    status: s.status,
                  },
                ]
              : [],
          ),
        }),
      };
    }
    return this.sessionCache.value;
  }
  // The session being recorded or most recently recorded in this room or tab.
  get currentSessionId() {
    const take = this.room.state?.take;
    const self = this.room.credentials?.participantId;
    return (
      this.recording?.meta.recordingId ??
      (take &&
      take.phase !== "cancelled" &&
      self &&
      take.participants.includes(self)
        ? take.id
        : undefined) ??
      this.lastRecording?.meta.recordingId ??
      null
    );
  }
  get currentSession() {
    return this.sessions.find((s) => s.id === this.currentSessionId) ?? null;
  }
  get qualityEditable() {
    return (
      (!this.room.state || this.isHost) &&
      !this.recording &&
      !this.pendingStart &&
      !this.groupActive &&
      !this.sourcesChanging
    );
  }
  get archiveFinalizing() {
    return this.archiveWriting || this.exportPending;
  }
  get uploadPending() {
    const receivingPending = hostUploadPending(
      this.room.state,
      this.room.credentials?.participantId,
      this.sessions,
    );
    return (
      this.sync.status.pending > 0 ||
      this.archiveWriting ||
      this.exportPending ||
      !!this.archiveError ||
      receivingPending ||
      [...this.transfer.transfers.values()].some(
        (t) => !["done", "error"].includes(t.state),
      )
    );
  }
  private get probeArchiveReason() {
    if (this.archiveWriting || this.exportPending)
      return "Geräteprüfung wartet auf den Archivexport.";
    if (
      [...this.transfer.transfers.values()].some(
        (transfer) => !["done", "error"].includes(transfer.state),
      ) ||
      this.sync.items.some((item) => item.state === "uploading")
    )
      return "Geräteprüfung wartet auf eine laufende Übertragung.";
    // Missing originals and an idle/error upload queue remain visible in the
    // archive and the leave warning. They do not own media or file I/O and
    // must not prevent the initial device check from ever starting.
    return "";
  }
  preparationStatus() {
    return {
      armed: this.armed,
      probePassed: this.probePassed,
      probe: this.probeSnapshot(),
      reason: this.readinessReason,
      pendingOriginals: this.uploadPending,
      archiveWork: this.probeArchiveReason,
      busy: this.busy,
      storageWritable: this.storageWritable,
      storageBusy: !!this.store && storageBusy(this.store.root),
      sourcesChanging: this.sourcesChanging,
      groupActive: this.groupActive,
      maintenance: this.maintenanceRunning
        ? {
            stage: this.maintenanceStage,
            elapsedMs: Math.max(0, Date.now() - this.maintenanceStartedAt),
          }
        : null,
      nextCheckInMs: Math.max(0, this.nextCheckAt - Date.now()),
    };
  }
  get readinessReason() {
    if (this.storageChoosing) return "Aufnahmeordner wird gewählt.";
    if (this.directoryToReconnect)
      return `Aufnahmeordner „${this.directoryToReconnect.name}“ erneut freigeben.`;
    if (!this.store)
      return "Aufnahmeordner wählen und Schreibzugriff freigeben.";
    if (this.store.pendingError) return this.store.pendingError.message;
    if (this.sourcesChanging) return "Kamera und Mikrofon werden eingerichtet.";
    if (!this.sources.length) return "Kamera oder Mikrofon wählen.";
    if (this.readinessError) return this.readinessError;
    if (this.probing && !this.probePassed)
      return this.probePhase === "stopping"
        ? "Prüfaufnahme wird gespeichert und abgeschlossen."
        : this.probePhase === "recording"
          ? "Kurze Kamera-/Mikrofon-Prüfaufnahme läuft."
          : "Quellen und Speicher werden automatisch geprüft.";
    if (!this.probePassed) {
      if (this.busy) return this.busy;
      if (this.probeArchiveReason) return this.probeArchiveReason;
      if (this.groupRecording)
        return "Geräteprüfung wartet auf das Ende der gemeinsamen Aufnahme.";
      if (this.store && storageBusy(this.store.root))
        return "Geräteprüfung wartet auf den Abschluss der laufenden Dateioperation.";
      if (
        this.maintenanceRunning &&
        this.maintenanceStage &&
        Date.now() - this.maintenanceStartedAt >= 3000
      )
        return `Automatische Prüfung wartet: ${this.maintenanceStage}.`;
      return "Automatische Prüfung wird vorbereitet.";
    }
    if (!this.armed)
      return this.optedOut
        ? "Du wirst nicht aufgenommen („Mich aufnehmen“ ist aus)."
        : "Geräte geprüft.";
    return "Bereit zur Aufnahme – Geräte und Aufnahmeordner geprüft.";
  }
  get startBlocked() {
    if (this.recording || this.pendingStart || this.groupActive) return "";
    if (this.store?.pendingError) return this.store.pendingError.message;
    const state = this.room.state;
    if (!state)
      return this.armed && this.probePassed ? "" : this.readinessReason;
    if (!this.isHost) return "Der Host startet die Aufnahme.";
    const destination = this.archiveDestination;
    if (
      !destination?.connected ||
      !(destination.archiveReady ?? destination.ready)
    )
      return "Empfangsordner am Host freigeben und Schreibzugriff prüfen.";
    if (!state.peers.some((p) => p.connected && p.ready))
      return "Kein Teilnehmer ist aufnahmebereit.";
    return "";
  }
  get excludedRecorders() {
    const state = this.room.state;
    return Object.entries(state?.take?.excluded ?? {}).map(([id, reason]) => ({
      id,
      name: state?.peers.find((peer) => peer.id === id)?.name ?? "Teilnehmer",
      reason,
    }));
  }
  get isHost() {
    return (
      this.room.state?.peers.find(
        (p) => p.id === this.room.credentials?.participantId,
      )?.role === "host"
    );
  }
  get sources() {
    return this.capture.sources.filter(
      (s) =>
        s.track.readyState === "live" &&
        (s.kind !== "screen" || this.recordScreen),
    );
  }
  get sourcesChanging() {
    return (
      this.editingSources ||
      this.openingDefaults ||
      this.capture.sources.some((s) => s.changing)
    );
  }
  private editingSources = false;
  get sourceControlsLocked() {
    return (
      this.storageChoosing ||
      this.sourcesChanging ||
      this.pendingStart ||
      this.stoppingLocal !== null ||
      (this.recording
        ? !this.recording.sourcesEditable
        : this.groupActive && !this.interruptedTake)
    );
  }
  invalidate() {
    this.checkRevision++;
    this.cancelProbeDelay?.();
    this.nextCheckAt = Date.now() + 1200;
    this.readinessError = "";
    this.probePassed = false;
    // Consent is the person's decision and survives technical rechecks;
    // readiness still needs the new check to pass.
    this.publishPresence();
    this.changed();
  }
  setName(name: string) {
    this.name = name.slice(0, 60);
    localStorage.setItem("localtake-name", this.name);
    this.changed();
  }
  async devicesRefresh(checkOutput = false) {
    const selectionRevision = checkOutput
      ? this.output.selectionRevision
      : undefined;
    try {
      this.devices = await this.capture.devices();
      if (selectionRevision !== undefined)
        void this.output.checkInventory(this.devices, selectionRevision);
      this.changed();
    } catch {
      /* secure context / permission shown by preflight */
    }
  }
  private async editSources<T>(operation: (admit?: AdmitSource) => Promise<T>) {
    if (this.sourceControlsLocked)
      throw new Error(
        "Laufenden Gerätewechsel, Aufnahmevorbereitung oder Abschluss abwarten.",
      );
    const recorder = this.recording;
    this.editingSources = true;
    this.invalidate();
    try {
      return await operation(
        recorder
          ? (source, previousId) => {
              if (this.recording !== recorder)
                throw new Error(
                  "Die Aufnahme wurde während des Gerätewechsels beendet.",
                );
              return recorder.addSource(source, previousId);
            }
          : undefined,
      );
    } finally {
      this.editingSources = false;
      this.publishPresence();
      this.changed();
    }
  }
  async add(kind: "audio" | "video", id: string) {
    return this.editSources(async (admit) => {
      this.error = "";
      this.notice = `${kind === "video" ? "Kamera" : "Mikrofon"} wird geöffnet. Falls der Browser eine Freigabe anzeigt, bitte bestätigen.`;
      this.changed();
      try {
        const source = id
          ? await this.capture.add(kind, id, this.quality, admit)
          : await this.capture.addDefault(kind, this.quality, "", admit);
        rememberDevice(source);
        delete this.sourceErrors[kind];
        await this.devicesRefresh();
        this.notice = `${source.label} ist bereit.`;
      } catch (error) {
        this.notice = "";
        const reason = mediaError(error);
        if (!this.capture.sources.some((s) => s.kind === kind))
          this.sourceErrors[kind] = reason;
        throw new Error(reason, { cause: error });
      }
    });
  }
  // "+" adds another device of this kind; the first unused one is preselected
  // and can then be changed in the source itself.
  async addExtra(kind: "audio" | "video") {
    const inUse = this.capture.sources.filter((s) => s.kind === kind);
    const unused = this.devices.find(
      (d) =>
        d.kind === (kind === "video" ? "videoinput" : "audioinput") &&
        d.deviceId &&
        !["default", "communications"].includes(d.deviceId) &&
        !inUse.some(
          (s) =>
            s.settings.deviceId === d.deviceId ||
            (d.groupId && s.settings.groupId === d.groupId),
        ),
    );
    if (!unused && inUse.length)
      throw new Error(
        `Kein weiteres ${kind === "video" ? "Kameragerät" : "Mikrofon"} gefunden.`,
      );
    await this.add(kind, unused?.deviceId ?? "");
  }
  async switchSource(id: string, deviceId: string) {
    return this.editSources(async (admit) => {
      this.error = "";
      this.notice = "Gerät wird gewechselt …";
      this.changed();
      try {
        const source = await this.capture.switch(
          id,
          deviceId,
          this.quality,
          admit,
        );
        rememberDevice(source);
        await this.devicesRefresh();
        this.notice = `${source.label} ist bereit.`;
      } catch (error) {
        this.notice = "";
        throw error;
      }
    });
  }
  removeSource(id: string) {
    if (this.sourceControlsLocked)
      throw new Error(
        "Laufenden Gerätewechsel, Aufnahmevorbereitung oder Abschluss abwarten.",
      );
    this.recording?.removeSource(id);
    this.capture.remove(id);
    this.invalidate();
  }
  // One camera and one microphone are opened by default once a recording folder
  // is available; further sources are optional extras.
  ensureDefaultSources(): Promise<void> {
    return (this.defaultSources ??= this.openDefaultSources());
  }
  // A failed default stays visible in its source row until it opens.
  private async openDefaultSources() {
    this.openingDefaults = true;
    this.changed();
    try {
      await this.openEachDefault();
    } finally {
      this.openingDefaults = false;
      this.changed();
    }
  }
  private async openEachDefault() {
    await this.devicesRefresh();
    for (const kind of ["video", "audio"] as const) {
      if (this.capture.sources.some((s) => s.kind === kind)) continue;
      const deviceKind = kind === "video" ? "videoinput" : "audioinput";
      if (
        this.devices.length &&
        !this.devices.some((d) => d.kind === deviceKind)
      ) {
        this.sourceErrors[kind] =
          kind === "video"
            ? "Keine Kamera gefunden."
            : "Kein Mikrofon gefunden.";
        continue;
      }
      try {
        const source = await this.capture.addDefault(
          kind,
          this.quality,
          preferredDevice(kind),
        );
        rememberDevice(source);
        delete this.sourceErrors[kind];
      } catch (error) {
        console.warn(`LocalTake: Standard-${kind} nicht geöffnet`, error);
        this.sourceErrors[kind] = mediaError(error);
      }
    }
    await this.devicesRefresh();
    this.invalidate();
  }
  // The host's profile applies to everyone in the room; solo it is a local choice.
  async setQuality(quality: Quality) {
    if (this.room.state && !this.isHost)
      throw new Error("Der Host bestimmt die Aufnahmequalität.");
    if (!this.qualityEditable)
      throw new Error("Qualität erst nach Ende der Aufnahme ändern.");
    if (this.room.state && !this.room.send({ type: "room.quality", quality }))
      throw new Error("Keine Verbindung zum Raum.");
    await this.applyQuality(quality);
  }
  private async applyQuality(quality: Quality) {
    if (quality === this.quality) return;
    this.quality = quality;
    localStorage.setItem("localtake-quality", quality);
    this.invalidate();
    await this.capture.applyQuality(quality);
  }
  // Guests follow the host's profile; it is adopted once no take is running.
  private adoptRoomQuality(state: RoomState | null = this.room.state) {
    if (!state?.quality || state.quality === this.quality) return;
    if (this.isHost) {
      if (!this.groupRecording)
        this.room.send({ type: "room.quality", quality: this.quality });
      return;
    }
    if (this.recording || this.pendingStart) return;
    void this.applyQuality(state.quality).catch((error) => this.report(error));
  }
  async folder() {
    if (!this.folderSupported)
      throw new Error(
        "Dieser Browser bietet keine direkte Ordnerauswahl an. Bitte Desktop-Chrome oder Edge über HTTPS oder localhost verwenden.",
      );
    this.beginStorageChange();
    this.notice = "Aufnahmeordner im Auswahldialog wählen …";
    this.changed();
    let stage = "Ordnerauswahl";
    try {
      const root = await window.showDirectoryPicker({
        mode: "readwrite",
        id: "localtake-recordings",
      });
      this.notice = `Ordner „${root.name}“ gewählt. Schreibzugriff wird geprüft …`;
      this.changed();
      const store = new LocalStore(root);
      stage = `Schreibtest für „${root.name}“`;
      await this.checkFolder(store);
      stage = "Aufnahmestatus im Raum prüfen";
      const { credentials, state } = this.room;
      if (credentials && state?.roomId !== credentials.roomId)
        throw new Error("Der Raum wird verbunden. Bitte danach erneut wählen.");
      if (!credentials) {
        const linked = this.selectedRoomLink();
        if (
          !linked.error &&
          linked.roomId &&
          (await readRoomAccess(linked.roomId))
        )
          throw new Error(
            "Bitte zuerst „Studio betreten“ wählen. Danach kann der Originalordner geprüft werden.",
          );
      }
      // The room client keeps its last authenticated state across a reconnect.
      // Protect that take even while the replacement socket awaits welcome.
      const recovery = this.takeRecovery;
      if (recovery && this.currentRecoveryTake(true)?.phase === "recording") {
        stage = "Originalordner für die Wiederaufnahme prüfen";
        const status = await this.checkRecoveryArchive(store, recovery);
        if (status !== "open")
          throw new Error(
            status === "retry"
              ? "Die Originale sind gerade nicht vollständig lesbar. Bitte erneut versuchen."
              : "Der Ordner enthält keine verifizierten offenen Originale für diesen Take.",
          );
      }
      stage = `Merken von „${root.name}“ für den nächsten Besuch`;
      this.notice = `Schreibzugriff geprüft. Ordnerwahl für den nächsten Besuch merken …`;
      this.changed();
      const remembered = await this.rememberStorage({ kind: "folder", root });
      stage = `Aktivieren von „${root.name}“`;
      this.selectStorage(store, "folder");
      this.notice =
        "Ordner ist beschreibbar. Quellen werden automatisch im Hintergrund geprüft." +
        (remembered
          ? ""
          : " Die Ordnerwahl konnte nicht gemerkt werden; beim nächsten Besuch bitte erneut wählen.");
      this.changed();
    } catch (error) {
      this.notice = "";
      this.changed();
      const detail =
        error instanceof Error
          ? `${error.name}: ${error.message}`
          : String(error);
      // AbortError also occurs after a selection or during a write. Preserve the
      // browser's reason and stage instead of interpreting it as user cancellation.
      const alternative =
        stage === "Ordnerauswahl"
          ? " Bitte die Ordnerauswahl in Desktop-Chrome oder Edge verwenden."
          : "";
      throw new Error(`${stage} fehlgeschlagen. ${detail}${alternative}`, {
        cause: error,
      });
    } finally {
      this.endStorageChange();
    }
    await this.scan();
  }
  async useBrowserStorage() {
    if (!BROWSER_STORAGE_ENABLED)
      throw new Error(
        "Browserspeicher ist vorübergehend deaktiviert. Bitte einen Aufnahmeordner in Chrome oder Edge wählen.",
      );
    if (!this.browserStorageSupported)
      throw new Error(
        "Dieser Browser bietet keinen lokalen Browserspeicher an. Desktop-Chrome über HTTPS oder localhost verwenden.",
      );
    this.beginStorageChange();
    this.notice = "Lokalen Browserspeicher öffnen und Schreibzugriff prüfen …";
    this.changed();
    try {
      const status = await browserStorageStatus(navigator.storage, true);
      const store = await openBrowserStorage();
      await savedStorage({ kind: "browser", root: store.root });
      this.selectStorage(store, "browser");
      this.browserStorage = status;
      this.notice =
        "Browserspeicher ist beschreibbar. Quellen werden automatisch geprüft.";
    } catch (error) {
      this.notice = "";
      throw new Error(
        `Browserspeicher konnte nicht geöffnet werden: ${String(error)}`,
        { cause: error },
      );
    } finally {
      this.endStorageChange();
    }
    await this.scan();
  }
  async protectBrowserStorage() {
    if (!BROWSER_STORAGE_ENABLED || this.storageKind !== "browser") return;
    this.beginStorageChange();
    try {
      this.browserStorage = await browserStorageStatus(navigator.storage, true);
      this.notice =
        this.browserStorage.persistent === true
          ? "Der Browser schützt diese Ablage vor automatischem Löschen bei Speicherdruck."
          : "Der Browser hat keinen Löschschutz erteilt. Originale nach der Aufnahme herunterladen.";
    } finally {
      this.endStorageChange();
    }
  }
  async diagnosticStorage() {
    this.assertStorageChange();
    if (!import.meta.env.DEV)
      throw new Error("Diagnoseablage ist nur im Entwicklungsmodus verfügbar.");
    const root = await (
      await navigator.storage.getDirectory()
    ).getDirectoryHandle(`diagnostic-${crypto.randomUUID()}`, { create: true });
    this.testFolders.push(root);
    await this.useDiagnostic(root);
  }
  async reconnectFolder() {
    const root = this.directoryToReconnect;
    if (!root) throw new Error("Kein gespeicherter Aufnahmeordner vorhanden.");
    this.beginStorageChange(root);
    this.notice = `Schreibfreigabe für „${root.name}“ im Browser bestätigen …`;
    this.changed();
    let stage = `Schreibfreigabe für „${root.name}“`;
    try {
      // Called directly from the button to retain transient user activation.
      const permission = await root.requestPermission({ mode: "readwrite" });
      if (permission !== "granted")
        throw new Error(
          `Der Browser hat keinen Schreibzugriff erteilt (${permission}).`,
        );
      stage = `Schreibtest für „${root.name}“`;
      const store = new LocalStore(root);
      await this.checkFolder(store);
      stage = `Aktivieren von „${root.name}“`;
      this.selectStorage(store, "folder", root);
      this.notice =
        "Ordner ist wieder beschreibbar. Quellen werden automatisch geprüft; ausstehende Uploads werden fortgesetzt.";
      this.changed();
    } catch (error) {
      this.notice = "";
      this.changed();
      const detail =
        error instanceof Error
          ? `${error.name}: ${error.message}`
          : String(error);
      throw new Error(`${stage} fehlgeschlagen. ${detail}`, { cause: error });
    } finally {
      this.endStorageChange();
    }
    await this.scan();
  }
  private async checkFolder(store: LocalStore) {
    let current = "Schreibfreigabe prüfen";
    let stepStarted = performance.now();
    const started = stepStarted;
    const show = () => {
      this.notice = `Ordner „${store.root.name}“: ${current} … (${Math.floor((performance.now() - stepStarted) / 1000)} s)`;
      this.changed();
    };
    const timer = setInterval(show, 1000);
    try {
      await backgroundStorage(
        [store.root],
        "Aufnahmeordner prüfen",
        (activity) =>
          store.withActivity(activity).preflight((stage, progress) => {
            this.diagnostics.record("storage", "check.step", {
              stage,
              ...progress,
            });
            if (progress.status === "started") {
              current = progress.check
                ? `${stage} (Test ${progress.check}/2)`
                : stage;
              stepStarted = performance.now();
              show();
            }
          }),
      );
      this.diagnostics.record("storage", "check.verified", {
        cleanupError: store.cleanupError,
      });
    } catch (error) {
      this.diagnostics.record("storage", "check.failed", {
        stage: current,
        stepMs: Math.round(performance.now() - stepStarted),
        totalMs: Math.round(performance.now() - started),
        message: error instanceof Error ? error.message : String(error),
      });
      throw error;
    } finally {
      clearInterval(timer);
    }
  }
  private async rememberStorage(selection: StorageSelection) {
    try {
      await savedStorage(selection);
      return true;
    } catch (error) {
      // A saved preference is only a convenience. A successful write/read
      // check permits recording even if IndexedDB cannot remember the handle.
      this.diagnostics.record("storage", "selection.remember_failed", {
        message: error instanceof Error ? error.message : String(error),
      });
      return false;
    }
  }
  async useDiagnostic(root: FileSystemDirectoryHandle) {
    if (!import.meta.env.DEV)
      throw new Error("Diagnoseablage nicht verfügbar.");
    this.beginStorageChange();
    try {
      const store = new LocalStore(root);
      await store.preflight();
      await savedStorage({ kind: "diagnostic", root });
      this.selectStorage(store, "diagnostic");
      this.notice =
        "Diagnoseablage im Browser: nur Testdaten, keine sichere Ablage für Originalaufnahmen.";
    } finally {
      this.endStorageChange();
    }
  }
  private beginStorageChange(reconnecting?: FileSystemDirectoryHandle) {
    this.assertStorageChange(false, reconnecting);
    this.storageChoosing = true;
    this.storageRevision++;
    this.invalidate();
    this.error = "";
    this.publishPresence();
    this.changed();
  }
  private endStorageChange() {
    this.storageChoosing = false;
    this.publishPresence();
    this.changed();
    void this.inspectRecoveryOriginals().catch((error) => this.report(error));
  }
  private assertStorageChange(
    ownSelection = false,
    reconnecting?: FileSystemDirectoryHandle,
  ) {
    const sameFolder =
      reconnecting &&
      reconnecting === this.directoryToReconnect &&
      reconnecting === this.store?.root;
    if (
      (this.storageChoosing && !ownSelection) ||
      this.recording ||
      this.probing ||
      this.pendingStart ||
      (this.groupActive && this.store && !sameFolder) ||
      this.busy ||
      [...this.transfer.transfers.values()].some((t) =>
        ["transferring", "paused", "verifying"].includes(t.state),
      )
    )
      throw new Error(
        "Aufnahme, Speicherwahl, Archivarbeit oder Übernahme zuerst beenden, bevor die Ablage gewechselt wird.",
      );
  }
  private selectStorage(
    store: LocalStore,
    kind: StorageKind,
    reconnecting?: FileSystemDirectoryHandle,
  ) {
    this.assertStorageChange(true, reconnecting);
    this.store = store;
    this.storageWritable = true;
    this.storageKind = kind;
    this.browserStorage = null;
    this.directoryToReconnect = null;
    this.testStorage = kind === "diagnostic";
    this.library = [];
    this.manifests = [];
    this.manifestKeys.clear();
    this.lastRecording = null;
    this.exportPending = false;
    this.archiveError = "";
    for (const file of this.exported) URL.revokeObjectURL(file.url);
    this.exported = [];
    this.invalidate();
  }
  private validate() {
    if (this.storageChoosing)
      throw new Error("Speicherwahl zuerst abschließen.");
    if (!this.store) throw new Error("Zuerst einen lokalen Speicher wählen.");
    if (this.sourcesChanging)
      throw new Error("Gerätewechsel zuerst abschließen.");
    if (!this.sources.length)
      throw new Error("Mindestens eine Aufnahmequelle wählen.");
    if (this.recording || this.pendingStart)
      throw new Error("Eine Aufnahme läuft bereits.");
    if (!isSecureContext)
      throw new Error("Aufnahme benötigt HTTPS oder localhost.");
    if (
      this.sources.some((s) => s.kind !== "audio") &&
      (!("VideoEncoder" in window) || !("MediaStreamTrackProcessor" in window))
    )
      throw new Error(
        "Dieser Browser unterstützt den erforderlichen Video-Aufnahmepfad nicht.",
      );
  }
  probe(): Promise<void> {
    if (this.probeOperation) return this.probeOperation;
    const operation = this.backgroundProbe();
    this.probeOperation = operation;
    return operation.finally(() => {
      this.probeOperation = null;
    });
  }
  get canRetryProbe() {
    return (
      !!this.store &&
      this.sources.length > 0 &&
      !this.recording &&
      !this.pendingStart &&
      !this.groupActive &&
      !this.probing &&
      !this.storageChoosing &&
      !this.sourcesChanging &&
      !this.busy &&
      !this.probeArchiveReason &&
      !storageBusy(this.store.root)
    );
  }
  retryProbe(): Promise<void> {
    if (!this.canRetryProbe)
      throw new Error(
        "Geräteprüfung erst nach Aufnahme, Übertragung und laufender Prüfung starten.",
      );
    // Invoked directly by a user action, so a suspended audio context can resume.
    void this.capture.audioContext().catch((error) => this.report(error));
    this.checkRevision++;
    this.readinessError = "";
    this.changed();
    return this.probe();
  }
  private probeSnapshot(): unknown {
    const session = this.currentProbe;
    const mainIo = this.probeIo
      ? {
          stage: this.probeIo.stage,
          elapsedMs: Math.round(performance.now() - this.probeIo.started),
        }
      : null;
    if (!session)
      return (
        this.lastProbeSnapshot ||
        (this.probing
          ? {
              phase: this.probePhase,
              quality: this.quality,
              mainIo,
              error: this.readinessError,
            }
          : null)
      );
    return {
      phase: this.probePhase,
      quality: session.quality,
      recordingId: session.meta.recordingId,
      status: {
        ...session.status,
        sources: session.status.sources.map((source) => ({ ...source })),
      },
      performance: Object.fromEntries(
        [...session.performance].map(([id, metrics]) => [
          id,
          {
            ...metrics,
            ioElapsedMs:
              metrics.ioStartedAtMs === undefined
                ? undefined
                : Math.max(
                    0,
                    Math.round(
                      (metrics.ioEndedAtMs ?? performance.now()) -
                        metrics.ioStartedAtMs,
                    ),
                  ),
          },
        ]),
      ),
      mainIo,
      error: this.readinessError,
    };
  }
  private async backgroundProbe() {
    this.validate();
    if (
      this.groupRecording ||
      this.busy ||
      this.probeArchiveReason ||
      storageBusy(this.store!.root)
    )
      return;
    const revision = this.checkRevision;
    const io = (stage?: string) => {
      this.probeIo = stage ? { stage, started: performance.now() } : null;
    };
    const store = new LocalStore(this.store!.root, "temp", {
      onWriteProgress: io,
    });
    this.probing = true;
    this.currentProbe = null;
    this.lastProbeSnapshot = null;
    this.probePhase = "storage";
    let outcome = "failed";
    this.diagnostics.record("recorder", "check.started", {
      quality: this.quality,
    });
    this.changed();
    // The check is recorded exactly like a take, so it also proves that the
    // folder's path leaves room for real recordings. It is marked "check",
    // never listed in the archive and removed afterwards.
    const checkId = crypto.randomUUID();
    let started = false;
    let session: RecordingSession | null = null;
    try {
      try {
        await backgroundStorage(
          [store.root],
          "Gerätecheck: Speicher prüfen",
          (activity) =>
            store.withActivity(activity).preflight((stage, progress) => {
              if (progress.status === "started") io(stage);
            }),
        );
        io();
      } catch (error) {
        this.storageWritable = false;
        throw error;
      }
      this.storageWritable = true;
      started = true;
      session = new RecordingSession(
        store,
        this.capture,
        this.room.clock,
        [...this.sources],
        checkId,
        this.room.credentials?.participantId || this.ownerId,
        this.name.trim() || "Gerätecheck",
        this.quality,
        { purpose: "check" },
      );
      this.currentProbe = session;
      this.probePhase = "starting";
      await session.start();
      this.probePhase = "recording";
      if (revision === this.checkRevision) {
        await new Promise<void>((resolve) => {
          const timer = setTimeout(resolve, 6000);
          this.cancelProbeDelay = () => {
            clearTimeout(timer);
            resolve();
          };
        });
      }
      const confirmedWhileRecording = new Set(
        session.status.sources
          .filter((source) => source.segments >= PROBE_MIN_LIVE_SEGMENTS)
          .map((source) => source.trackId),
      );
      this.probePhase = "stopping";
      this.changed();
      await session.stop();
      if (revision !== this.checkRevision) return;
      this.probePhase = "verifying";
      const recorded = session.meta;
      const inventory = await backgroundStorage(
        [store.root],
        "Gerätecheck: Prüfsummen prüfen",
        (activity) =>
          store
            .withActivity(activity)
            .scan(recorded.recordingId, recorded.participantId),
      );
      if (session.status.state !== "saved" || !inventory.complete) {
        const reason =
          session.status.sources
            .filter((s) => s.error)
            .map((s) => `${s.label}: ${s.error}`)
            .join(" · ") || inventory.issues.join(" · ");
        throw new Error(
          `Gerätecheck fehlgeschlagen: ${reason || "Keine vollständigen Medien empfangen."}`,
        );
      }
      const delayed = inventory.tracks.filter(
        (track) => !confirmedWhileRecording.has(track.trackId),
      );
      if (delayed.length)
        throw new Error(
          `Gerätecheck fehlgeschlagen: Laufende Sicherung konnte nicht rechtzeitig bestätigt werden (${delayed.map((track) => track.label).join(" · ")}). Aufnahmeordner und gewählte Qualität prüfen und Gerätecheck erneut starten.`,
        );
      this.probePassed = true;
      for (const track of inventory.tracks) {
        const preference = track.settings.encoderAccelerationPreference;
        const source = this.sources.find((s) => s.id === track.trackId);
        if (
          source &&
          (preference === "prefer-hardware" || preference === "prefer-software")
        )
          source.encoderPreference = preference;
      }
      // Ready to record unless the person opted out (Paul 30.11.).
      this.armed = !this.optedOut;
      this.readinessError = "";
      this.lastProbeAt = Date.now();
      this.nextCheckAt = Date.now() + RECHECK_MS;
      outcome = "passed";
    } catch (error) {
      if (revision === this.checkRevision) {
        // Not ready until a check passes again; the consent itself stays.
        this.probePassed = false;
        this.readinessError =
          error instanceof Error ? error.message : String(error);
        this.nextCheckAt = Date.now() + 15_000;
        if (
          this.storageKind === "folder" &&
          !storageBusy(store.root) &&
          store.root.queryPermission &&
          (await backgroundStorage(
            [store.root],
            "Ordnerfreigabe prüfen",
            (activity) =>
              activity
                .directory(store.root)
                .queryPermission({ mode: "readwrite" }),
            3000,
          ).catch(() => "denied")) !== "granted"
        )
          this.directoryToReconnect = store.root;
      }
    } finally {
      await session?.stop().catch(() => undefined);
      this.probePhase = revision === this.checkRevision ? outcome : "cancelled";
      this.lastProbeSnapshot = this.probeSnapshot();
      this.diagnostics.record(
        "recorder",
        `check.${this.probePhase}`,
        this.lastProbeSnapshot,
      );
      this.currentProbe = null;
      this.cancelProbeDelay = null;
      // Only this check's own folder, created under a fresh id, is deleted.
      if (started && !store.cleanupPaused)
        try {
          await storageDeadline(
            (signal) => store.removeCheck(checkId, false, signal),
            "Prüfaufnahme entfernen",
          );
        } catch (error) {
          if ((error as DOMException).name !== "NotFoundError")
            store.noteCleanupFailure(error);
        }
      if (store.cleanupPaused) {
        // A successful media check stays ready. Without working deletion, do
        // not accumulate another six-second recording on every periodic check
        // or retry. A source/storage change explicitly invalidates this check.
        this.cleanupLimitedProbeRevision = revision;
        this.diagnostics.record(
          "storage",
          store.cleanupError ? "cleanup.failed" : "cleanup.paused",
          { message: store.cleanupError || store.cleanupWarning },
        );
      }
      this.probing = false;
      this.publishPresence();
      this.changed();
    }
  }
  private async stopProbe() {
    this.checkRevision++;
    this.cancelProbeDelay?.();
    await this.probeOperation?.catch(() => undefined);
  }
  arm(value: boolean) {
    this.optedOut = !value;
    this.armed = value && this.probePassed;
    if (!value && this.preparation) {
      const { id } = this.preparation.take;
      this.room.send({
        type: "record.ready",
        recordingId: id,
        ready: false,
        reason: "Lokale Aufnahmefreigabe zurückgezogen.",
      });
      void this.stopLocal().catch((error) => this.report(error));
    }
    const recovery = this.currentRecoveryTake();
    if (!value && recovery) this.reportInterrupted(recovery.id);
    this.publishPresence();
    this.changed();
  }
  private publishPresence() {
    const ready = {
      type: "ready",
      ready:
        this.armed &&
        this.probePassed &&
        !this.store?.pendingError &&
        !this.recording &&
        !this.pendingStart &&
        !this.storageChoosing,
      reason: this.readinessReason.slice(0, 300),
      archiveReady: Boolean(
        this.store &&
        !this.directoryToReconnect &&
        !this.storageChoosing &&
        this.storageWritable &&
        !this.store.pendingError &&
        !this.recording &&
        !this.pendingStart &&
        !this.probing,
      ),
    } as const;
    const media = {
      type: "media",
      media: {
        micMuted: this.capture.micMuted,
        camMuted: this.capture.camMuted,
        sharing: Boolean(this.capture.screenTrack),
        livePaused: this.mesh.paused,
      },
    } as const;
    const key = JSON.stringify([ready, media]);
    if (key !== this.presenceSent && this.room.connected) {
      this.room.send(ready);
      this.room.send(media);
      this.presenceSent = key;
    }
  }
  async createRoom() {
    if (!this.name.trim()) throw new Error("Bitte einen Namen eingeben.");
    if (!this.roomName.trim())
      throw new Error("Bitte einen Raumnamen eingeben.");
    this.assertRoomChange();
    this.resetRoomContext();
    await this.room.create(this.name.trim(), this.roomName.trim());
    this.updateRoomLink();
  }
  get hasRoomLink() {
    const { roomId, invite } = this.selectedRoomLink();
    return Boolean(roomId || invite);
  }
  async joinRoom() {
    if (!this.name.trim()) throw new Error("Bitte einen Namen eingeben.");
    const hash = location.hash,
      invite = this.invite;
    const revision = ++this.roomAccessRevision;
    const linked = this.selectedRoomLink();
    if (linked.error) throw new Error(linked.error);
    this.assertRoomChange();
    this.room.cancelPendingJoin();
    const previous = linked.roomId
      ? await readRoomAccess(linked.roomId)
      : undefined;
    if (
      revision !== this.roomAccessRevision ||
      location.hash !== hash ||
      this.invite !== invite
    )
      throw new DOMException("Raumwechsel wurde ersetzt.", "AbortError");
    if (!previous && !linked.invite) throw new Error(MISSING_ROOM_ACCESS);
    this.assertRoomChange();
    this.resetRoomContext();
    if (previous) await this.room.join(previous.credentials, this.name.trim());
    else
      await this.room.accept(
        linked.invite,
        this.name.trim(),
        linked.roomId || undefined,
      );
    this.updateRoomLink();
    this.invite = "";
  }
  private selectedRoomLink() {
    const linked = roomFromLink(location.hash);
    return this.invite === linked.invite
      ? linked
      : roomFromLink(new URLSearchParams({ invite: this.invite }).toString());
  }
  private onRoomLinkChange() {
    this.roomAccessRevision++;
    this.room.cancelPendingJoin();
    this.roomLinkPending = false;
    const linked = roomFromLink(location.hash);
    const sameRoom =
      linked.roomId && linked.roomId === this.room.credentials?.roomId;
    this.roomLinkNeedsConfirmation =
      !sameRoom && Boolean(linked.roomId || linked.invite);
    this.invite = this.roomLinkNeedsConfirmation ? linked.invite : "";
    if (this.roomLinkNeedsConfirmation && this.room.state) {
      this.notice =
        "Einladung geöffnet. Nach dem Verlassen kannst du dem neuen Raum beitreten.";
    }
    this.changed();
  }
  invitation() {
    return this.room.credentials
      ? // /join: the Android app claims exactly these links (App Links).
        sessionLink(location.origin, "/join", this.room.credentials)
      : location.href;
  }
  private updateRoomLink() {
    if (!this.room.credentials) return;
    history.replaceState(null, "", this.invitation());
    this.invite = "";
    this.roomLinkNeedsConfirmation = false;
    this.changed();
  }
  private assertRoomChange() {
    if (
      this.recording ||
      this.pendingStart ||
      this.groupActive ||
      this.archiveWriting ||
      this.busy ||
      this.storageChoosing
    )
      throw new Error(
        "Raumwechsel wartet auf das Ende der laufenden Aufnahme oder Dateiablage.",
      );
  }
  private resetRoomContext() {
    this.roomAccessRevision++;
    this.closeRoomConnections();
    for (const transfer of this.transfer.transfers.values())
      if (!["done", "error"].includes(transfer.state))
        this.transfer.cancel(transfer.id);
    this.chat = [];
    this.lastRecording = null;
    this.takeRecovery = null;
    this.presenceSent = "";
    this.uploadSent = "";
    this.exportPending = false;
    this.archiveError = "";
    this.error = "";
    this.notice = "";
    this.syncDialog = false;
    this.leaveRequested = false;
    this.showedUpload = false;
    void this.refreshSync().catch((error) => this.report(error));
    this.changed();
  }
  private closeRoomConnections() {
    this.room.leave();
    this.mesh.close();
    this.capture.stopScreenShare();
  }
  private async restoreLinkedRoom() {
    if (this.roomLinkNeedsConfirmation) return;
    const hash = location.hash;
    if (this.restoringRoomLink?.hash === hash) return;
    const attempt = { hash };
    const linked = roomFromLink(location.hash);
    if (!linked.error && this.room.credentials?.roomId === linked.roomId) {
      this.roomLinkPending = false;
      this.invite = "";
      return;
    }
    try {
      this.assertRoomChange();
    } catch (error) {
      this.roomLinkPending = true;
      this.notice = (error as Error).message;
      this.changed();
      return;
    }
    this.roomLinkPending = false;
    this.restoringRoomLink = attempt;
    const revision = ++this.roomAccessRevision;
    try {
      this.room.cancelPendingJoin();
      if (linked.error) throw new Error(linked.error);
      const saved = linked.roomId
        ? await readRoomAccess(linked.roomId)
        : undefined;
      await this.storageRestored;
      if (
        revision !== this.roomAccessRevision ||
        location.hash !== hash ||
        this.restoringRoomLink !== attempt
      )
        throw new DOMException("Raumwechsel wurde ersetzt.", "AbortError");
      this.assertRoomChange();
      if (saved) this.name = this.name.trim() || saved.name;
      // Paul 01.12.: a room link whose remembered folder lost its browser
      // permission opens the start page (folder, devices, settings) instead
      // of a blocked room. Joining there uses the saved access as usual.
      if (this.directoryToReconnect && !this.store) {
        this.invite = linked.invite;
        this.notice = `Der Browser braucht erneut Zugriff auf den Aufnahmeordner „${this.directoryToReconnect.name}“. Freigeben und danach dem Raum beitreten.`;
        return;
      }
      this.resetRoomContext();
      this.invite = linked.invite;
      if (saved) {
        await this.room.join(saved.credentials, this.name);
      } else if (linked.invite && this.name.trim()) {
        await this.room.accept(
          linked.invite,
          this.name.trim(),
          linked.roomId || undefined,
        );
      } else if (linked.roomId && !linked.invite) {
        throw new Error(MISSING_ROOM_ACCESS);
      }
      // A newer navigation invalidates the API request before it can join.
      if (this.room.credentials) this.updateRoomLink();
    } catch (error) {
      if ((error as DOMException)?.name !== "AbortError") this.report(error);
    } finally {
      if (this.restoringRoomLink === attempt) this.restoringRoomLink = null;
      this.changed();
    }
  }
  async copyInvite() {
    await navigator.clipboard.writeText(this.invitation());
    this.notice = "Einladungslink kopiert.";
    this.changed();
  }
  async leave(force = false) {
    if (this.uploadPending && !force) {
      this.leaveRequested = true;
      this.syncDialog = true;
      this.changed();
      return;
    }
    this.roomAccessRevision++;
    await this.stopProbe();
    if (this.recording || this.preparation) await this.stopLocal();
    if (this.uploadPending && !force) {
      this.leaveRequested = true;
      this.syncDialog = true;
      this.changed();
      return;
    }
    clearTimeout(this.startTimer);
    this.pendingStart = false;
    this.closeRoomConnections();
    this.armed = false;
    localStorage.removeItem("localtake-session");
    this.roomLinkPending = false;
    this.leaveRequested = false;
    this.syncDialog = false;
    if (!this.roomLinkNeedsConfirmation) history.replaceState(null, "", "/");
    await this.refreshSync();
    this.changed();
  }
  async mute(kind: "audio" | "video") {
    const muted =
      kind === "audio" ? !this.capture.micMuted : !this.capture.camMuted;
    this.capture.mute(kind, muted);
    if (this.recording)
      await this.recording.event(
        kind === "audio" ? "mic-mute" : "camera-mute",
        { muted },
      );
  }
  /** Mark the running take for everyone (marker index 0-2 = A/B/C). */
  mark(index: number): boolean {
    const take = this.room.state?.take;
    if (
      !take ||
      take.phase !== "recording" ||
      !this.room.markers ||
      !markerEnabled(this.markers, index)
    )
      return false;
    return this.room.send({
      type: "marker",
      recordingId: take.id,
      markerId: crypto.randomUUID(),
      kind: KINDS[index],
      name: this.markers.markers[index].name,
      at: this.room.clock.localToServer(performance.now()),
    });
  }
  // Markers are shown next to the tracks in the library; every participant
  // recording carries the same markers, so deduplicate by marker id.
  private async loadSessionMarkers() {
    const store = this.store;
    if (!store) return;
    let found = false;
    for (const inventory of this.library) {
      const { recordingId, participantId } = inventory.recording;
      const key = `${recordingId}/${participantId}`;
      if (this.markerScanned.has(key)) continue;
      // A still-open recording may receive markers later; scan it again.
      if (inventory.complete) this.markerScanned.add(key);
      try {
        for (const file of await store.auxiliary(inventory.recording)) {
          const d = file.data as Record<string, unknown> | undefined;
          if (d?.type !== "marker" || typeof d.markerId !== "string") continue;
          const list = this.sessionMarkers.get(recordingId) ?? [];
          if (list.some((m) => m.id === d.markerId)) continue;
          list.push({
            id: d.markerId,
            kind: (["A", "B", "C"].includes(String(d.kind))
              ? d.kind
              : "A") as TakeMarker["kind"],
            name: typeof d.name === "string" ? d.name : "",
            seconds: Number(d.seconds) || 0,
            by: String(d.by ?? ""),
          });
          this.sessionMarkers.set(recordingId, list);
          found = true;
        }
      } catch {
        // Unreadable events never block the library.
      }
    }
    if (found) this.changed();
  }
  saveMarkerSettings(settings: MarkerSettings) {
    this.markers = saveMarkers(settings);
    this.changed();
  }
  /** Markers of the take that is recording now. */
  get takeMarkers() {
    const take = this.room.state?.take;
    return take && ["recording", "stopping"].includes(take.phase)
      ? (take.markers ?? [])
      : [];
  }
  // Every recording participant stores the take's markers with its own
  // originals; the host's archive deduplicates by marker id.
  private storeMarkers(take: RoomTake | null) {
    const recording = this.recording;
    if (!take?.markers?.length || !recording) return;
    if (take.id !== recording.meta.recordingId || take.startAt === undefined)
      return;
    let markers = this.storedMarkers.get(recording);
    if (!markers) {
      markers = new Set();
      this.storedMarkers.set(recording, markers);
    }
    const pendingOrSaved = markers;
    for (const marker of take.markers) {
      if (pendingOrSaved.has(marker.id)) continue;
      pendingOrSaved.add(marker.id);
      void recording.marker(marker).then((saved) => {
        if (!saved) pendingOrSaved.delete(marker.id);
      });
    }
  }
  async pauseLive() {
    await this.mesh.pause(!this.mesh.paused);
    this.publishPresence();
    this.changed();
  }
  async screen() {
    if (!this.room.connected || !this.room.credentials)
      throw new Error(
        "Für die Bildschirmfreigabe zuerst einem Raum beitreten.",
      );
    if (this.recording && this.recordScreen) {
      const current = this.capture.sources.find(
        (source) => source.kind === "screen",
      );
      if (current) this.removeSource(current.id);
      else await this.editSources((admit) => this.capture.screen(admit));
      return;
    }
    await this.capture.screen();
    if (!this.recording) this.invalidate();
  }
  async record() {
    if (this.recording || this.pendingStart || this.groupActive) {
      const state = this.room.state;
      if (this.isHost && state?.take && this.groupActive) {
        if (state.take.phase === "stopping") return;
        if (this.pendingGroupStop?.recordingId !== state.take.id) {
          this.pendingGroupStop = {
            roomId: state.roomId,
            serverEpoch: this.room.serverEpoch,
            commandId: crypto.randomUUID(),
            recordingId: state.take.id,
          };
        }
        if (this.sendGroupStop()) return;
        await this.stopLocal();
        this.notice =
          "Lokale Aufnahme beendet. Der Stopp für den Raum wird beim Wiederverbinden gesendet.";
        this.changed();
        return;
      }
      const recovery = this.currentRecoveryTake();
      if (recovery) this.reportInterrupted(recovery.id);
      await this.stopLocal();
      return;
    }
    if (this.startBlocked) throw new Error(this.startBlocked);
    await this.stopProbe();
    if (this.room.state) {
      if (!this.isHost)
        throw new Error("Der Host startet die gemeinsame Aufnahme.");
      if (
        !this.room.send({
          type: "record.prepare",
          commandId: crypto.randomUUID(),
        })
      )
        throw new Error("Keine Verbindung zum Koordinationsdienst.");
    } else {
      await this.startRecording(crypto.randomUUID());
    }
  }
  private sendGroupStop() {
    const stop = this.pendingGroupStop;
    return stop && stop.serverEpoch === this.room.serverEpoch
      ? this.room.send({
          type: "record.stop",
          commandId: stop.commandId,
          recordingId: stop.recordingId,
        })
      : false;
  }
  private reportInterrupted(recordingId?: string) {
    if (!this.room.connected) return;
    if (recordingId && this.currentRecoveryTake()?.id === recordingId) {
      this.finishInterruptedRecording(recordingId, "partial");
      return;
    }
    const previous = this.room.state?.peers.find(
      (peer) => peer.id === this.room.credentials?.participantId,
    )?.recording;
    if (recordingId && previous?.recordingId !== recordingId) return;
    const status = reconnectedRecordingStatus(undefined, previous);
    if (status) this.publishInterrupted(status);
  }
  private currentRecoveryTake(useLastRoomState = false) {
    const recovery = this.takeRecovery;
    const { connected, credentials, state } = this.room;
    if (
      !recovery ||
      (!connected && !useLastRoomState) ||
      credentials?.roomId !== recovery.roomId ||
      credentials.participantId !== recovery.participantId ||
      state?.roomId !== recovery.roomId ||
      (this.recording?.meta.recordingId === recovery.take.id &&
        !this.recording.resumePending) ||
      (this.preparation?.take.id === recovery.take.id &&
        !this.preparation.session?.resumePending) ||
      this.lastRecording?.meta.recordingId === recovery.take.id
    )
      return null;
    const take =
      interruptedActiveTake(state, recovery.participantId, true) ??
      unreportedAdmittedTake(state, recovery.participantId);
    return take?.id === recovery.take.id &&
      take.commandId === recovery.take.commandId &&
      take.createdAt === recovery.take.createdAt &&
      take.startAt === recovery.take.startAt
      ? take
      : null;
  }
  private finishInterruptedRecording(
    recordingId: string,
    state: "failed" | "partial",
  ) {
    this.takeRecovery = null;
    this.publishInterrupted({ recordingId, state, sources: [] });
  }
  private matchesRecoveryRecording(
    inventory: Inventory,
    recovery: RecoveryTake,
  ) {
    const { recording } = inventory;
    return (
      recording.purpose === "recording" &&
      recording.recordingId === recovery.take.id &&
      recording.participantId === recovery.participantId &&
      recording.roomId === recovery.roomId &&
      recording.sessionStartedAt === recovery.take.createdAt
    );
  }
  private async checkRecoveryArchive(
    store: LocalStore,
    recovery: RecoveryTake,
    inventory?: StoredInventory,
  ) {
    const request = {
      roomId: recovery.roomId,
      participantId: recovery.participantId,
      recordingId: recovery.take.id,
      sessionStartedAt: recovery.take.createdAt,
    };
    return backgroundStorage(
      [store.root],
      "Originale für die Wiederaufnahme prüfen",
      async (activity) => {
        const scoped = store.withActivity(activity);
        const originals =
          inventory ??
          (await scoped
            .scan(request.recordingId, request.participantId, {
              firstVerifiedSegment: true,
            })
            .catch((error: unknown) => {
              if ((error as Error).name === "NotFoundError") return null;
              throw error;
            }));
        if (!originals || !this.matchesRecoveryRecording(originals, recovery))
          return "empty";
        if (!originals.segments.length)
          return originals.incompleteRead ? "retry" : "empty";
        try {
          await scoped.unfinishedRecording(request);
          return "open";
        } catch (error) {
          if (error instanceof UnfinishedRecordingUnavailableError)
            return "closed";
          throw error;
        }
      },
    );
  }
  async inspectRecoveryOriginals(fresh = false) {
    const recovery = this.takeRecovery;
    if (!recovery) return;
    await this.storageRestored;
    const store = this.store;
    if (
      !store ||
      this.storageChoosing ||
      this.takeRecovery !== recovery ||
      recovery.inspection?.store === store ||
      recovery.verifiedStore === store ||
      this.currentRecoveryTake()?.phase !== "recording"
    )
      return;
    const inspection = { store };
    recovery.inspection = inspection;
    this.changed();
    const relevant = () =>
      this.takeRecovery === recovery &&
      recovery.inspection === inspection &&
      this.store === store &&
      this.currentRecoveryTake()?.phase === "recording";
    try {
      const inventory = fresh
        ? undefined
        : this.library.find(
            (item) =>
              !item.archive && this.matchesRecoveryRecording(item, recovery),
          );
      const status = await this.checkRecoveryArchive(
        store,
        recovery,
        inventory,
      );
      if (!relevant()) return;
      if (status === "open") {
        recovery.verifiedStore = store;
        recovery.retryNeeded = undefined;
      } else if (status === "retry") {
        recovery.retryNeeded = true;
      } else {
        const reported = this.room.state?.peers.some(
          (peer) =>
            peer.id === recovery.participantId &&
            peer.recording?.recordingId === recovery.take.id,
        );
        this.finishInterruptedRecording(
          recovery.take.id,
          reported || status === "closed" ? "partial" : "failed",
        );
      }
    } catch (error) {
      if (!relevant()) return;
      recovery.retryNeeded = true;
      throw error;
    } finally {
      if (recovery.inspection === inspection) {
        recovery.inspection = undefined;
        if (this.takeRecovery === recovery) this.changed();
      }
    }
  }
  private publishInterrupted(status: RecordingStatus) {
    if (this.room.send({ type: "record.status", status })) {
      this.notice =
        "Die lokale Aufnahme wurde unterbrochen. Gesicherte Segmente bleiben im Archiv.";
      this.diagnostics.record("recorder", "interrupted_by_reload", {
        recordingId: status.recordingId,
      });
      this.changed();
    }
  }
  private async message(message: ServerMessage) {
    if (message.type === "error") this.report(message.message);
    if (message.type === "welcome") {
      if (lostCoordinatedTake(this.recording?.meta, message.state)) {
        this.diagnostics.record("recorder", "coordinator_take_lost", {
          recordingId: this.recording!.meta.recordingId,
        });
        await this.stopLocal();
        this.notice =
          "Der Koordinationsdienst kennt den laufenden Take nicht mehr. Die lokale Aufnahme wurde abgeschlossen; gesicherte Originale werden unter derselben Take-ID gesammelt. Für weitere Aufnahmen einen neuen Take starten.";
      }
      this.presenceSent = "";
      this.uploadSent = "";
      this.publishPresence();
      const local = this.recording || this.lastRecording;
      if (local && !local.resumePending)
        this.room.send({ type: "record.status", status: local.status });
      const current = this.room.state;
      const authenticated =
        this.room.connected &&
        this.room.credentials?.participantId === message.participantId &&
        current?.roomId === message.state.roomId &&
        current.take?.id === message.state.take?.id;
      const unreported =
        authenticated && unreportedAdmittedTake(current, message.participantId);
      const recoverable =
        authenticated &&
        interruptedActiveTake(current, message.participantId, true);
      if (unreported && this.preparation?.take.id === unreported.id) {
        this.scheduleGroupRecording(unreported, true);
      } else if (
        recoverable &&
        local?.meta.recordingId !== recoverable.id &&
        this.preparation?.take.id !== recoverable.id
      ) {
        this.takeRecovery = {
          roomId: current.roomId,
          participantId: message.participantId,
          take: recoverable,
        };
        void this.inspectRecoveryOriginals().catch((error) =>
          this.report(error),
        );
      } else if (unreported) {
        if (local?.meta.recordingId !== unreported.id)
          this.finishInterruptedRecording(
            unreported.id,
            unreported.phase === "stopping" ? "partial" : "failed",
          );
      } else if (authenticated && !recoverable) {
        const previous = message.state.peers.find(
          (peer) => peer.id === message.participantId,
        )?.recording;
        if (previous?.recordingId !== local?.meta.recordingId)
          this.reportInterrupted();
      }
    }
    if (message.type === "room.state" || message.type === "welcome") {
      const take = message.state.take;
      const pendingStop = this.pendingGroupStop;
      if (pendingStop) {
        if (
          pendingStop.roomId !== message.state.roomId ||
          pendingStop.serverEpoch !== this.room.serverEpoch ||
          take?.id !== pendingStop.recordingId ||
          !["preparing", "recording"].includes(take.phase)
        ) {
          this.pendingGroupStop = null;
          if (
            take?.id === pendingStop.recordingId &&
            ["stopping", "done", "cancelled"].includes(take.phase)
          )
            this.notice = "Der Stopp für den Raum wurde bestätigt.";
          else this.notice = "Der Stopp für den Raum blieb unbestätigt.";
        } else if (message.type === "welcome") {
          this.sendGroupStop();
        }
      }
      this.storeMarkers(take);
      const preparation = this.preparation;
      const retired =
        take && ["stopping", "done", "cancelled"].includes(take.phase);
      if (
        message.type === "room.state" &&
        retired &&
        (!this.recording || this.recording.resumePending) &&
        this.lastRecording?.meta.recordingId !== take.id
      )
        this.reportInterrupted(take.id);
      const excluded =
        preparation &&
        take?.id === preparation.take.id &&
        (Boolean(take.excluded?.[preparation.participantId]) ||
          (take.phase === "recording" &&
            !take.participants.includes(preparation.participantId)));
      if (
        (retired &&
          (take.id === this.recording?.meta.recordingId ||
            take.id === preparation?.take.id)) ||
        excluded ||
        (message.type === "welcome" &&
          preparation &&
          take?.id !== preparation.take.id)
      )
        void this.stopLocal(
          take?.stopAt === undefined
            ? undefined
            : this.room.clock.serverToLocal(take.stopAt),
        ).catch((error) => this.report(error));
      if (take?.phase === "cancelled") {
        this.notice = take.reason || "Aufnahmevorbereitung abgebrochen.";
        this.changed();
      }
      this.adoptRoomQuality(message.state);
      this.recordManifest(message.state);
      if (
        this.isDestination &&
        this.library.some(
          (i) =>
            !i.archive &&
            !i.transferredTo &&
            i.recording.roomId === message.state.roomId,
        )
      )
        this.exportPending = true;
      void this.refreshSync().catch((error) => this.report(error));
    }
    if (message.type === "chat") {
      this.chat = [...this.chat, message].slice(-100);
      this.changed();
    }
    if (message.type === "record.prepare")
      await this.prepareGroupRecording(message.take, message.prepareUntil);
    if (message.type === "record.start")
      this.scheduleGroupRecording(message.take);
    if (
      message.type === "clock.reply" &&
      this.preparation?.ready &&
      this.room.connected &&
      this.resumeClockReady()
    ) {
      const state = this.room.state;
      const take =
        state && unreportedAdmittedTake(state, this.preparation.participantId);
      if (take) this.scheduleGroupRecording(take);
    }
    if (
      message.type === "record.stop" &&
      (this.recording?.meta.recordingId === message.recordingId ||
        this.preparation?.take.id === message.recordingId)
    )
      await this.stopLocal(
        message.stopAt === undefined
          ? undefined
          : this.room.clock.serverToLocal(message.stopAt),
      );
  }
  private async prepareGroupRecording(take: RoomTake, prepareUntil?: number) {
    const credentials = this.room.credentials;
    if (
      !credentials ||
      take.phase !== "preparing" ||
      !take.participants.includes(credentials.participantId) ||
      this.preparation ||
      this.recording ||
      this.stoppingLocal ||
      this.lastRecording?.meta.recordingId === take.id
    )
      return;
    const epoch = this.room.serverEpoch;
    const roundTrip = epoch
      ? this.room.clock.recentRoundTripMs(undefined, epoch)
      : undefined;
    // Leave time to send record.ready before the coordinator closes admission.
    const sourceDeadline =
      prepareUntil !== undefined &&
      Number.isFinite(prepareUntil) &&
      roundTrip !== undefined
        ? this.room.clock.serverToLocal(prepareUntil) - Math.max(500, roundTrip)
        : performance.now() + 10_000;
    const revision = ++this.preparationRevision;
    const preparation: NonNullable<StudioRuntime["preparation"]> = {
      roomId: credentials.roomId,
      participantId: credentials.participantId,
      take,
      ready: false,
    };
    this.preparation = preparation;
    this.diagnostics.record("recorder", "prepare.started", {
      recordingId: take.id,
    });
    try {
      if (!this.armed || this.optedOut)
        throw new Error("Lokale Aufnahme ist nicht freigegeben.");
      await this.stopProbe();
      if (revision !== this.preparationRevision) return;
      this.validate();
      this.pendingStart = true;
      this.changed();
      const operation = (async () => {
        await this.store!.preflight();
        if (revision !== this.preparationRevision) return;
        const session = this.newRecording(take.id, take);
        preparation.session = session;
        await session.prepare(sourceDeadline);
      })();
      this.initializing = operation;
      await operation;
      if (revision !== this.preparationRevision) return;
      this.diagnostics.record("recorder", "prepare.ready", {
        recordingId: take.id,
      });
      preparation.ready = this.room.send({
        type: "record.ready",
        recordingId: take.id,
        ready: true,
        prepared: true,
      });
      if (!preparation.ready)
        throw new Error("Aufnahmevorbereitung konnte nicht bestätigt werden.");
    } catch (error) {
      if (revision !== this.preparationRevision) return;
      await preparation.session?.stop().catch(() => undefined);
      if (revision !== this.preparationRevision) return;
      this.pendingStart = false;
      this.preparation = null;
      if (!this.optedOut) {
        this.armed = false;
        this.probePassed = false;
      }
      this.readinessError =
        error instanceof Error ? error.message : String(error);
      this.nextCheckAt = Date.now() + 1200;
      this.publishPresence();
      this.room.send({
        type: "record.ready",
        recordingId: take.id,
        ready: false,
        reason: String(error).slice(0, 200),
      });
      this.report(error);
    } finally {
      if (revision === this.preparationRevision) this.initializing = null;
    }
  }
  private scheduleGroupRecording(take: RoomTake, reconnecting = false) {
    const preparation = this.preparation;
    const credentials = this.room.credentials;
    if (
      !preparation?.session ||
      !preparation.ready ||
      this.startTimer !== undefined ||
      !this.armed ||
      this.optedOut ||
      credentials?.roomId !== preparation.roomId ||
      credentials.participantId !== preparation.participantId ||
      take.phase !== "recording" ||
      take.id !== preparation.take.id ||
      take.commandId !== preparation.take.commandId ||
      take.createdAt !== preparation.take.createdAt ||
      !take.participants.includes(preparation.participantId) ||
      !take.participants.every(
        (id) =>
          preparation.take.participants.includes(id) && take.ready.includes(id),
      ) ||
      take.startAt === undefined
    )
      return;
    const session = preparation.session;
    const fail = (error: unknown) => {
      this.report(error);
      this.room.send({
        type: "record.status",
        status:
          this.lastRecording?.meta.recordingId === take.id
            ? this.lastRecording.status
            : { recordingId: take.id, state: "failed", sources: [] },
      });
    };
    const missedStart = () => {
      void this.stopLocal().then(
        () => fail(new Error("Gemeinsamer Aufnahmestart verpasst.")),
        fail,
      );
    };
    if (
      (reconnecting || this.startClockTimer !== undefined) &&
      !this.resumeClockReady()
    ) {
      this.startClockTimer ??= setTimeout(() => {
        this.startClockTimer = undefined;
        if (this.preparation === preparation) missedStart();
      }, GROUP_START_MAX_DELAY_MS);
      return;
    }
    clearTimeout(this.startClockTimer);
    this.startClockTimer = undefined;
    const expectedStartMs = this.room.clock.serverToLocal(take.startAt);
    const delay = expectedStartMs - performance.now();
    if (
      !Number.isFinite(delay) ||
      delay < -GROUP_START_MAX_LATENESS_MS ||
      delay > GROUP_START_MAX_DELAY_MS
    ) {
      missedStart();
      return;
    }
    this.startTimer = setTimeout(
      () => {
        this.startTimer = undefined;
        if (this.preparation !== preparation || !this.armed || this.optedOut)
          return;
        const activeTake = this.room.state?.take;
        if (activeTake?.id !== take.id || activeTake.phase !== "recording") {
          void this.stopLocal().catch(fail);
          return;
        }
        if (performance.now() - expectedStartMs > GROUP_START_MAX_LATENESS_MS) {
          missedStart();
          return;
        }
        this.pendingStart = false;
        void this.startRecording(take.id, session, expectedStartMs).catch(
          (error) => {
            void this.stopLocal().catch((stopError) => this.report(stopError));
            fail(error);
          },
        );
      },
      Math.max(0, delay),
    );
  }
  // The receiving host remembers who took part in each take and their final
  // recording size, so pending uploads stay visible after the room moves on.
  private recordManifest(state: RoomState) {
    const take = state.take;
    const self = this.room.credentials?.participantId;
    if (
      !take ||
      !self ||
      !this.store ||
      !this.storageWritable ||
      this.directoryToReconnect ||
      this.storageChoosing ||
      state.archiveDestinationId !== self ||
      !["recording", "stopping", "done"].includes(take.phase)
    )
      return;
    const previous = this.manifests.find((m) => m.recordingId === take.id);
    const manifest: SessionManifest = {
      formatVersion: 1,
      recordingId: take.id,
      roomId: state.roomId,
      roomName: state.name,
      ...(take.startAt !== undefined && take.stopAt !== undefined
        ? { durationMs: Math.max(0, take.stopAt - take.startAt) }
        : {}),
      startedAt:
        previous?.startedAt ?? take.createdAt ?? new Date().toISOString(),
      participants: take.participants.map((id) => {
        const peer = state.peers.find((p) => p.id === id);
        const before = previous?.participants.find((p) => p.id === id);
        const status =
          peer?.recording?.recordingId === take.id ? peer.recording : null;
        return {
          id,
          name: (peer?.name ?? before?.name ?? "Teilnehmer").slice(0, 60),
          role: peer?.role ?? before?.role ?? "guest",
          state: status?.state ?? before?.state,
          bytes: status
            ? status.sources.length
              ? status.sources.reduce((n, s) => n + s.bytes, 0)
              : undefined
            : before?.bytes,
        };
      }),
    };
    // Rewrite only for new participants or final states, not every progress tick.
    const key = JSON.stringify([
      manifest.durationMs,
      manifest.participants.map((p) => [
        p.id,
        p.name,
        ["saved", "partial", "failed"].includes(p.state ?? "")
          ? [p.state, p.bytes]
          : null,
      ]),
    ]);
    if (this.manifestKeys.get(take.id) === key) return;
    this.manifestKeys.set(take.id, key);
    this.manifests = [
      ...this.manifests.filter((m) => m.recordingId !== take.id),
      manifest,
    ];
    const store = this.store;
    this.manifestWrites = this.manifestWrites
      .then(async () => {
        if (
          this.store !== store ||
          !this.storageWritable ||
          this.directoryToReconnect
        ) {
          if (this.manifestKeys.get(take.id) === key)
            this.manifestKeys.delete(take.id);
          return;
        }
        await backgroundStorage(
          [store.root],
          "Sitzungsübersicht speichern",
          (activity) => store.withActivity(activity).writeSession(manifest),
        );
      })
      .catch((error) => {
        if (this.manifestKeys.get(take.id) === key)
          this.manifestKeys.delete(take.id);
        this.report(
          `Sitzungsübersicht konnte nicht gespeichert werden: ${error instanceof Error ? error.message : String(error)}`,
        );
      });
    this.changed();
  }
  private async wake() {
    try {
      this.wakeLock = await navigator.wakeLock?.request("screen");
    } catch {
      /* best effort; never represented as recording safety */
    }
  }
  async resumeRecording() {
    const take = this.interruptedTake;
    const recovery = this.takeRecovery;
    const credentials = this.room.credentials;
    const blocked = this.resumeBlocked;
    if (blocked) throw new Error(blocked);
    if (!take || !credentials || take.startAt === undefined) return;
    this.validate();
    const store = this.store;
    const startAt = take.startAt;
    const resumeAt = () => {
      const state = this.room.state;
      const current =
        state && this.resumableTake(state, credentials.participantId);
      if (
        !this.room.connected ||
        this.room.credentials !== credentials ||
        state?.roomId !== credentials.roomId ||
        current?.id !== take.id ||
        current.commandId !== take.commandId ||
        current.createdAt !== take.createdAt ||
        current.startAt !== startAt ||
        this.pendingGroupStop?.recordingId === take.id ||
        this.optedOut ||
        this.store !== store
      )
        throw new DOMException(
          "Die laufende Aufnahme kann nicht mehr fortgesetzt werden.",
          "AbortError",
        );
      const localStart = this.room.clock.serverToLocal(startAt);
      if (
        !this.resumeClockReady() ||
        !Number.isFinite(localStart) ||
        localStart > performance.now()
      )
        throw new Error(
          "Der Start dieses Takes kann auf der aktuellen Raumzeit noch nicht zugeordnet werden.",
        );
      return localStart;
    };
    const session = this.newRecording(take.id, take, resumeAt);
    const preparation = {
      roomId: credentials.roomId,
      participantId: credentials.participantId,
      take,
      session,
      ready: false,
    };
    this.preparation = preparation;
    this.pendingStart = true;
    this.changed();
    try {
      await this.stopProbe();
      resumeAt();
      await session.prepare();
      if (this.preparation !== preparation) return;
      resumeAt();
      this.pendingStart = false;
      await this.startRecording(take.id, session);
      if (this.recording === session && !this.stoppingLocal) {
        this.notice =
          "Aufnahme fortgesetzt. Die Unterbrechung bleibt im Archiv sichtbar.";
        this.changed();
      }
    } catch (error) {
      await session.stop();
      if (recovery && this.takeRecovery === recovery) {
        recovery.verifiedStore = undefined;
        void this.inspectRecoveryOriginals(true).catch((cause) =>
          this.report(cause),
        );
      }
      if ((error as Error).name !== "AbortError") throw error;
    } finally {
      if (this.preparation === preparation) {
        this.preparation = null;
        this.pendingStart = false;
        this.publishPresence();
        this.changed();
      }
    }
  }
  private async startRecording(
    recordingId: string,
    prepared?: RecordingSession,
    expectedStartMs?: number,
  ) {
    if (!prepared) await this.stopProbe();
    this.validate();
    this.pendingStart = true;
    this.changed();
    const operation = this.begin(recordingId, prepared, expectedStartMs);
    this.initializing = operation;
    try {
      await operation;
    } catch (error) {
      this.armed = false;
      this.probePassed = false;
      this.readinessError =
        error instanceof Error ? error.message : String(error);
      this.nextCheckAt = Date.now() + 15_000;
      this.publishPresence();
      throw error;
    } finally {
      this.initializing = null;
      this.pendingStart = false;
      this.changed();
    }
  }
  private newRecording(
    recordingId: string,
    take?: RoomTake,
    resumeAt?: () => number,
  ) {
    return new RecordingSession(
      this.store!,
      this.capture,
      this.room.clock,
      [...this.sources],
      recordingId,
      this.room.credentials?.participantId || this.ownerId,
      this.name.trim() || "Lokale Aufnahme",
      this.quality,
      {
        roomId: this.room.credentials?.roomId,
        sessionName:
          this.room.state?.name || this.roomName.trim() || "Lokale-Aufnahmen",
        sessionStartedAt: take?.createdAt,
        purpose: "recording",
      },
      resumeAt,
    );
  }
  private async begin(
    recordingId: string,
    prepared?: RecordingSession,
    expectedStartMs?: number,
  ) {
    if (!prepared) await this.store!.preflight();
    const session = prepared ?? this.newRecording(recordingId);
    this.preparation = null;
    this.recording = session;
    this.diagnostics.record("recorder", "starting", {
      recordingId,
      sources: session.meta.trackIds,
      quality: this.quality,
      prepared: !!prepared,
      expectedStartMs,
    });
    this.armed = false;
    this.publishPresence();
    this.changed();
    let started = false;
    let lastSent = 0;
    const sendStatus = () => {
      this.room.send({ type: "record.status", status: session.status });
      lastSent = performance.now();
    };
    session.addEventListener("change", () => {
      this.changed();
      if (session.resumePending) return;
      if (
        (started && performance.now() - lastSent >= 1000) ||
        ["saved", "partial", "failed"].includes(session.status.state)
      )
        sendStatus();
    });
    session.addEventListener("error", (event) =>
      this.report((event as CustomEvent).detail),
    );
    try {
      await session.start(expectedStartMs);
      started = true;
      sendStatus();
      this.storeMarkers(this.room.state?.take ?? null);
      this.diagnostics.record("recorder", "started", { recordingId });
      await this.wake();
    } catch (error) {
      if (session.resumePending) {
        this.recording = null;
        await session.stop();
        throw error;
      }
      this.lastRecording = session;
      this.recording = null;
      this.armed = false;
      this.probePassed = false;
      this.readinessError = `Aufnahmestart fehlgeschlagen: ${error instanceof Error ? error.message : String(error)}`;
      this.nextCheckAt = Date.now() + 15_000;
      await this.wakeLock?.release().catch(() => undefined);
      this.wakeLock = null;
      await this.scan().catch((scanError) => this.report(scanError));
      this.exportPending = Boolean(
        this.room.credentials &&
        this.archiveDestinationId === this.room.credentials.participantId,
      );
      this.publishPresence();
      if (this.uploadPending) this.syncDialog = true;
      this.changed();
      throw error;
    }
  }
  async stopLocal(expectedStopMs?: number) {
    if (this.stoppingLocal) return this.stoppingLocal;
    const operation = this.finalizeLocal(expectedStopMs);
    this.stoppingLocal = operation;
    try {
      await operation;
    } finally {
      this.stoppingLocal = null;
    }
  }
  private async finalizeLocal(expectedStopMs = performance.now()) {
    clearTimeout(this.startTimer);
    this.startTimer = undefined;
    clearTimeout(this.startClockTimer);
    this.startClockTimer = undefined;
    this.preparationRevision++;
    const preparation = this.preparation;
    const prepared = preparation?.session;
    this.preparation = null;
    const cancelled = prepared?.stop();
    const initializing = this.initializing;
    await initializing?.catch(() => undefined);
    if (this.initializing === initializing) this.initializing = null;
    await cancelled?.catch(() => undefined);
    const take = this.room.state?.take;
    if (
      preparation?.ready &&
      take?.id === preparation.take.id &&
      ["recording", "stopping"].includes(take.phase) &&
      take.participants.includes(preparation.participantId)
    ) {
      this.room.send({
        type: "record.status",
        status: { recordingId: take.id, state: "failed", sources: [] },
      });
    }
    this.pendingStart = false;
    const session = this.recording;
    if (session) {
      this.storeMarkers(this.room.state?.take ?? null);
      this.diagnostics.record("recorder", "stopping", {
        recordingId: session.meta.recordingId,
      });
      await session.stop(expectedStopMs);
      this.diagnostics.record("recorder", "finished", session.status);
      this.lastRecording = session;
      this.recording = null;
      this.armed =
        this.probePassed && !this.optedOut && session.status.state === "saved";
      if (session.status.state !== "saved") this.probePassed = false;
      await this.wakeLock?.release().catch(() => undefined);
      this.wakeLock = null;
      this.notice =
        session.status.state !== "saved"
          ? "Aufnahme enthält Fehler. Gesicherte Spuren bleiben erhalten; bitte das Archiv prüfen."
          : !this.room.credentials
            ? "Aufnahme lokal gesichert."
            : this.isDestination
              ? "Aufnahme lokal gesichert. Die Originale der Gäste werden automatisch hier gesammelt."
              : `Aufnahme lokal gesichert. Die Originale werden automatisch an ${this.archiveDestination?.name || "den Host"} gesendet.`;
      await this.scan();
      this.nextCheckAt = Date.now() + (this.probePassed ? RECHECK_MS : 1200);
      this.exportPending = this.isDestination;
      this.archiveError = "";
      if (this.uploadPending) this.syncDialog = true;
    }
    this.adoptRoomQuality();
    this.publishPresence();
    this.changed();
  }
  private coveredLibrary(
    library: StoredInventory[],
    manifests: SessionManifest[],
  ) {
    const takes = new Map<string, StoredInventory[]>();
    for (const inventory of library) {
      const id = inventory.recording.recordingId;
      if (!takes.has(id)) takes.set(id, []);
      takes.get(id)!.push(inventory);
    }
    return [...takes].flatMap(([id, items]) =>
      takeCoverage(
        items,
        manifests.find((m) => m.recordingId === id)?.durationMs,
      ),
    );
  }
  async scan() {
    if (this.storageChoosing)
      throw new Error("Speicherwahl zuerst abschließen.");
    if (!this.store) throw new Error("Zuerst den lokalen Speicher öffnen.");
    if (this.recording)
      throw new Error("Archivprüfung erst nach Ende der Aufnahme starten.");
    const store = this.store;
    this.busy = "Archiv und Prüfsummen prüfen …";
    this.changed();
    try {
      const { library, manifests, browser } = await backgroundStorage(
        [store.root],
        "Archiv und Prüfsummen prüfen",
        async (activity) => {
          const scoped = store.withActivity(activity);
          await scoped.housekeeping();
          const library = await scoped.list();
          const manifests = await scoped.sessions();
          const browser =
            this.storageKind === "browser"
              ? await browserStorageStatus()
              : undefined;
          activity.check();
          return { library, manifests, browser };
        },
      );
      this.lastHousekeepingAt = Date.now();
      if (this.store === store) {
        this.library = this.coveredLibrary(library, manifests);
        const recovery = this.takeRecovery;
        if (recovery && this.currentRecoveryTake()?.phase === "recording") {
          recovery.verifiedStore = undefined;
          recovery.inspection = undefined;
          void this.inspectRecoveryOriginals().catch((error) =>
            this.report(error),
          );
        }
        void this.loadSessionMarkers();
        if (
          this.isDestination &&
          library.some(
            (i) =>
              !i.archive &&
              !i.transferredTo &&
              i.recording.roomId === this.room.state?.roomId,
          )
        )
          this.exportPending = true;
        // Keep manifests written meanwhile for takes the scan has not seen yet.
        this.manifests = [
          ...manifests,
          ...this.manifests.filter(
            (m) => !manifests.some((n) => n.recordingId === m.recordingId),
          ),
        ];
        if (browser) this.browserStorage = browser;
        if (store.scanIssues.length) this.report(store.scanIssues.join("\n"));
        await this.refreshSync(true);
      }
    } finally {
      this.busy = "";
      this.changed();
    }
  }
  async export(inventory: Inventory) {
    await this.exportAll({ recordingId: inventory.recording.recordingId });
  }
  private async refreshSync(force = false) {
    const key = `${this.room.credentials?.roomId}/${this.room.credentials?.participantId}/${this.archiveDestinationId}/${this.storageRevision}`;
    if (!force && key === this.lastSyncContext) return;
    this.lastSyncContext = key;
    if (this.syncRefreshing) {
      this.syncRefreshAgain = true;
      return;
    }
    this.syncRefreshing = true;
    try {
      do {
        this.syncRefreshAgain = false;
        await this.sync.refresh();
      } while (this.syncRefreshAgain);
    } finally {
      this.syncRefreshing = false;
    }
  }
  private async maintain() {
    if (this.maintenanceRunning) {
      // Reuse the existing heartbeat to expose a slow awaited step. Starting a
      // second maintenance operation would only hide its actual owner.
      if (this.store && this.sources.length && !this.probePassed)
        this.changed();
      return;
    }
    this.maintenanceRunning = true;
    this.maintenanceStartedAt = Date.now();
    try {
      if (
        this.storageKind === "browser" &&
        Date.now() - this.lastQuotaCheck >= 10_000
      ) {
        const selected = this.store;
        this.lastQuotaCheck = Date.now();
        const status = await browserStorageStatus();
        if (this.store === selected && this.storageKind === "browser") {
          this.browserStorage = status;
          this.changed();
        }
      }
      if (this.store && !this.storageChoosing && !this.recording)
        void this.ensureDefaultSources().catch((error) => this.report(error));
      if (
        this.store &&
        !storageBusy(this.store.root) &&
        !this.recording &&
        !this.probing &&
        !this.busy &&
        Date.now() - this.lastPermissionCheck > 10_000
      ) {
        const selected = this.store;
        this.lastPermissionCheck = Date.now();
        this.maintenanceStage = "Ordnerfreigabe prüfen";
        const permission =
          this.storageKind === "folder"
            ? await backgroundStorage(
                [selected.root],
                "Ordnerfreigabe prüfen",
                (activity) =>
                  activity
                    .directory(selected.root)
                    .queryPermission({ mode: "readwrite" }),
                3000,
              ).catch((error) => {
                if (this.store === selected) throw error;
                return "prompt";
              })
            : "granted";
        if (this.store !== selected) return;
        if (permission !== "granted") {
          this.storageWritable = false;
          this.directoryToReconnect = this.store.root;
          this.probePassed = false;
          this.armed = false;
          this.readinessError = `Speicherordner „${this.store.root.name}“ ist nicht freigegeben. Bitte „Ordner freigeben“ bestätigen.`;
          this.changed();
        } else if (!this.storageWritable && !this.directoryToReconnect) {
          try {
            await backgroundStorage(
              [selected.root],
              "Aufnahmeordner prüfen",
              (activity) => selected.withActivity(activity).preflight(),
            );
            this.storageWritable = true;
            this.nextCheckAt = 0;
          } catch (error) {
            this.readinessError =
              error instanceof Error ? error.message : String(error);
          }
        }
      }
      this.maintenanceStage = "Ausstehende Übertragungen abgleichen";
      await this.sync.tick();
      if (
        this.store &&
        this.storageWritable &&
        !this.directoryToReconnect &&
        !this.recording &&
        !this.pendingStart &&
        !this.probing &&
        !this.groupRecording &&
        !this.busy &&
        !this.storageChoosing &&
        !storageBusy(this.store.root) &&
        Date.now() - this.lastHousekeepingAt > 60_000
      ) {
        this.maintenanceStage = "Temporäre Prüfdateien aufräumen";
        const changed = await this.store.housekeeping();
        this.lastHousekeepingAt = Date.now();
        if (changed) await this.scan();
      }
      if (
        this.exportPending &&
        this.store &&
        this.storageWritable &&
        !this.directoryToReconnect &&
        !this.recording &&
        !this.pendingStart &&
        !this.groupRecording &&
        !this.probing &&
        !this.busy &&
        !this.storageChoosing &&
        ![...this.transfer.transfers.values()].some(
          (t) =>
            t.direction === "receive" &&
            ["transferring", "paused", "verifying"].includes(t.state),
        )
      ) {
        if (this.isDestination) {
          this.archiveWriting = true;
          this.maintenanceStage = "Archivexport abschließen";
          try {
            await this.exportAll(
              { roomId: this.room.credentials!.roomId },
              true,
            );
            this.exportPending = false;
          } catch (error) {
            this.exportPending = false;
            this.archiveError = `Originale sind lokal erhalten. Sitzungsordner konnte nicht fertiggestellt werden: ${String(error)}`;
            this.report(this.archiveError);
          } finally {
            this.archiveWriting = false;
          }
        } else this.exportPending = false;
      }
      if (
        this.store &&
        this.storageWritable &&
        !storageBusy(this.store.root) &&
        this.sources.length &&
        !this.directoryToReconnect &&
        !this.recording &&
        !this.pendingStart &&
        !this.probing &&
        !this.groupRecording &&
        !this.busy &&
        !this.storageChoosing &&
        !this.sourcesChanging &&
        !this.probeArchiveReason &&
        !document.hidden &&
        (!this.store.cleanupPaused ||
          this.cleanupLimitedProbeRevision !== this.checkRevision) &&
        Date.now() >= this.nextCheckAt
      ) {
        this.nextCheckAt = Date.now() + 15_000;
        void this.probe().catch((error) => {
          this.readinessError =
            error instanceof Error ? error.message : String(error);
          this.publishPresence();
          this.changed();
        });
      }
      this.publishPresence();
      const upload = this.sync.status;
      const key = JSON.stringify(upload);
      if (this.room.connected && key !== this.uploadSent) {
        this.room.send({ type: "archive.status", status: upload });
        this.uploadSent = key;
      }
      const pendingUpload = Boolean(
        this.uploadPending &&
        !this.recording &&
        !this.pendingStart &&
        !this.groupRecording,
      );
      if (pendingUpload && !this.showedUpload) this.syncDialog = true;
      this.showedUpload = pendingUpload;
      if (this.uploadPending || this.recording || this.syncDialog)
        this.changed();
      if (this.roomLinkPending) await this.restoreLinkedRoom();
    } catch (error) {
      this.report(error);
    } finally {
      this.maintenanceRunning = false;
      this.maintenanceStage = "";
      this.publishPresence();
    }
  }
  // One folder per session (take), collecting every participant's originals.
  async exportAll(
    scope: { roomId?: string; recordingId?: string } = {},
    automatic = false,
  ) {
    if (!this.store || this.recording || this.storageChoosing || this.busy)
      throw new Error(
        "Sitzungsexport erst nach der Aufnahme und Archivprüfung möglich.",
      );
    const inventories = this.library.filter(
      (i) =>
        i.recording.purpose !== "check" &&
        i.segments.length &&
        (!scope.roomId || i.recording.roomId === scope.roomId) &&
        (!scope.recordingId || i.recording.recordingId === scope.recordingId),
    );
    if (!inventories.length) return;
    this.busy = "Sitzungsordner fertigstellen …";
    this.changed();
    try {
      const groups = new Map<string, Inventory[]>();
      for (const inventory of inventories) {
        const id = inventory.recording.recordingId;
        if (!groups.has(id)) groups.set(id, []);
        groups.get(id)!.push(inventory);
      }
      if (!automatic) {
        for (const file of this.exported) URL.revokeObjectURL(file.url);
        this.exported = [];
      }
      const folders = [];
      for (const group of groups.values()) {
        const role = this.sessions.find(
          (session) => session.id === group[0].recording.recordingId,
        )?.role;
        const folder = await exportSession(
          this.store,
          group,
          this.store.root,
          (text) => {
            this.busy = text;
            this.changed();
          },
          role === "master" || role === "solo",
          group[0].recording.roomId === this.room.state?.roomId
            ? this.room.state?.name
            : undefined,
        );
        folders.push(folder.name);
        if (!automatic)
          await backgroundStorage(
            [this.store.root, folder],
            "Exportdateien auflisten",
            (activity) =>
              this.collectExportFiles(activity.directory(folder), folder.name),
          );
      }
      // Short notice; folders and files are shown under "Aufnahmen".
      this.notice = `Sitzung${folders.length > 1 ? "en" : ""} im Aufnahmeordner gesichert: ${folders.join(", ")}.`;
      if (this.error === this.archiveError) this.error = "";
      this.archiveError = "";
      // Keep the same coverage diagnostics as scan(). Dropping them here
      // changes the inventory fingerprint and needlessly remuxes a partial
      // recording on its next export, even though its originals did not change.
      this.library = this.coveredLibrary(
        await this.store.list(false),
        this.manifests,
      );
      await this.refreshSync(true);
    } finally {
      this.busy = "";
      this.changed();
    }
  }
  retryArchive() {
    if (this.error === this.archiveError) this.error = "";
    this.archiveError = "";
    this.exportPending = true;
    this.changed();
  }
  private async collectExportFiles(
    folder: FileSystemDirectoryHandle,
    prefix = "",
  ) {
    const previews = await exportScreenPreviews(folder);
    for await (const entry of folder.values()) {
      const name = prefix ? `${prefix}/${entry.name}` : entry.name;
      if (entry.kind === "directory")
        await this.collectExportFiles(entry as FileSystemDirectoryHandle, name);
      else {
        const file = await retrying(
          async () => (await folder.getFileHandle(entry.name)).getFile(),
          `Exportdatei ${entry.name} lesen`,
        );
        this.exported.push({
          name,
          url: URL.createObjectURL(file),
          size: file.size,
          screenPreview: previews.get(entry.name),
        });
      }
    }
  }
}
export const studio = new StudioRuntime();
