import { afterEach, expect, it, vi } from "vitest";
import { LiveMesh } from "../apps/client/src/live/mesh.js";
import type { CaptureManager } from "../apps/client/src/capture/manager.js";
import type { RoomClient } from "../apps/client/src/room/client.js";
import type { Peer, RoomState } from "../packages/protocol/src/index.js";

const selfId = "ffffffff-ffff-4fff-afff-ffffffffffff";
const peer: Peer = {
  id: "00000000-0000-4000-a000-000000000001",
  name: "Sender",
  role: "guest",
  connected: true,
  connectionId: "first-connection",
  ready: false,
  recording: null,
  media: {
    micMuted: false,
    camMuted: false,
    sharing: false,
    livePaused: false,
  },
};
class Connection {
  constructor(readonly configuration: RTCConfiguration) {}
  signalingState = "stable";
  connectionState = "new";
  iceConnectionState = "new";
  remoteDescription: RTCSessionDescriptionInit | null = null;
  localDescription: RTCSessionDescriptionInit | null = null;
  restartIce = vi.fn();
  getConfiguration() {
    return this.configuration;
  }
  setConfiguration = vi.fn((configuration: RTCConfiguration) => {
    if (configuration.bundlePolicy !== this.configuration.bundlePolicy)
      throw new DOMException("Cannot change bundle policy", "InvalidModificationError");
  });
  private nextSlot = 0;
  slots = ["audio", "video", "video"].map((kind) => ({
    receiver: { track: { kind } },
    sender: { replaceTrack: async () => {}, track: null },
  }));
  getTransceivers() {
    return this.slots;
  }
  addTransceiver() {
    return this.slots[this.nextSlot++];
  }
  createDataChannel(label: string) {
    return { label, close() {} };
  }
  async setRemoteDescription(description: RTCSessionDescriptionInit) {
    this.remoteDescription = description;
  }
  async setLocalDescription() {
    this.localDescription = { type: "answer", sdp: "answer" };
  }
  close() {
    this.signalingState = "closed";
    this.connectionState = "closed";
  }
}
it("keeps a healthy peer during a short signaling outage in the same generation", async () => {
  const { room, publish } = connectionFixture();
  const state = {
    ...room.state,
    peers: [peer, { ...peer, id: selfId, connectionId: "self-generation" }],
  };
  const welcome = () =>
    publish({
      type: "welcome",
      participantId: selfId,
      state,
      iceServers: [],
      serverEpoch: "unchanged-epoch",
    });
  welcome();
  await vi.waitFor(() => expect(mesh.remotes.has(peer.id)).toBe(true));
  const original = mesh.remotes.get(peer.id)!;
  const pc = original.pc as unknown as Connection;
  pc.iceConnectionState = pc.connectionState = "connected";
  const audioTrack = {} as MediaStreamTrack;
  Object.assign(mesh.capture, { audioTrack });
  const replaceTrack = vi.fn(async (_track: MediaStreamTrack | null) => {});
  original.senders.audio = { replaceTrack } as unknown as RTCRtpSender;

  room.connected = false;
  room.dispatchEvent(new Event("change"));
  await vi.waitFor(() => expect(replaceTrack).toHaveBeenLastCalledWith(null));
  expect(mesh.remotes.get(peer.id)).toBe(original);
  room.connected = true;
  welcome();
  await vi.waitFor(() => expect(replaceTrack).toHaveBeenLastCalledWith(audioTrack));
  expect(mesh.remotes.get(peer.id)).toBe(original);

  publish({
    type: "room.state",
    state: {
      ...state,
      peers: [
        { ...peer, connected: false, reconnecting: true },
        state.peers[1],
      ],
    },
  });
  await vi.waitFor(() => expect(original.peer.connected).toBe(false));
  expect(mesh.remotes.get(peer.id)).toBe(original);
  welcome();
  await vi.waitFor(() => expect(original.peer.connected).toBe(true));
  expect(mesh.remotes.get(peer.id)).toBe(original);
  publish({
    type: "room.state",
    state: {
      ...state,
      peers: [{ ...peer, connectionId: "next-generation" }, state.peers[1]],
    },
  });
  await vi.waitFor(() => expect(mesh.remotes.get(peer.id)).not.toBe(original));
});
let mesh: LiveMesh;
afterEach(() => {
  mesh?.dispose();
  vi.unstubAllGlobals();
});

