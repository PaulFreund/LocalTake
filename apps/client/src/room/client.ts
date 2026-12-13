import {
  PROTOCOL_VERSION,
  liveDiagnosticsSchema,
  sharedRecordingStatus,
  type ClientMessage,
  type Credentials,
  type LiveDiagnostics,
  type RoomState,
  type ServerMessage,
} from "../../../../packages/protocol/src/index.js";
import { SessionClock } from "../core/clock.js";
import { persistRoomAccess } from "./room-access.js";
import type { SavedRoom } from "./session-link.js";

export class RoomClient extends EventTarget {
  constructor(
    private readonly persistAccess: (
      room: SavedRoom,
    ) => Promise<void> = persistRoomAccess,
  ) {
    super();
  }
  readonly clock = new SessionClock();
  state: RoomState | null = null;
  connected = false;
  serverEpoch: string | null = null;
  credentials: Credentials | null = null;
  telemetryEnabled = false;
  /** Coordinator accepts take markers (older ones reject the message). */
  markers = false;
  diagnosticsSupported = false;
  readonly remoteDiagnostics = new Map<
    string,
    { report: LiveDiagnostics; at: number; connectionId?: string }
  >();
  private socket: WebSocket | null = null;
  private socketRevision = 0;
  get transportRevision() {
    return this.socketRevision;
  }
  private signalingSession = crypto.randomUUID();
  private disconnectedAt: number | undefined;
  private retry = 0;
  private closed = true;
  private reconnectTimer?: ReturnType<typeof setTimeout>;
  private clockTimer?: ReturnType<typeof setInterval>;
  private connectTimer?: ReturnType<typeof setTimeout>;
  private lastReplyAt = 0;
  private releaseIdentity: (() => Promise<void>) | null = null;
  private identityRequest: AbortController | null = null;
  private identityReleased: Promise<void> = Promise.resolve();
  private name = "";
  private requestRevision = 0;
  private lastMessageAt: string | null = null;
  private lastWelcomeAt: string | null = null;
  private lastClose: {
    at: string;
    code: number;
    reason: string;
    wasClean: boolean;
  } | null = null;
  private diagnostic(event: string, detail?: unknown) {
    this.dispatchEvent(
      new CustomEvent("diagnostic", { detail: { event, detail } }),
    );
  }
  diagnosticState() {
    const states = ["connecting", "open", "closing", "closed"];
    return {
      authenticated: this.connected,
      socket: this.socket ? states[this.socket.readyState] : "none",
      reconnectEnabled: !this.closed,
      reconnectAttempts: this.retry,
      lastMessageAt: this.lastMessageAt,
      lastWelcomeAt: this.lastWelcomeAt,
      lastClose: this.lastClose,
    };
  }
  private notify() {
    this.dispatchEvent(new Event("change"));
  }
  async create(name: string, roomName: string) {
    const revision = ++this.requestRevision;
    const credentials = await this.request(
      "/api/rooms",
      { name, roomName },
      revision,
    );
    this.checkRequest(revision);
    await this.join(credentials, name);
    return credentials;
  }
  async accept(inviteToken: string, name: string, expectedRoomId?: string) {
    const revision = ++this.requestRevision;
    const credentials = await this.request(
      "/api/rooms/join",
      {
        inviteToken,
        name,
      },
      revision,
    );
    this.checkRequest(revision);
    if (expectedRoomId && credentials.roomId !== expectedRoomId)
      throw new Error("Die Einladung gehört nicht zum Raum in diesem Link.");
    await this.join(credentials, name);
    return credentials;
  }
  private checkRequest(revision: number) {
    if (revision !== this.requestRevision)
      throw new DOMException("Raumwechsel wurde ersetzt.", "AbortError");
  }
  cancelPendingJoin() {
    // A new navigation can need an asynchronous storage read before it joins.
    // Cancel obsolete requests immediately while retaining an existing socket.
    this.requestRevision++;
  }
  private async request(
    url: string,
    body: unknown,
    revision: number,
  ): Promise<Credentials> {
    try {
      let response: Response;
      try {
        response = await fetch(url, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body),
        });
      } catch {
        this.diagnostic("api.unreachable", { path: url });
        throw new Error(
          "Koordinationsdienst nicht erreichbar. Lokale Aufnahme und Archiv können unabhängig davon verwendet werden.",
        );
      }
      const data = await response.json();
      this.diagnostic("api.response", { path: url, status: response.status });
      if (!response.ok)
        throw new Error(data.error || "Verbindung fehlgeschlagen.");
      return data;
    } finally {
      this.checkRequest(revision);
    }
  }
  async join(credentials: Credentials, name: string) {
    this.leave();
    const revision = this.requestRevision;
    await this.identityReleased;
    this.checkRequest(revision);
    // A reconnect retains this lease; a reload/crash releases it. A second tab
    // must not replace the only socket able to stop an active local recorder.
    let ownRelease: (() => Promise<void>) | null = null;
    if (typeof navigator !== "undefined" && navigator.locks) {
      // The old document may still be releasing its lock after the tab closes.
      const controller = new AbortController();
      this.identityRequest = controller;
      const timer = setTimeout(() => controller.abort(), 5_000);
      try {
        const release = await new Promise<() => Promise<void>>(
          (resolve, reject) => {
            const request = navigator.locks.request(
              `localtake-room-${credentials.roomId}-${credentials.participantId}`,
              { signal: controller.signal },
              () =>
                new Promise<void>((unlock) =>
                  resolve(async () => {
                    unlock();
                    await request;
                  }),
                ),
            );
            void request.catch(reject);
          },
        );
        if (revision !== this.requestRevision) {
          await release();
          this.checkRequest(revision);
        }
        this.releaseIdentity = release;
        ownRelease = release;
      } catch (error) {
        this.checkRequest(revision);
        if (!controller.signal.aborted) throw error;
        throw new Error(
          "Dieser Raum ist mit deiner Identität bereits in einem anderen Tab geöffnet. Diesen Tab dort schließen und hier erneut öffnen. Gesicherte Originale bleiben erhalten.",
        );
      } finally {
        clearTimeout(timer);
        if (this.identityRequest === controller) this.identityRequest = null;
      }
    }
    try {
      // Do not connect under a new identity unless it has been persisted.
      await this.persistAccess({ credentials, name });
      this.checkRequest(revision);
    } catch (error) {
      // A superseded write must never release a newer join's identity lease.
      if (this.releaseIdentity === ownRelease) {
        this.identityReleased = ownRelease?.() ?? this.identityReleased;
        this.releaseIdentity = null;
        await this.identityReleased;
      } else await ownRelease?.();
      this.checkRequest(revision);
      throw new Error(
        "Raumidentität konnte nicht gespeichert werden. Browserspeicher prüfen; der bestehende Zugang wird nicht ersetzt.",
        { cause: error },
      );
    }
    this.credentials = credentials;
    this.telemetryEnabled = credentials.telemetry?.enabled ?? false;
    this.name = name;
    this.closed = false;
    this.retry = 0;
    this.connect();
  }
  private connect() {
    if (this.closed || !this.credentials) return;
    const url = new URL("/ws", location.href);
    url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
    const socket = new WebSocket(url);
    const credentials = this.credentials;
    this.socket = socket;
    this.socketRevision++;
    this.lastReplyAt = performance.now();
    this.connectTimer = setTimeout(() => {
      if (this.socket === socket && !this.connected) this.reconnect();
    }, 15_000);
    this.diagnostic("socket.connecting", { url: url.origin + url.pathname });
    socket.onopen = () => {
      if (this.socket !== socket) return;
      this.diagnostic("socket.open");
      this.send({
        type: "auth",
        version: PROTOCOL_VERSION,
        token: credentials.token,
        signalingSession: this.signalingSession,
        name: this.name,
      });
    };
    socket.onmessage = ({ data }) => {
      if (this.socket !== socket) return;
      let message: ServerMessage;
      try {
        message = JSON.parse(data);
      } catch {
        this.diagnostic("message.invalid_json");
        return;
      }
      this.lastMessageAt = new Date().toISOString();
      this.lastReplyAt = performance.now();
      if (message.type === "welcome") {
        clearTimeout(this.connectTimer);
        this.lastWelcomeAt = this.lastMessageAt;
        this.telemetryEnabled = message.telemetry?.enabled ?? false;
        this.markers = message.features?.includes("marker") ?? false;
        this.diagnosticsSupported = message.features?.includes("diag") ?? false;
        this.remoteDiagnostics.clear();
        this.diagnostic("authenticated", {
          participantId: message.participantId,
          reconnectMs:
            this.disconnectedAt === undefined
              ? undefined
              : Math.round(performance.now() - this.disconnectedAt),
        });
        this.disconnectedAt = undefined;
        this.connected = true;
        this.serverEpoch = message.serverEpoch;
        this.retry = 0;
        this.state = message.state;
        clearInterval(this.clockTimer);
        this.clockTimer = setInterval(() => this.probe(), 5000);
        this.probe();
        for (let i = 1; i < 5; i++)
          setTimeout(() => {
            if (this.socket === socket) this.probe();
          }, i * 150);
      }
      if (message.type === "room.state") {
        this.state = message.state;
        for (const [id, entry] of this.remoteDiagnostics) {
          if (
            !this.state.peers.some(
              (peer) =>
                peer.id === id &&
                peer.connected &&
                peer.connectionId === entry.connectionId,
            )
          )
            this.remoteDiagnostics.delete(id);
        }
      }
      if (message.type === "peer.diag") {
        const peers = this.state?.peers ?? [];
        const sender = peers.find(
          (peer) => peer.id === message.from && peer.connected,
        );
        const report = liveDiagnosticsSchema.safeParse(message.diag);
        if (
          sender &&
          report.success &&
          peers.some(
            (peer) =>
              peer.id === credentials.participantId && peer.role === "host",
          )
        ) {
          this.remoteDiagnostics.set(sender.id, {
            report: report.data,
            at: Date.now(),
            connectionId: sender.connectionId,
          });
        }
      }
      if (message.type === "error")
        this.diagnostic("server.error", {
          code: message.code,
          message: message.message,
        });
      if (message.type === "clock.reply")
        this.clock.accept(
          message.t1,
          message.t2,
          message.t3,
          performance.now(),
          message.epoch,
        );
      this.dispatchEvent(new CustomEvent("message", { detail: message }));
      this.notify();
    };
    socket.onclose = ({ code, reason, wasClean }) => {
      if (this.socket !== socket) return;
      this.lastClose = { at: new Date().toISOString(), code, reason, wasClean };
      this.diagnostic("socket.closed", this.lastClose);
      this.disconnectedAt ??= performance.now();
      this.connected = false;
      this.socketRevision++;
      clearTimeout(this.connectTimer);
      clearInterval(this.clockTimer);
      this.notify();
      if (code === 1008 || code === 4001) {
        this.closed = true;
        this.dispatchEvent(
          new CustomEvent("error", {
            detail:
              code === 4001
                ? "Diese Raumsitzung wurde in einem anderen Tab geöffnet. Lokale Aufnahme läuft weiter."
                : "Raumzugang abgelehnt. Einladung prüfen oder neuen Raum öffnen.",
          }),
        );
        return;
      }
      if (!this.closed)
        this.reconnectTimer = setTimeout(
          () => this.connect(),
          Math.min(10_000, 500 * 2 ** this.retry++),
        );
    };
    socket.onerror = () => {
      if (this.socket !== socket) return;
      this.diagnostic("socket.error");
      /* onclose schedules reconnect; recording is independent */
    };
  }
  private probe() {
    if (performance.now() - this.lastReplyAt >= 20_000) {
      this.reconnect();
      return;
    }
    this.send({ type: "clock.probe", t1: performance.now() });
  }
  // Online/foreground can precede WebSocket's detection of a dead transport.
  resume() {
    if (this.closed || !this.credentials) return;
    if (
      !this.socket ||
      this.socket.readyState > WebSocket.OPEN ||
      performance.now() - this.lastReplyAt >= 20_000
    )
      this.reconnect();
    else if (this.connected) this.probe();
  }
  private reconnect() {
    if (this.closed || !this.credentials) return;
    clearTimeout(this.reconnectTimer);
    clearTimeout(this.connectTimer);
    clearInterval(this.clockTimer);
    const previous = this.socket;
    this.socket = null;
    this.connected = false;
    this.disconnectedAt ??= performance.now();
    previous?.close(4000, "Signaling reconnect");
    this.notify();
    this.connect();
  }
  send(message: ClientMessage): boolean {
    if (this.socket?.readyState !== WebSocket.OPEN) {
      if (message.type !== "clock.probe")
        this.diagnostic("message.not_sent", { type: message.type });
      return false;
    }
    const shared =
      message.type === "record.status"
        ? { ...message, status: sharedRecordingStatus(message.status) }
        : message;
    this.socket.send(JSON.stringify(shared));
    return true;
  }
  leave() {
    this.requestRevision++;
    this.identityRequest?.abort();
    if (this.credentials) this.diagnostic("room.left");
    this.closed = true;
    clearTimeout(this.reconnectTimer);
    clearInterval(this.clockTimer);
    clearTimeout(this.connectTimer);
    const socket = this.socket;
    this.socket = null;
    socket?.close(1000, "Leave room");
    this.signalingSession = crypto.randomUUID();
    this.connected = false;
    this.state = null;
    this.serverEpoch = null;
    this.disconnectedAt = undefined;
    this.credentials = null;
    this.telemetryEnabled = false;
    this.diagnosticsSupported = false;
    this.remoteDiagnostics.clear();
    this.identityReleased = this.releaseIdentity?.() ?? this.identityReleased;
    this.releaseIdentity = null;
    void this.identityReleased.catch(() => undefined);
    this.notify();
  }
}
