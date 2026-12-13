export type OutputDevice = { deviceId: string; label: string };

export class PlaybackOutput {
  device: OutputDevice | null = null;
  busy = false;
  error = "";
  private readonly players = new Set<HTMLMediaElement>();
  private routing = Promise.resolve();
  private revision = 0;

  constructor(private readonly changed: () => void) {}

  get selectionRevision() {
    return this.revision;
  }

  get supported() {
    return (
      typeof HTMLMediaElement !== "undefined" &&
      typeof HTMLMediaElement.prototype.setSinkId === "function"
    );
  }

  get canPick() {
    return (
      this.supported &&
      typeof this.mediaDevices?.selectAudioOutput === "function"
    );
  }

  private get mediaDevices() {
    return navigator.mediaDevices as
      | (MediaDevices & {
          selectAudioOutput?: () => Promise<MediaDeviceInfo>;
        })
      | undefined;
  }

  attach(player: HTMLMediaElement, requireSelectedDevice = false) {
    this.players.add(player);
    const ready = this.route(async () => {
      if (!this.device || !this.players.has(player)) return;
      try {
        await player.setSinkId(this.device.deviceId);
      } catch (error) {
        if (requireSelectedDevice) throw new Error(this.message(error));
        await this.restore(null, error);
      }
    });
    return { ready, detach: () => this.players.delete(player) };
  }

  async select(device: OutputDevice | null | "pick") {
    if (!this.supported || this.busy) return;
    this.busy = true;
    this.error = "";
    this.changed();
    try {
      const selected =
        device === "pick"
          ? await this.mediaDevices?.selectAudioOutput?.()
          : device;
      if (selected === undefined) return;
      const next =
        selected?.deviceId && selected.deviceId !== "default" ? selected : null;
      await this.route(async () => {
        try {
          await this.apply(next);
          this.device = next;
          this.revision++;
        } catch (error) {
          await this.restore(this.device, error);
        }
      });
    } catch (error) {
      this.error = this.message(error);
    } finally {
      this.busy = false;
      this.changed();
    }
  }

  checkInventory(
    devices: readonly MediaDeviceInfo[],
    revision = this.selectionRevision,
  ) {
    const selected = this.device;
    if (
      revision === this.selectionRevision &&
      selected &&
      !devices.some(
        (device) =>
          device.kind === "audiooutput" &&
          device.deviceId === selected.deviceId,
      )
    ) {
      return this.route(async () => {
        if (this.device !== selected || revision !== this.selectionRevision)
          return;
        await this.restore(
          null,
          new Error("Das gewählte Gerät ist nicht mehr verfügbar."),
        );
      });
    }
  }

  private route(work: () => Promise<void>) {
    const next = this.routing.then(work);
    this.routing = next.catch(() => undefined);
    return next;
  }

  private async apply(device: OutputDevice | null) {
    const targets = this.players.size
      ? [...this.players]
      : [document.createElement("audio")];
    const results = await Promise.allSettled(
      targets.map((target) => target.setSinkId(device?.deviceId ?? "")),
    );
    const failure = results.find((result) => result.status === "rejected");
    if (failure) throw failure.reason;
  }

  private async restore(previous: OutputDevice | null, error: unknown) {
    this.error = this.message(error);
    try {
      await this.apply(previous);
      this.device = previous;
    } catch {
      this.device = null;
      if (previous) {
        try {
          await this.apply(null);
        } catch (fallback) {
          this.error = `Aktive Audioausgabe konnte nicht bestätigt werden. ${this.message(fallback)}`;
        }
      } else {
        this.error = `Aktive Audioausgabe konnte nicht bestätigt werden. ${this.error}`;
      }
    }
    this.changed();
  }

  private message(error: unknown) {
    return `Ausgabegerät konnte nicht gewechselt werden. ${error instanceof Error ? error.message : String(error)}`;
  }
}