function connectionFixture(participantId = selfId) {
  vi.stubGlobal("RTCPeerConnection", Connection);
  vi.stubGlobal("MediaStream", class {});
  const room = Object.assign(new EventTarget(), {
    credentials: { participantId },
    connected: true,
    state: { roomId: "test-room", peers: [peer], take: null } as RoomState,
    send: vi.fn(),
  });
  mesh = new LiveMesh(
    room as unknown as RoomClient,
    new EventTarget() as CaptureManager,
  );
  const publish = (detail: unknown) => {
    const state = (detail as { state?: RoomState }).state;
    if (state) room.state = state;
    room.dispatchEvent(new CustomEvent("message", { detail }));
  };
  publish({ type: "room.state", state: room.state });
  return { room, publish };
}

it("keeps a screen track detached if the peer's admission changes during an encoding update", async () => {
  const { room, publish } = connectionFixture();
  await vi.waitFor(() => expect(mesh.remotes.has(peer.id)).toBe(true));
  const remote = mesh.remotes.get(peer.id)!;
  const pc = remote.pc as unknown as Connection;
  pc.iceConnectionState = pc.connectionState = "connected";
  const track = { getSettings: () => ({ width: 640, height: 480 }) };
  Object.assign(mesh.capture, { screenTrack: track });
  let release!: () => void;
  const pending = new Promise<void>((resolve) => {
    release = resolve;
  });
  const setParameters = vi.fn(() => pending);
  const replaceTrack = vi.fn(async (_track: unknown) => {});
  remote.senders.screen = {
    getParameters: () => ({ encodings: [{}] }),
    setParameters,
    replaceTrack,
  } as unknown as RTCRtpSender;
  const update = mesh.setCompatibleScreen(true);
  await vi.waitFor(() => expect(setParameters).toHaveBeenCalled());
  publish({
    type: "room.state",
    state: {
      ...room.state,
      peers: [{ ...peer, connected: false, reconnecting: true }],
    },
  });
  release();
  await update;
  expect(replaceTrack).toHaveBeenCalledWith(null);
  expect(replaceTrack).not.toHaveBeenCalledWith(track);
});

it("recreates an unanswered initial offer when the offerer retries", async () => {
  connectionFixture("00000000-0000-4000-a000-000000000000");
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  const previous = mesh.remotes.get(peer.id)!;
  (previous.pc as unknown as Connection).signalingState = "have-local-offer";
  mesh.retry();
  await vi.waitFor(() => expect(mesh.remotes.get(peer.id)).not.toBe(previous));
  expect(previous.pc.signalingState).toBe("closed");
  expect(mesh.remotes.get(peer.id)?.linkId).not.toBe(previous.linkId);
});

it.each([
  { width: 1920, height: 1080, scale: 3 },
  { width: 1080, height: 1920, scale: 3 },
])(
  "caps explicitly selected live video without reconfiguring capture ($width x $height)",
  async (settings) => {
    connectionFixture();
    await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
    const remote = mesh.remotes.get(peer.id)!;
    const applyConstraints = vi.fn();
    const sender = (encoding: RTCRtpEncodingParameters = {}) => {
      let parameters = { encodings: [encoding] } as RTCRtpSendParameters;
      return {
        track: { getSettings: () => settings, applyConstraints },
        getParameters: () => structuredClone(parameters),
        setParameters: vi.fn(async (next: RTCRtpSendParameters) => {
          parameters = structuredClone(next);
        }),
        replaceTrack: vi.fn(),
      };
    };
    const video = sender(),
      audio = sender({ maxBitrate: 96_000 }),
      screen = sender({ maxBitrate: 1_500_000, maxFramerate: 15 });
    remote.senders = {
      video,
      audio,
      screen,
    } as unknown as typeof remote.senders;
    expect(mesh.economyVideo).toBe(false);
    await mesh.setEconomyVideo(true);
    expect(video.getParameters().encodings[0]).toMatchObject({
      maxBitrate: 800_000,
      maxFramerate: 15,
      scaleResolutionDownBy: settings.scale,
    });
    expect(audio.getParameters().encodings[0].maxBitrate).toBe(96_000);
    expect(screen.getParameters().encodings[0]).toMatchObject({
      maxBitrate: 1_500_000,
      maxFramerate: 15,
    });
    remote.stats.quality = 3;
    await mesh.setEconomyVideo(true);
    // Poor link: 640x360 in either orientation.
    expect(video.getParameters().encodings[0]).toMatchObject({
      maxBitrate: 500_000,
      maxFramerate: 15,
      scaleResolutionDownBy: 3,
    });
    remote.stats.quality = 0;
    await mesh.setEconomyVideo(false);
    // Good link: the full HD source unscaled (live up to the source).
    expect(video.getParameters().encodings[0]).toMatchObject({
      maxBitrate: 5_000_000,
      maxFramerate: 30,
      scaleResolutionDownBy: 1,
    });
    expect(video.replaceTrack).not.toHaveBeenCalled();
    expect(audio.setParameters).not.toHaveBeenCalled();
    expect(screen.setParameters).not.toHaveBeenCalled();
    expect(applyConstraints).not.toHaveBeenCalled();
  },
);

