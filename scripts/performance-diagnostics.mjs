// Optional CDP diagnostics for the synthetic production benchmark only. CPU
// profiles sample JS isolates, not native codec/GPU/audio thread utilization.
export class PerformanceDiagnostics {
  constructor(browser) {
    this.browser = browser;
    this.workers = new Map();
    this.players = new Map();
    this.pending = new Set();
    this.capabilities = [];
    browser.socket.addEventListener("message", (raw) => {
      const event = JSON.parse(raw.data);
      if (event.method === "Target.attachedToTarget") {
        const { sessionId, targetInfo } = event.params;
        if (targetInfo.type !== "worker") return;
        const worker = {
          sessionId,
          context: `worker-${this.workers.size + 1}`,
          active: true,
        };
        this.workers.set(sessionId, worker);
        const operation = this.enableMedia(sessionId).finally(() =>
          this.pending.delete(operation),
        );
        this.pending.add(operation);
      } else if (event.method === "Target.detachedFromTarget") {
        const worker = this.workers.get(event.params.sessionId);
        if (worker) worker.active = false;
      } else if (event.method === "Media.playerPropertiesChanged") {
        const key = `${event.sessionId}:${event.params.playerId}`;
        const player = this.players.get(key) || {
          context:
            event.sessionId === browser.session
              ? "page"
              : this.workers.get(event.sessionId)?.context || "unattributed",
          properties: {},
        };
        // Never copy URLs, session credentials or arbitrary media messages.
        for (const { name, value } of event.params.properties)
          if (
            /encoder|decoder|codec|dimensions|resolution|frame.*rate/i.test(
              name,
            )
          )
            player.properties[name] = value;
        this.players.set(key, player);
      }
    });
  }

  async enableMedia(sessionId) {
    const context =
      sessionId === this.browser.session
        ? "page"
        : this.workers.get(sessionId)?.context;
    try {
      await this.browser.call("Media.enable", {}, sessionId);
      this.capabilities.push({ context, media: true });
    } catch {
      this.capabilities.push({ context, media: false });
    }
  }

  async enable() {
    await this.enableMedia(this.browser.session);
    await this.browser.call(
      "Target.setAutoAttach",
      {
        autoAttach: true,
        waitForDebuggerOnStart: false,
        flatten: true,
        filter: [{ type: "worker" }, { exclude: true }],
      },
      this.browser.session,
    );
  }

  snapshot() {
    return {
      activeWorkers: [...this.workers.values()].filter((w) => w.active).length,
      workersCreated: this.workers.size,
      observedMediaProperties: [...this.players.values()]
        .filter((p) => Object.keys(p.properties).length)
        .map((p) => ({ context: p.context, properties: { ...p.properties } })),
      capabilities: this.capabilities.map((c) => ({ ...c })),
    };
  }

  async startProfiles() {
    await Promise.allSettled(this.pending);
    this.profiles = [];
    const sessions = [
      { sessionId: this.browser.session, context: "page" },
      ...[...this.workers.values()]
        .filter((w) => w.active)
        .map((w) => ({
          sessionId: w.sessionId,
          context: w.context,
        })),
    ];
    for (const session of sessions) {
      await this.browser.call("Profiler.enable", {}, session.sessionId);
      await this.browser.call(
        "Profiler.setSamplingInterval",
        { interval: 1000 },
        session.sessionId,
      );
      await this.browser.call("Profiler.start", {}, session.sessionId);
      this.profiles.push(session);
    }
  }

  async stopProfiles() {
    return Promise.all(
      this.profiles.map(async ({ sessionId, context }) => {
        const { profile } = await this.browser.call(
          "Profiler.stop",
          {},
          sessionId,
        );
        const nodes = new Map(profile.nodes.map((node) => [node.id, node]));
        const totals = new Map();
        for (let i = 0; i < (profile.samples?.length || 0); i++) {
          const frame = nodes.get(profile.samples[i])?.callFrame;
          const name = frame?.functionName || "(anonymous)";
          totals.set(
            name,
            (totals.get(name) || 0) + (profile.timeDeltas?.[i] || 0),
          );
        }
        return {
          context,
          seconds: (profile.endTime - profile.startTime) / 1e6,
          samples: profile.samples?.length || 0,
          sampledWallMilliseconds: [...totals]
            .sort((a, b) => b[1] - a[1])
            .slice(0, 15)
            .map(([name, us]) => ({ name, ms: us / 1000 })),
        };
      }),
    );
  }
}