it("applies the chosen live limit when resuming a paused camera", async () => {
  connectionFixture();
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  const remote = mesh.remotes.get(peer.id)!;
  const track = { getSettings: () => ({ width: 1920, height: 1080 }) };
  Object.assign(mesh.capture, { cameraTrack: track });
  const sender = {
    track: track as typeof track | null,
    replaceTrack: vi.fn(async (next: typeof track | null) => {
      sender.track = next;
    }),
    getParameters: () => ({ encodings: [{}] }),
    setParameters: vi.fn(async () => {}),
  };
  remote.senders.video = sender as unknown as RTCRtpSender;
  await mesh.pause(true);
  await mesh.setEconomyVideo(true);
  expect(sender.setParameters).not.toHaveBeenCalled();
  await mesh.pause(false);
  expect(sender.track).toBe(track);
  expect(sender.setParameters).toHaveBeenCalledWith(
    expect.objectContaining({
      encodings: [
        expect.objectContaining({ maxFramerate: 15, scaleResolutionDownBy: 3 }),
      ],
    }),
  );
});

it("pauses each sender independently and closes a connection whose sender cannot detach", async () => {
  const { room, publish } = connectionFixture();
  const second = { ...peer, id: "00000000-0000-4000-a000-000000000002" };
  const state = { ...room.state, peers: [peer, second] };
  room.state = state;
  publish({ type: "room.state", state });
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(2));
  const firstRemote = mesh.remotes.get(peer.id)!;
  const secondRemote = mesh.remotes.get(second.id)!;
  const broken = vi.fn(async () => {
    throw new DOMException("Sender closed", "InvalidStateError");
  });
  const firstVideo = vi.fn(async () => {}),
    firstDisplay = vi.fn(async () => {}),
    secondAudio = vi.fn(async () => {}),
    secondVideo = vi.fn(async () => {}),
    secondDisplay = vi.fn(async () => {});
  firstRemote.senders = {
    audio: { replaceTrack: broken },
    video: { replaceTrack: firstVideo },
    screen: { replaceTrack: firstDisplay },
  } as unknown as typeof firstRemote.senders;
  secondRemote.senders = {
    audio: { replaceTrack: secondAudio },
    video: { replaceTrack: secondVideo },
    screen: { replaceTrack: secondDisplay },
  } as unknown as typeof secondRemote.senders;
  const pausing = mesh.pause(true);
  expect(mesh.paused).toBe(false);
  expect(mesh.pausing).toBe(true);
  await pausing;
  for (const replaceTrack of [
    broken,
    firstVideo,
    firstDisplay,
    secondAudio,
    secondVideo,
    secondDisplay,
  ])
    expect(replaceTrack).toHaveBeenCalledWith(null);
  expect(firstRemote.pc.signalingState).toBe("closed");
  expect(mesh.remotes.get(second.id)).toBe(secondRemote);
  expect(mesh.paused).toBe(true);
  expect(mesh.pausing).toBe(false);
});

// Up to the source on a good link, never above the native receive bound.
it.each([
  { width: 3840, height: 2160, scale: 1 },
  { width: 1080, height: 1920, scale: 1 },
  { width: 5120, height: 1440, scale: 5120 / 3840 },
  { width: 1440, height: 3440, scale: 3440 / 2160 },
])(
  "bounds compatible screen live before attachment ($width x $height)",
  async (settings) => {
    connectionFixture();
    await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
    const remote = mesh.remotes.get(peer.id)!;
    const applyConstraints = vi.fn();
    const track = { getSettings: () => settings, applyConstraints };
    Object.assign(mesh.capture, { screenTrack: track });
    const order: string[] = [];
    let parameters = { encodings: [{}] } as RTCRtpSendParameters;
    const sender = {
      track: null as typeof track | null,
      replaceTrack: vi.fn(async (next: typeof track | null) => {
        order.push(next ? "attach" : "detach");
        sender.track = next;
      }),
      getParameters: () => structuredClone(parameters),
      setParameters: vi.fn(async (next: RTCRtpSendParameters) => {
        order.push("profile");
        parameters = structuredClone(next);
      }),
    };
    remote.senders.screen = sender as unknown as RTCRtpSender;
    expect(mesh.compatibleScreen).toBe(true);
    await mesh.setCompatibleScreen(true);
    expect(order).toEqual(["detach", "profile", "attach"]);
    expect(parameters.encodings[0]).toMatchObject({
      maxBitrate: 8_000_000,
      maxFramerate: 15,
      scaleResolutionDownBy: settings.scale,
    });
    expect(sender.track).toBe(track);
    expect(applyConstraints).not.toHaveBeenCalled();
    await mesh.pause(true);
    await mesh.setCompatibleScreen(false);
    await mesh.setCompatibleScreen(true);
    expect(sender.track).toBeNull();
    order.length = 0;
    await mesh.pause(false);
    expect(order).toEqual(["detach", "profile", "attach"]);
    expect(applyConstraints).not.toHaveBeenCalled();
  },
);

it.each(["pending negotiation", "profile rejected", "retired link"])(
  "keeps compatible screen detached after %s",
  async (condition) => {
    connectionFixture();
    await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
    const remote = mesh.remotes.get(peer.id)!;
    const track = { getSettings: () => ({ width: 3840, height: 2160 }) };
    Object.assign(mesh.capture, { screenTrack: track });
    const errors: unknown[] = [];
    mesh.addEventListener("error", (e) =>
      errors.push((e as CustomEvent).detail),
    );
    let negotiated = condition !== "pending negotiation";
    const sender = {
      track: track as typeof track | null,
      replaceTrack: vi.fn(async (next: typeof track | null) => {
        sender.track = next;
      }),
      getParameters: () => ({ encodings: negotiated ? [{}] : [] }),
      setParameters: vi.fn(async () => {
        if (condition === "profile rejected")
          throw Error("fixture profile rejected");
        if (condition === "retired link") mesh.close();
      }),
    };
    remote.senders.screen = sender as unknown as RTCRtpSender;
    await mesh.setCompatibleScreen(true);
    expect(sender.track).toBeNull();
    if (condition === "profile rejected")
      expect(errors).toEqual(["Liveprofil: fixture profile rejected"]);
    if (condition === "pending negotiation") {
      expect(sender.setParameters).not.toHaveBeenCalled();
      negotiated = true;
      await mesh.refresh();
      expect(sender.track).toBe(track);
    }
  },
);

it("applies the compatible screen envelope to a replacement source without constraining either original", async () => {
  connectionFixture();
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  const remote = mesh.remotes.get(peer.id)!;
  const original = {
    getSettings: () => ({ width: 3840, height: 2160 }),
    applyConstraints: vi.fn(),
  };
  const replacement = {
    getSettings: () => ({ width: 5120, height: 2880 }),
    applyConstraints: vi.fn(),
  };
  Object.assign(mesh.capture, { screenTrack: original });
  let release!: () => void;
  const gate = new Promise<void>((r) => {
    release = r;
  });
  const attached: unknown[] = [];
  const profiles: RTCRtpSendParameters[] = [];
  const sender = {
    track: null,
    replaceTrack: vi.fn(async (t: unknown) => {
      if (t) attached.push(t);
    }),
    getParameters: () => ({ encodings: [{}] }),
    setParameters: vi.fn(async (p: RTCRtpSendParameters) => {
      profiles.push(p);
      if (profiles.length === 1) await gate;
    }),
  };
  remote.senders.screen = sender as unknown as RTCRtpSender;
  const first = mesh.setCompatibleScreen(true);
  await vi.waitFor(() => expect(profiles.length).toBe(1));
  Object.assign(mesh.capture, { screenTrack: replacement });
  const next = mesh.refresh();
  release();
  await Promise.all([first, next]);
  expect(attached).toEqual([replacement]);
  expect(profiles.map((p) => p.encodings[0].scaleResolutionDownBy)).toEqual([
    1,
    5120 / 3840,
  ]);
  expect(original.applyConstraints).not.toHaveBeenCalled();
  expect(replacement.applyConstraints).not.toHaveBeenCalled();
});

it.each([false, true])(
  "serializes live choices and skips retired connections (retired=%s)",
  async (retired) => {
    connectionFixture();
    await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
    const remote = mesh.remotes.get(peer.id)!;
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    let transaction = 0;
    const sender = {
      track: { getSettings: () => ({ width: 1920, height: 1080 }) },
      getParameters: () => ({
        transactionId: String(transaction),
        encodings: [{}],
      }),
      setParameters: vi.fn(async (parameters: RTCRtpSendParameters) => {
        if (!transaction) await gate;
        expect(parameters.transactionId).toBe(String(transaction));
        transaction++;
      }),
    };
    remote.senders.video = sender as unknown as RTCRtpSender;
    const first = mesh.setEconomyVideo(true);
    await vi.waitFor(() =>
      expect(sender.setParameters).toHaveBeenCalledTimes(1),
    );
    const second = mesh.setEconomyVideo(false);
    await Promise.resolve();
    expect(sender.setParameters).toHaveBeenCalledTimes(1);
    if (retired) mesh.close();
    release();
    await Promise.all([first, second]);
    expect(sender.setParameters).toHaveBeenCalledTimes(retired ? 1 : 2);
    if (!retired)
      expect(
        sender.setParameters.mock.lastCall?.[0].encodings[0].maxFramerate,
      ).toBe(30);
  },
);

it("drops queued signaling from a room that was left before processing", async () => {
  const { room, publish } = connectionFixture();
  room.credentials = { participantId: crypto.randomUUID() };
  room.state = { ...room.state, roomId: "new-room", peers: [] };
  publish({ type: "room.state", state: room.state });
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
  expect(mesh.remotes.size).toBe(0);
});

it("forces relay routes from welcome and preserves the policy when rebuilding", async () => {
  const { room, publish } = connectionFixture(
    "00000000-0000-4000-a000-000000000000",
  );
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  const iceServers = [
    {
      urls: "turn:relay.example.test:3478",
      username: "test",
      credential: "private",
    },
  ];
  publish({
    type: "welcome",
    participantId: room.credentials.participantId,
    iceServers,
    iceTransportPolicy: "relay",
    state: room.state,
  });
  await vi.waitFor(() =>
    expect(mesh.diagnosticIceTransportPolicy()).toBe("relay"),
  );
  expect(mesh.remotes.get(peer.id)!.pc.setConfiguration).toHaveBeenCalledWith({
    iceServers,
    iceTransportPolicy: "relay",
    bundlePolicy: "max-bundle",
  });
  mesh.retry();
  await vi.waitFor(() =>
    expect(
      (mesh.remotes.get(peer.id)!.pc as unknown as Connection).configuration
        .iceTransportPolicy,
    ).toBe("relay"),
  );
  publish({
    type: "welcome",
    participantId: room.credentials.participantId,
    iceServers: [],
    state: room.state,
  });
  await vi.waitFor(() =>
    expect(mesh.diagnosticIceTransportPolicy()).toBe("all"),
  );
});

it("lets the answerer request a new link before an initial offer arrives", async () => {
  const { room } = connectionFixture();
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  mesh.retry();
  expect(room.send).toHaveBeenCalledWith({
    type: "peer.signal",
    to: peer.id,
    linkId: undefined,
    restart: true,
  });
});

it("reports STUN errors and ICE state changes even before a diagnostic panel is opened", async () => {
  connectionFixture();
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  const events: unknown[] = [];
  mesh.addEventListener("diagnostic", (event) =>
    events.push((event as CustomEvent).detail),
  );
  const pc = mesh.remotes.get(peer.id)!.pc;
  pc.onicecandidateerror!({
    url: "stun:stun.example.test:3478",
    address: "192.0.2.1",
    port: 1234,
    errorCode: 701,
    errorText: "STUN binding timed out",
  } as RTCPeerConnectionIceErrorEvent);
  pc.oniceconnectionstatechange!(new Event("iceconnectionstatechange"));
  expect(events).toContainEqual(
    expect.objectContaining({
      event: "ice.candidate_error",
      detail: expect.objectContaining({
        data: expect.objectContaining({ code: 701 }),
      }),
    }),
  );
  expect(events).toContainEqual(
    expect.objectContaining({ event: "ice.state" }),
  );
  expect(mesh.remotes.get(peer.id)!.pc).toBe(pc);
});

it("honors current restart requests and ignores delayed requests for an old link", async () => {
  const { publish } = connectionFixture("00000000-0000-4000-a000-000000000000");
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  const previous = mesh.remotes.get(peer.id)!;
  const restart = (linkId: string) =>
    publish({
      type: "peer.signal",
      from: peer.id,
      connectionId: peer.connectionId,
      linkId,
      restart: true,
    });
  restart(previous.linkId!);
  await vi.waitFor(() => expect(mesh.remotes.get(peer.id)).not.toBe(previous));
  const replacement = mesh.remotes.get(peer.id)!;
  restart(previous.linkId!);
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(mesh.remotes.get(peer.id)).toBe(replacement);
});

it("recreates stalled links after this participant reconnects to signaling", async () => {
  const { room, publish } = connectionFixture();
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  const welcome = (connectionId: string) => {
    room.state.peers = [peer, { ...peer, id: selfId, connectionId }];
    publish({
      type: "welcome",
      participantId: selfId,
      iceServers: [],
      state: room.state,
    });
  };
  const previous = mesh.remotes.get(peer.id)!;
  welcome("first-self-connection");
  await vi.waitFor(() =>
    expect(previous.pc.setConfiguration).toHaveBeenCalled(),
  );
  expect(mesh.remotes.get(peer.id)).toBe(previous);
  welcome("second-self-connection");
  await vi.waitFor(() => expect(mesh.remotes.get(peer.id)).not.toBe(previous));
  expect(previous.pc.signalingState).toBe("closed");
});

it("rebuilds file and live connections after a sender reload, even without an offline event", async () => {
  vi.stubGlobal("RTCPeerConnection", Connection);
  vi.stubGlobal("MediaStream", class {});
  const room = Object.assign(new EventTarget(), {
    credentials: { participantId: selfId },
    state: null as RoomState | null,
    send: vi.fn(),
  });
  mesh = new LiveMesh(
    room as unknown as RoomClient,
    new EventTarget() as CaptureManager,
  );
  const publish = (peers: Peer[]) => {
    room.state = { roomId: "test-room", peers, take: null };
    room.dispatchEvent(
      new CustomEvent("message", {
        detail: { type: "room.state", state: room.state },
      }),
    );
  };
  publish([peer]);
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  const old = mesh.remotes.get(peer.id)!;
  publish([{ ...peer, connectionId: "second-connection" }]);
  await vi.waitFor(() => expect(mesh.remotes.get(peer.id)).not.toBe(old));
  expect(old.pc.signalingState).toBe("closed");
  expect(mesh.remotes.get(peer.id)?.peer.connectionId).toBe(
    "second-connection",
  );
  const signal = (linkId: string) =>
    room.dispatchEvent(
      new CustomEvent("message", {
        detail: {
          type: "peer.signal",
          from: peer.id,
          connectionId: "second-connection",
          linkId,
          description: { type: "offer", sdp: "offer" },
        },
      }),
    );
  signal("first-link");
  await vi.waitFor(() =>
    expect(mesh.remotes.get(peer.id)?.linkId).toBe("first-link"),
  );
  const firstLink = mesh.remotes.get(peer.id)!;
  signal("replacement-link");
  await vi.waitFor(() =>
    expect(mesh.remotes.get(peer.id)?.linkId).toBe("replacement-link"),
  );
  expect(firstLink.pc.signalingState).toBe("closed");
  signal("first-link");
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(mesh.remotes.get(peer.id)?.linkId).toBe("replacement-link");
  publish([{ ...peer, connected: false }]);
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(0));
  publish([{ ...peer, connectionId: "third-connection" }]);
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(1));
  publish([]);
  await vi.waitFor(() => expect(mesh.remotes.size).toBe(0));
});
