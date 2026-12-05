// Actual coordinator HTTP/WSS -> native room actor -> Windows MFT originals.
// Paced synthetic video + two audio sources, through the production room adapter.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readFile, readdir, writeFile } from "node:fs/promises";
import { createServer, request as httpRequest } from "node:http";
import { createServer as netServer } from "node:net";
import { basename, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { WebSocket, WebSocketServer } from "ws";
import { TestBrowser } from "./browser-test-driver.mjs";

assert.equal(process.platform, "win32");
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/recording-room-"));
const children = new Set(),
  pairs = new Set(),
  media = new Map(),
  cases = [],
  takes = [];
const binary = resolve("target/debug/examples/recording_room_probe.exe");
const serverBinary = resolve("target/debug/localtake-server.exe");
const archiveBinary = resolve("target/debug/examples/archive_probe.exe");
const digest = (b) => createHash("sha256").update(b).digest("hex");
const browser = new TestBrowser(join(root, "browser"), {
  binding:
    "document.title === 'Synthetic native room recording' ? {capture:true} : null",
});
await mkdir(browser.profile);
let coordinator,
  native,
  dropStop = false,
  holdReady = false,
  releaseReady,
  stoppedMessages = 0,
  connections = 0;
const recordMessages = { prepare: 0, start: 0, stop: 0 };
const wireTimes = new Map();
function launch(file, args, input = false, env = process.env) {
  const child = spawn(file, args, {
    windowsHide: true,
    env,
    stdio: [input ? "pipe" : "ignore", input ? "pipe" : "ignore", "pipe"],
  });
  children.add(child);
  child.once("exit", () => children.delete(child));
  child.once("error", () => children.delete(child));
  child.errors = "";
  child.stderr.on("data", (b) => {
    child.errors = (child.errors + b).slice(-4000);
  });
  child.stdin?.on("error", () => {});
  return child;
}
async function stop(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const closed = once(child, "close");
  child.kill();
  await closed;
}
async function freePort() {
  const s = netServer();
  s.listen(0, "127.0.0.1");
  await once(s, "listening");
  const port = s.address().port;
  await new Promise((r) => s.close(r));
  return port;
}
const backendPort = await freePort();
const proxy = createServer((request, response) => {
  if (request.url === "/decoder") {
    response.writeHead(200, { "Content-Type": "text/html" });
    response.end(
      "<!doctype html><title>Synthetic native room recording</title>",
    );
    return;
  }
  if (request.url === "/mediabunny.mjs") {
    readFile(resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs"))
      .then((b) => {
        response.writeHead(200, { "Content-Type": "text/javascript" });
        response.end(b);
      })
      .catch(() => {
        response.writeHead(500);
        response.end();
      });
    return;
  }
  if (media.has(request.url)) {
    response.writeHead(200, { "Content-Type": "video/mp4" });
    response.end(media.get(request.url));
    return;
  }
  const forwarded = httpRequest(
    {
      host: "127.0.0.1",
      port: backendPort,
      path: request.url,
      method: request.method,
      headers: request.headers,
    },
    (back) => {
      response.writeHead(back.statusCode, back.headers);
      back.pipe(response);
    },
  );
  forwarded.on("error", () => {
    response.writeHead(502);
    response.end();
  });
  request.pipe(forwarded);
});
proxy.listen(0, "127.0.0.1");
await once(proxy, "listening");
const origin = `http://127.0.0.1:${proxy.address().port}`;
const environment = {
  ...process.env,
  HOST: "127.0.0.1",
  PORT: String(backendPort),
  NODE_ENV: "development",
  PUBLIC_ORIGIN: origin,
  ROOM_SIGNING_SECRET: randomBytes(32).toString("hex"),
  TURN_ENABLED: "false",
  TURN_URLS: "",
  TURN_SHARED_SECRET: "",
  TELEMETRY_DIR: "",
  CLIENT_DIR: resolve("dist/client"),
};
const sockets = new WebSocketServer({
  noServer: true,
  maxPayload: 4 * 1024 * 1024,
});
proxy.on("upgrade", (request, socket, head) =>
  sockets.handleUpgrade(request, socket, head, (front) => {
    const back = new WebSocket(`ws://127.0.0.1:${backendPort}${request.url}`, {
      origin,
    });
    const pair = { front, back };
    pairs.add(pair);
    connections++;
    const pending = [];
    front.on("message", (data, binary) => {
      if (holdReady && !binary) {
        const message = JSON.parse(data.toString());
        if (
          message.type === "record.ready" &&
          message.ready &&
          message.prepared
        ) {
          holdReady = false;
          releaseReady = () => back.send(data, { binary });
          return;
        }
      }
      if (back.readyState === WebSocket.OPEN) back.send(data, { binary });
      else if (pending.length < 8) pending.push([data, binary]);
      else front.terminate();
    });
    back.on("open", () => {
      for (const [data, binary] of pending) back.send(data, { binary });
      pending.length = 0;
    });
    back.on("message", (data, binary) => {
      const message = binary ? {} : JSON.parse(data.toString());
      if (message.type === "record.prepare") recordMessages.prepare++;
      if (message.type === "record.start") {
        recordMessages.start++;
        wireTimes.set(message.take.id, { startAt: message.take.startAt });
      }
      if (message.type === "record.stop") {
        recordMessages.stop++;
        const times = wireTimes.get(message.recordingId);
        if (times) times.stopAt = message.stopAt;
      }
      if (
        dropStop &&
        (message.type === "record.stop" ||
          (message.type === "room.state" &&
            ["stopping", "done"].includes(message.state.take?.phase)))
      ) {
        stoppedMessages++;
        return;
      }
      if (front.readyState === WebSocket.OPEN) front.send(data, { binary });
    });
    front.on("error", () => {});
    back.on("error", () => {});
    front.on("close", () => {
      back.terminate();
      pairs.delete(pair);
    });
    back.on("close", () => {
      if (front.readyState === WebSocket.OPEN) front.close(1012);
      pairs.delete(pair);
    });
  }),
);
function dropSockets() {
  for (const { front, back } of [...pairs]) {
    front.terminate();
    back.terminate();
  }
}
async function serverReady() {
  for (let i = 0; i < 100; i++) {
    assert.equal(coordinator.exitCode, null, "owned coordinator exited");
    try {
      if (
        (
          await fetch(`http://127.0.0.1:${backendPort}/healthz`, {
            signal: AbortSignal.timeout(500),
          })
        ).ok
      )
        return;
    } catch {}
    await delay(100);
  }
  throw new Error("coordinator readiness deadline");
}
class Native {
  constructor(
    directory,
    layout = "mixed",
    startup = "create",
    resumeActive = false,
  ) {
    this.directory = directory;
    this.layout = layout;
    this.child = launch(binary, [directory, origin, layout, startup], true, {
      ...process.env,
      LOCALTAKE_PROBE_RESUME_ACTIVE: resumeActive ? "1" : "0",
    });
    this.latest = null;
    this.serial = 0;
    this.previewEvents = [];
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      const message = JSON.parse(line);
      if (message.event === "preview") {
        this.previewEvents.push(message);
        return;
      }
      this.latest = message;
      this.serial++;
      assert(!("inviteLink" in this.latest));
    });
  }
  send(value) {
    this.child.stdin.write(JSON.stringify(value) + "\n");
    return this.serial;
  }
  async wait(predicate, label, after = -1) {
    const until = Date.now() + 45000;
    while (Date.now() < until) {
      if (this.serial > after && this.latest && predicate(this.latest))
        return this.latest;
      if (this.child.exitCode !== null)
        throw new Error(
          `${label}: native exited ${this.child.exitCode}: ${this.child.errors}`,
        );
      await delay(40);
    }
    throw new Error(
      `${label}: ${JSON.stringify({ connected: this.latest?.connected, recorder: this.latest?.recorder, error: this.latest?.error, archiveError: this.latest?.archive?.error })}`,
    );
  }
  async close() {
    if (this.child.exitCode !== null) return;
    const closed = once(this.child, "close");
    this.send({ type: "shutdown" });
    this.child.stdin.end();
    const [code] = await Promise.race([
      closed,
      delay(30000, undefined, { ref: false }).then(() => {
        throw new Error("native joined shutdown deadline");
      }),
    ]);
    assert.equal(code, 0, this.child.errors);
    await writeFile(
      join(this.directory, "native-stderr.log"),
      this.child.errors,
    );
    assert.equal(
      this.latest.sessionOpen,
      false,
      "room owner must join before shutdown completes",
    );
    if (this.lastTake) this.lastTake.previewTo = this.previewEvents.length;
    assert.equal(
      this.previewEvents.at(-1)?.active,
      false,
      "preview empty after actual owner shutdown",
    );
  }
}
const ready = (s) =>
  s.sessionOpen &&
  s.connected &&
  s.clock.synchronized &&
  s.participants.find((p) => p.id === s.participantId)?.ready;
async function begin(beforeStart) {
  await native.wait(ready, "native source/clock readiness");
  if (native.lastTake) native.lastTake.previewTo = native.previewEvents.length;
  const commandId = randomUUID(),
    before = native.send({ type: "prepare", commandId });
  if (beforeStart) await beforeStart(before);
  const started = await native.wait(
    (s) =>
      s.recorder?.phase === "recording" &&
      s.recorder.status?.state === "recording",
    "acknowledged native start",
    before,
  );
  const take = {
    id: started.recorder.recordingId,
    participantId: started.participantId,
    epoch: started.serverEpoch,
    roomId: started.active.room_id,
    commandId,
    layout: native.layout,
    directory: native.directory,
    previewEvents: native.previewEvents,
    previewFrom: native.previewEvents.length,
  };
  native.lastTake = take;
  return take;
}
async function finish(take) {
  const before = native.send({
    type: "stop",
    commandId: randomUUID(),
    recordingId: take.id,
  });
  const finished = await native.wait(
    (s) =>
      s.recorder?.phase === "finished" && s.recorder.recordingId === take.id,
    "joined native finalization",
    before,
  );
  assert.equal(
    finished.sessionOpen,
    true,
    "stopping a take must not retire the room owner",
  );
  await delay(80);
  assert.equal(
    native.previewEvents.at(-1)?.active ?? false,
    false,
    "source stop clears preview",
  );
  return finished.recorder.status.state;
}
async function inventory(directory, take) {
  const child = launch(archiveBinary, [join(directory, "archive")], true);
  let output = "";
  child.stdout.on("data", (b) => {
    output += b;
    if (output.length > 2 * 1024 * 1024) child.kill();
  });
  child.stdin.end(
    JSON.stringify({
      type: "report",
      recordingId: take.id,
      participantId: take.participantId,
    }) + "\n",
  );
  const [code] = await once(child, "close");
  assert.equal(code, 0, child.errors);
  const events = output
    .trim()
    .split(/\r?\n/)
    .map((line) => JSON.parse(line));
  const reports = events.filter((event) => event.event === "report");
  assert.equal(reports.length, 1);
  return reports[0].report;
}
function previewGray(luma) {
  const code = Math.round(((luma - 16) * 4096) / 219) / 4096;
  const linear =
    code < 0.081 ? code / 4.5 : ((code + 0.099) / 1.099) ** (1 / 0.45);
  const srgb =
    linear <= 0.0031308 ? 12.92 * linear : 1.055 * linear ** (1 / 2.4) - 0.055;
  return Math.round(255 * srgb);
}
async function verify(directory, take, complete, index) {
  const roster = JSON.parse(
    await readFile(
      join(directory, "archive", "local", take.id, "session.json"),
      "utf8",
    ),
  );
  assert.equal(roster.recordingId, take.id);
  assert.equal(roster.roomId, take.roomId);
  assert.deepEqual(
    roster.participants.map((p) => p.id),
    [take.participantId],
  );
  assert.equal(roster.participants[0].role, "host");
  assert.equal(roster.durationMs, undefined);
  const report = await inventory(directory, take);
  assert.equal(report.complete, complete);
  assert.equal(report.recording.roomId, take.roomId);
  assert.equal(report.recording.participantId, take.participantId);
  assert.equal(
    report.tracks.length,
    take.layout === "video"
      ? 1
      : ["audio-only", "all-fault"].includes(take.layout)
        ? 2
        : 3,
  );
  const mapping = report.tracks[0].clock;
  for (const t of report.tracks) assert.deepEqual(t.clock, mapping);
  const track = report.tracks.find((t) => t.kind === "video");
  const preview = take.previewEvents
    .slice(take.previewFrom, take.previewTo)
    .filter((p) => p.active && p.label === "Synthetic room gray NV12");
  const lastUs = report.segments
    .filter((s) => s.trackId === track?.trackId)
    .reduce((n, s) => Math.max(n, s.mediaStartUs + s.mediaDurationUs), 0);
  const previewFrames = preview.filter(
    (p) =>
      p.atUs <= lastUs &&
      p.atUs >=
        report.segments
          .filter((s) => s.trackId === track?.trackId)
          .reduce((n, s) => Math.min(n, s.mediaStartUs), Infinity),
  );
  if (track) {
    assert(
      previewFrames.length >= 3,
      "preview from actual paced source missing",
    );
    for (const p of previewFrames) {
      assert.equal(p.width, 320);
      assert.equal(p.height, 180);
      assert.equal(p.payloadBytes, 320 * 180 * 3);
      assert.equal(p.monochrome, false);
      const firstUs = report.segments
        .filter((s) => s.trackId === track.trackId)
        .reduce((n, s) => Math.min(n, s.mediaStartUs), Infinity);
      const sourceIndex = Math.round(((p.atUs - firstUs) * 30) / 1e6);
      const expected = previewGray(32 + 3 * (sourceIndex % 60));
      assert.deepEqual(
        p.pixel,
        [expected, expected, expected],
        "preview matches the actual original NV12 source frame",
      );
    }
    for (let i = 1; i < previewFrames.length; i++)
      assert(previewFrames[i].atUs - previewFrames[i - 1].atUs >= 33_333);
  } else assert.equal(previewFrames.length, 0);
  assert.equal(mapping.epoch, take.epoch);
  for (const t of report.tracks) assert.equal(t.localStartMs, 0);
  const completion = JSON.parse(
    await readFile(
      join(
        directory,
        "archive",
        "local",
        take.id,
        take.participantId,
        "completion.json",
      ),
      "utf8",
    ),
  );
  const fault = ["audio-fault", "all-fault"].includes(take.layout);
  const allFault = take.layout === "all-fault";
  const hasStop = complete || fault;
  assert.deepEqual(
    completion.sources.map((s) => s.state),
    report.tracks.map((t) =>
      fault
        ? allFault || (t.label.endsWith("1") && t.kind === "audio")
          ? "partial"
          : "saved"
        : complete
          ? "saved"
          : "partial",
    ),
  );
  assert.equal(completion.sources.length, report.tracks.length);
  if (hasStop) {
    assert(report.coverageVerified);
    if (complete) assert.deepEqual(report.issues, []);
    else assert(report.issues.length > 0);
    const times = wireTimes.get(take.id);
    assert(Number.isFinite(times?.startAt) && Number.isFinite(times?.stopAt));
    const local = (time) =>
      mapping.localMs +
      (time - mapping.localMs - mapping.offsetMs) / mapping.drift;
    assert(Math.abs(completion.timing.startMs - local(times.startAt)) < 1e-6);
    assert(Math.abs(completion.timing.stopMs - local(times.stopAt)) < 1e-6);
  } else {
    assert(report.issues.length > 0);
    assert.equal(completion.timing, undefined);
  }
  let frames = 0,
    lastEnd = null,
    firstUs = null;
  const videoSegments = report.segments
    .filter((s) => s.trackId === track?.trackId)
    .sort((a, b) => a.sequence - b.sequence);
  const totalFrames = videoSegments.reduce(
    (sum, segment) => sum + segment.frameCount,
    0,
  );
  for (const [sequence, segment] of videoSegments.entries()) {
    assert.equal(segment.sequence, sequence);
    assert.equal(segment.clockMappingId, track.clock.id);
    assert.equal(segment.firstFrameIsKey, true);
    assert.equal(basename(segment.fileName), segment.fileName);
    if (lastEnd !== null) assert.equal(segment.mediaStartUs, lastEnd);
    else firstUs = segment.mediaStartUs;
    lastEnd = segment.mediaStartUs + segment.mediaDurationUs;
    const bytes = await readFile(
      join(
        directory,
        "archive",
        "local",
        take.id,
        take.participantId,
        "tracks",
        track.trackId,
        track.epochId,
        segment.fileName,
      ),
    );
    assert.equal(bytes.length, segment.byteLength);
    assert.equal(digest(bytes), segment.sha256);
    const path = `/clip-${index}-${sequence}.mp4`;
    media.set(path, bytes);
    const decoded = await browser.act(`
      const m=await import('/mediabunny.mjs');const bytes=new Uint8Array(await(await fetch(${JSON.stringify(path)})).arrayBuffer());
      const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});
      try{const track=await input.getPrimaryVideoTrack();const canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d',{willReadFrequently:true}),frames=[];
        for await(const sample of new m.VideoSampleSink(track).samples()){sample.draw(ctx,0,0);frames.push({time:Math.round(sample.timestamp*1e6),duration:Math.round(sample.duration*1e6),width:sample.displayWidth,height:sample.displayHeight,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});sample.close();}
        return{codec:track.codec,frames};}finally{input.dispose();}
    `);
    assert.equal(decoded.codec, "avc");
    assert.equal(decoded.frames.length, segment.frameCount);
    let time = 0;
    for (const frame of decoded.frames) {
      assert.equal(frame.time, time);
      // Lookahead uses the next source timestamp; only the final frame has the
      // declared nominal period because there is no future sample after stop.
      const duration =
        frames === totalFrames - 1 ? 33333 : [33333, 33333, 33334][frames % 3];
      assert.equal(frame.duration, duration);
      assert.equal(frame.width, 320);
      assert.equal(frame.height, 180);
      const luma = Math.round(((32 + 3 * (frames % 60) - 16) * 255) / 219);
      for (const channel of frame.pixel.slice(0, 3))
        assert(
          Math.abs(channel - luma) <= 12,
          `Decoded gray ${channel} vs ${luma} at ${frames}`,
        );
      assert.equal(frame.pixel[3], 255);
      time += duration;
      frames++;
    }
    assert.equal(time, segment.mediaDurationUs);
  }
  if (track) assert(frames >= 30, "synthetic capture prefix missing");
  if (hasStop && track) {
    assert(Math.abs(firstUs / 1000 - completion.timing.startMs) < 0.002);
    assert(lastEnd / 1000 >= completion.timing.stopMs - 250);
  }
  let audioSampleFrames = 0,
    audioValues = 0,
    audioSegments = 0;
  for (const audio of report.tracks.filter((t) => t.kind === "audio")) {
    const stereo = audio.label.endsWith("1"),
      rate = stereo ? 44100 : 48000,
      channels = stereo ? 2 : 1;
    assert.equal(audio.sampleRate, rate);
    assert.equal(audio.channels, channels);
    const segments = report.segments
      .filter((s) => s.trackId === audio.trackId)
      .sort((a, b) => a.sequence - b.sequence);
    assert(segments.length > 0);
    let offset = 0,
      first = segments[0].sampleStart;
    if (hasStop)
      assert.equal(first, Math.ceil((completion.timing.startMs * rate) / 1000));
    if (track) assert(Math.abs((first * 1000) / rate - firstUs / 1000) < 0.05);
    for (const [sequence, segment] of segments.entries()) {
      assert.equal(segment.sequence, sequence);
      assert.equal(segment.clockMappingId, mapping.id);
      assert.equal(segment.sampleStart, first + offset);
      assert(segment.sampleCount <= rate * 2);
      assert.equal(
        segment.mediaStartUs,
        Math.round((segment.sampleStart * 1e6) / rate),
      );
      assert.equal(
        segment.mediaDurationUs,
        Math.round((segment.sampleCount * 1e6) / rate),
      );
      assert.equal(basename(segment.fileName), segment.fileName);
      const bytes = await readFile(
        join(
          directory,
          "archive",
          "local",
          take.id,
          take.participantId,
          "tracks",
          audio.trackId,
          audio.epochId,
          segment.fileName,
        ),
      );
      assert.equal(bytes.length, segment.byteLength);
      assert.equal(digest(bytes), segment.sha256);
      const pcm = wav(bytes, rate, channels);
      assert.equal(pcm.length, segment.sampleCount * channels * 4);
      for (let n = 0; n < segment.sampleCount; n++) {
        const expected = ((offset + n) % 257) / 256 - 0.5;
        assert.equal(pcm.readFloatLE(n * channels * 4), expected);
        if (stereo)
          assert.equal(pcm.readFloatLE((n * 2 + 1) * 4), -expected * 0.5);
      }
      offset += segment.sampleCount;
      audioSampleFrames += segment.sampleCount;
      audioValues += segment.sampleCount * channels;
      audioSegments++;
    }
    if (fault && (stereo || allFault)) {
      assert.equal(offset, rate);
      assert(completion.sources.find((s) => s.trackId === audio.trackId).error);
    } else if (hasStop) {
      assert(
        ((first + offset) * 1000) / rate >= completion.timing.stopMs - 250,
      );
    }
  }
  return {
    case: take.case,
    rosterReopened: true,
    expectedParticipants: roster.participants.length,
    complete,
    frames,
    tracks: report.tracks.length,
    audioSampleFrames,
    audioValues,
    audioSegments,
    segments: report.segments.length,
    epochPreserved: true,
    hashesVerified: report.segments.length,
    joined: true,
    previewFrames: previewFrames.length,
    reportReopened: true,
    coordinatorWindowVerified: hasStop,
    retainedAfterStopMs:
      hasStop && track
        ? Math.max(0, lastEnd / 1000 - completion.timing.stopMs)
        : null,
  };
}

function wav(bytes, rate, channels) {
  assert.equal(bytes.toString("ascii", 0, 4), "RIFF");
  assert.equal(bytes.readUInt32LE(4) + 8, bytes.length);
  assert.equal(bytes.toString("ascii", 8, 12), "WAVE");
  let fmt,
    data,
    fact,
    at = 12;
  while (at + 8 <= bytes.length) {
    const name = bytes.toString("ascii", at, at + 4),
      size = bytes.readUInt32LE(at + 4);
    assert(at + 8 + size <= bytes.length);
    const value = bytes.subarray(at + 8, at + 8 + size);
    if (name === "fmt ") {
      assert.equal(fmt, undefined);
      fmt = value;
    } else if (name === "data") {
      assert.equal(data, undefined);
      data = value;
    } else if (name === "fact") {
      assert.equal(fact, undefined);
      fact = value;
    }
    at += 8 + size + (size % 2);
  }
  assert.equal(at, bytes.length);
  assert(fmt && data && fact);
  assert.equal(fmt.readUInt16LE(0), 3);
  assert.equal(fmt.readUInt16LE(2), channels);
  assert.equal(fmt.readUInt32LE(4), rate);
  assert.equal(fmt.readUInt16LE(12), channels * 4);
  assert.equal(fmt.readUInt16LE(14), 32);
  assert.equal(fact.readUInt32LE(0), data.length / (channels * 4));
  return data;
}

async function restartActiveRecording() {
  let host = new Native(join(root, "host"), "mixed", "create", true);
  native = host;
  const active = await host.wait(ready, "host clock and archive ready");
  const saved = JSON.parse(
    await readFile(
      join(host.directory, "profile", "rooms", `${active.active.key}.json`),
      "utf8",
    ),
  );
  const link = new URL("/join", origin);
  link.hash = new URLSearchParams({
    room: active.active.room_id,
    invite: saved.credentials.inviteToken,
  }).toString();
  let guest = new Native(join(root, "guest"), "mixed", "manual", true);
  await guest.wait(
    (s) => s.archive.available && !s.busy,
    "guest archive opened",
  );
  guest.send({ type: "join", link: link.href });
  await host.wait(
    (s) =>
      ready(s) &&
      s.participants.length === 2 &&
      s.participants.every((p) => p.ready),
    "both capture peers ready",
  );
  const take = await begin();
  const durable = (s) =>
    s.recorder.phase === "recording" &&
    s.recorder.recordingId === take.id &&
    s.recorder.status?.sources.length === 3 &&
    s.recorder.status.sources.every((source) => source.segments > 0);
  const earlier = new Map();
  let starts;
  const captures = [];
  for (const role of ["guest", "host"]) {
    const old = role === "host" ? host : guest;
    const other = role === "host" ? guest : host;
    const before = await old.wait(
      durable,
      `${role} has durable synthetic segments`,
    );
    await other.wait(durable, "counterpart has durable synthetic segments");
    starts ??= recordMessages.start;
    await stop(old.child);
    const owner = { id: take.id, participantId: before.participantId };
    const interrupted = await inventory(old.directory, owner);
    assert.equal(interrupted.complete, false);
    assert.equal(interrupted.tracks.length, 3);
    assert(
      interrupted.tracks.every((track) =>
        interrupted.segments.some(
          (segment) => segment.trackId === track.trackId,
        ),
      ),
    );
    earlier.set(role, interrupted);

    const reopened = new Native(old.directory, old.layout, "reopen", true);
    if (role === "host") {
      host = reopened;
      native = host;
    } else guest = reopened;
    await reopened.wait(
      (s) => s.archive.available && !s.busy,
      "existing archive reopened",
    );
    reopened.send({ type: "resume", key: before.active.key });
    const candidate = await reopened.wait(
      (s) => ready(s) && s.resumableTake === take.id,
      `${role} sees the same resumable take`,
    );
    assert.equal(candidate.participantId, owner.participantId);
    assert.equal(candidate.recorder.phase, "idle");
    assert.equal(candidate.roomTake.id, take.id);
    assert.equal(candidate.roomTake.startAt, before.roomTake.startAt);
    assert.equal(candidate.serverEpoch, before.serverEpoch);
    await other.wait(
      durable,
      "counterpart stays recording through process exit",
    );

    const serial = reopened.send({
      type: "resumeRecording",
      recordingId: take.id,
    });
    const resumed = await reopened.wait(
      durable,
      `${role} commits fresh originals after explicit continuation`,
      serial,
    );
    const oldIds = new Set(interrupted.recording.trackIds);
    assert(
      resumed.recorder.status.sources.every(
        (source) => !oldIds.has(source.trackId),
      ),
    );
    captures.push({
      role,
      owner,
      fresh: resumed.recorder.status.sources.map((s) => s.trackId),
    });
    assert.equal(
      recordMessages.start,
      starts,
      "continuation uses the current take without a new group start",
    );
  }

  assert.equal(await finish(take), "partial");
  await guest.wait(
    (s) =>
      s.recorder.phase === "finished" &&
      s.recorder.recordingId === take.id &&
      s.recorder.status?.state === "partial",
    "guest finishes the same take",
  );
  await guest.wait(
    (s) => s.links.some((link) => link.archiveDone),
    "host acknowledged the guest's complete transfer",
  );
  await guest.close();
  await host.close();
  for (const { role, owner, fresh } of captures) {
    const previous = earlier.get(role);
    const report = await inventory(host.directory, owner);
    assert.equal(report.complete, false);
    assert.equal(report.coverageVerified, false);
    assert.equal(report.tracks.length, 6);
    assert(report.issues.some((issue) => issue.includes("Programmneustart")));
    for (const old of previous.segments) {
      assert(
        report.segments.some(
          (segment) =>
            segment.trackId === old.trackId &&
            segment.epochId === old.epochId &&
            segment.sequence === old.sequence &&
            segment.sha256 === old.sha256,
        ),
      );
    }
    for (const track of fresh)
      assert(report.segments.some((segment) => segment.trackId === track));
    cases.push({
      role,
      take: take.id,
      before: previous.segments.length,
      after: report.segments.length,
      partial: true,
    });
  }
}

async function cameraFailureBeforeStart() {
  for (const layout of ["camera-open-fault", "prestart-camera-fault"]) {
    native = new Native(join(root, layout), layout);
    const starts = recordMessages.start;
    const take = await begin(
      layout === "prestart-camera-fault"
        ? async (before) => {
            holdReady = true;
            const prepared = await native.wait(
              (s) => s.recorder.phase === "prepared" && releaseReady,
              "native camera and microphones prepared while the coordinator waits",
              before,
            );
            const after = native.send({ type: "endPreparedCamera" });
            await native.wait(
              (s) =>
                s.recorder.recordingId === prepared.recorder.recordingId &&
                s.recorder.phase === "prepared" &&
                s.recorder.sourceReady &&
                s.recorder.reason.includes("Synthetic room gray NV12"),
              "camera ends and the prepared microphones stay eligible",
              after,
            );
            assert.equal(recordMessages.start, starts);
            releaseReady();
            releaseReady = undefined;
          }
        : undefined,
    );
    const recording = await native.wait(
      (s) =>
        s.recorder.recordingId === take.id &&
        s.recorder.status?.sources.some(
          (source) =>
            source.kind === "video" &&
            source.state === "failed" &&
            source.error,
        ) &&
        s.recorder.status.sources.filter(
          (source) => source.kind === "audio" && source.segments > 0,
        ).length === 2,
      "both microphones save originals while the camera failure is reported",
    );
    assert.equal(recording.recorder.phase, "recording");
    assert.equal(recordMessages.start, starts + 1);
    assert.equal(await finish(take), "partial");
    const summary = native.latest.recorder.status.sources;
    assert.equal(
      summary.filter((s) => s.kind === "audio" && s.state === "saved").length,
      2,
    );
    assert.equal(
      summary.filter((s) => s.kind === "video" && s.state === "failed").length,
      1,
    );
    await native.close();
    const report = await inventory(take.directory, take);
    assert.equal(report.complete, false);
    const video = report.tracks.find((track) => track.kind === "video");
    const recordings = report.tracks.filter((track) => track.kind === "audio");
    assert.equal(recordings.length, 2);
    assert(video);
    assert(
      !report.segments.some((segment) => segment.trackId === video.trackId),
    );
    for (const audio of recordings) {
      assert(
        report.segments.some((segment) => segment.trackId === audio.trackId),
      );
    }
    cases.push({
      case: layout,
      take: take.id,
      microphoneTracks: recordings.length,
      verifiedSegments: report.segments.length,
      partial: true,
    });
  }
}

async function microphoneFailureBeforeFormat() {
  for (const [layout, error, audioSurvives] of [
    ["mic-open-fault", "Mikrofoneingang nicht verfügbar", true],
    [
      "mic-format-fault",
      "Mikrofonformat oder Audiopaket nicht unterstützt",
      true,
    ],
    ["mic-release-fault", "fixture microphone disposal", false],
  ]) {
    native = new Native(join(root, layout), layout);
    const starts = recordMessages.start;
    const take = await begin();
    const kinds = audioSurvives ? ["audio", "video"] : ["video"];
    const recording = await native.wait(
      (s) =>
        s.recorder.recordingId === take.id &&
        s.recorder.phase === "recording" &&
        s.recorder.status.sources.length === kinds.length &&
        s.recorder.status.sources.every((source) => source.segments > 0),
      "sources with a prepared format save originals after the microphone fails",
    );
    assert.match(recording.recorder.reason, /Synthetic microphone 1/);
    assert(recording.recorder.reason.includes(error));
    assert.equal(recordMessages.start, starts + 1);
    assert.equal(await finish(take), "partial");
    const sources = native.latest.recorder.status.sources;
    assert.deepEqual(sources.map((source) => source.kind).sort(), kinds);
    assert(sources.every((source) => source.state === "saved"));
    await native.close();

    const report = await inventory(take.directory, take);
    assert.equal(report.complete, false);
    assert.deepEqual(report.tracks.map((track) => track.kind).sort(), kinds);
    assert(
      !report.tracks.some((track) => track.label === "Synthetic microphone 1"),
    );
    for (const track of report.tracks) {
      assert(
        report.segments.some((segment) => segment.trackId === track.trackId),
      );
    }
    const completion = JSON.parse(
      await readFile(
        join(
          take.directory,
          "archive",
          "local",
          take.id,
          take.participantId,
          "completion.json",
        ),
        "utf8",
      ),
    );
    assert(
      completion.issues.some(
        (issue) =>
          issue.startsWith("Synthetic microphone 1") && issue.includes(error),
      ),
    );
    if (!audioSurvives) {
      assert(
        completion.issues.some(
          (issue) =>
            issue.startsWith("Synthetic microphone 2") && issue.includes(error),
        ),
      );
    }
    cases.push({
      case: layout,
      take: take.id,
      kinds,
      verifiedSegments: report.segments.length,
      issues: completion.issues,
      partial: true,
    });
  }

  const layout = "mic-only-early-fault";
  native = new Native(join(root, layout), layout);
  await native.wait(ready, "native source/clock readiness");
  const starts = recordMessages.start;
  const before = native.send({ type: "prepare", commandId: randomUUID() });
  const failed = await native.wait(
    (s) =>
      s.recorder?.phase === "finished" && s.recorder.status?.state === "failed",
    "take without a surviving microphone fails before start",
    before,
  );
  assert.equal(recordMessages.start, starts);
  assert.deepEqual(failed.recorder.status.sources, []);
  assert.match(failed.recorder.reason, /Synthetic microphone 1/);
  assert.match(failed.recorder.reason, /Synthetic microphone 2/);
  await assert.rejects(
    readdir(
      join(native.directory, "archive", "local", failed.recorder.recordingId),
    ),
    { code: "ENOENT" },
  );
  cases.push({
    case: layout,
    take: failed.recorder.recordingId,
    started: false,
  });
}

async function standardRecordingCases() {
  native = new Native(join(root, "native"));
  await native.wait(ready, "initial real-clock native readiness");
  const first = await begin();
  first.case = "real coordinator prepare/start/stop";
  native.send({ type: "prepare", commandId: first.commandId }); // Coordinator command deduplication.
  native.send({ type: "chat", text: "synthetic recorder chat" });
  await native.wait(
    (s) => s.chat.some((c) => c.text === "synthetic recorder chat"),
    "chat remains responsive during capture",
  );
  await delay(1900);
  native.send({ type: "preview", enabled: false });
  await delay(300);
  assert.equal(native.previewEvents.at(-1)?.enabled, false);
  assert.equal(native.previewEvents.at(-1)?.active, false);
  const pausedFrames = native.previewEvents.filter((p) => p.active).length;
  await delay(300);
  assert.equal(
    native.previewEvents.filter((p) => p.active).length,
    pausedFrames,
  );
  native.send({ type: "preview", enabled: true });
  await delay(1000);
  assert.equal(await finish(first), "saved");
  takes.push(first);
  await native.wait(ready, "ready after first take");
  native.send({ type: "reconnect" });
  await native.wait(
    (s) => ready(s) && s.recorder.phase === "idle",
    "completed take is not restarted on explicit resume",
  );
  assert.equal(
    (await readdir(join(native.directory, "archive", "local"))).length,
    1,
  );

  const retry = await begin();
  retry.case = "same-epoch socket retry keeps one worker/take";
  await delay(1800);
  const priorConnections = connections;
  dropSockets();
  await native.wait((s) => !s.connected, "offline during socket retry");
  await native.wait(
    (s) =>
      s.connected &&
      s.serverEpoch === retry.epoch &&
      s.recorder.recordingId === retry.id &&
      s.recorder.phase === "recording",
    "same take after socket retry",
  );
  assert(connections > priorConnections);
  await delay(1500);
  assert.equal(await finish(retry), "saved");
  takes.push(retry);
  await native.wait(ready, "ready after socket retry take");

  const lost = await begin();
  lost.case = "lost stop reconciled from authenticated welcome";
  await delay(3200);
  dropStop = true;
  native.send({ type: "stop", commandId: randomUUID(), recordingId: lost.id });
  await delay(400);
  assert(stoppedMessages > 0);
  dropStop = false;
  dropSockets();
  await native.wait(
    (s) =>
      s.recorder.recordingId === lost.id && s.recorder.phase === "finished",
    "reconciled stop after reconnect",
  );
  assert.equal(native.latest.recorder.status.state, "saved");
  takes.push(lost);
  await native.wait(ready, "ready after lost stop take");

  const epoch = await begin();
  epoch.case =
    "coordinator epoch replacement preserves partial old-clock media";
  await delay(2200);
  await stop(coordinator);
  coordinator = launch(serverBinary, [], false, environment);
  await serverReady();
  await native.wait(
    (s) =>
      s.connected &&
      s.serverEpoch !== epoch.epoch &&
      s.recorder.recordingId === epoch.id &&
      s.recorder.phase === "finished",
    "epoch change retires old take",
  );
  assert.equal(native.latest.recorder.status.state, "partial");
  takes.push(epoch);
  await native.wait(ready, "fresh clock and source after epoch replacement");

  const switched = await begin();
  switched.case = "room switch waits for old recorder before new identity";
  await delay(2200);
  native.send({ type: "create" });
  await native.wait(
    (s) => ready(s) && s.active.room_id !== switched.roomId,
    "new room after joined retirement",
  );
  takes.push(switched);
  const shutdown = await begin();
  shutdown.case = "graceful session shutdown joins active media owner";
  await delay(2200);
  await native.close();
  takes.push(shutdown);

  const local = await readdir(join(native.directory, "archive", "local"));
  assert.equal(local.length, takes.length, "no duplicate take directories");
  native = new Native(join(root, "audio-only"), "audio-only");
  const audioOnly = await begin();
  audioOnly.case =
    "audio-only room prepares negotiated formats and joins both WAV sources";
  await delay(3400);
  assert.equal(await finish(audioOnly), "saved");
  await native.close();
  takes.push(audioOnly);
  native = new Native(join(root, "audio-fault"), "audio-fault");
  const faulty = await begin();
  faulty.case =
    "one audio counter fault retains healthy video/audio until shared stop";
  await native.wait(
    (s) =>
      s.recorder.phase === "recording" &&
      s.recorder.status.sources.some(
        (t) =>
          t.label.endsWith("1") &&
          t.kind === "audio" &&
          ["partial", "failed"].includes(t.state),
      ) &&
      s.recorder.status.sources.some(
        (t) =>
          t.label.endsWith("2") &&
          t.kind === "audio" &&
          t.state === "recording" &&
          t.segments > 0,
      ),
    "per-track audio fault leaves room recording",
  );
  await delay(1800);
  assert.equal(await finish(faulty), "partial");
  assert.deepEqual(
    native.latest.recorder.status.sources.map((s) => s.state),
    ["saved", "partial", "saved"],
  );
  await native.close();
  takes.push(faulty);
  native = new Native(join(root, "all-fault"), "all-fault");
  const allFailed = await begin();
  allFailed.case = "all audio sources failed: host still stops the shared take";
  await native.wait(
    (s) =>
      s.recorder.phase === "recording" &&
      !s.recorder.sourceReady &&
      s.recorder.status.sources.length === 2 &&
      s.recorder.status.sources.every((t) =>
        ["partial", "failed"].includes(t.state),
      ),
    "all source failures keep the host stop command available",
  );
  assert.equal(native.latest.roomTake.phase, "recording");
  await delay(400);
  assert.equal(await finish(allFailed), "partial");
  assert.deepEqual(
    native.latest.recorder.status.sources.map((s) => s.state),
    ["partial", "partial"],
  );
  await native.close();
  takes.push(allFailed);
  native = new Native(join(root, "prepare-held"), "prepare-held");
  await native.wait(ready, "held source initial readiness");
  const startsBefore = recordMessages.start;
  native.send({ type: "prepare", commandId: randomUUID() });
  await native.wait(
    (s) => s.recorder.phase === "preparing",
    "held source preparation",
  );
  await delay(300);
  assert.equal(native.latest.recorder.phase, "preparing");
  assert.equal(recordMessages.start, startsBefore);
  await native.close();
  const heldLocal = await readdir(
    join(native.directory, "archive", "local"),
  ).catch((e) => {
    if (e.code === "ENOENT") return [];
    throw e;
  });
  assert.equal(
    heldLocal.length,
    0,
    "unconfirmed preparation leaves the original archive empty",
  );
  await browser.start();
  await browser.open(`${origin}/decoder`);
  for (const [index, take] of takes.entries())
    cases.push(
      await verify(
        take.directory,
        take,
        index < 3 || take.layout === "audio-only",
        index,
      ),
    );
  cases.push({
    case: "shutdown while an audio source is still preparing leaves the original archive empty",
    archivedTakes: 0,
    joined: true,
    tracks: 0,
    frames: 0,
    audioSampleFrames: 0,
    audioValues: 0,
    segments: 0,
  });
  assert.deepEqual(browser.failures, []);
}

try {
  coordinator = launch(serverBinary, [], false, environment);
  await serverReady();
  if (process.argv[2] === "active-restart") await restartActiveRecording();
  else if (process.argv[2] === "prestart-source-fault")
    await cameraFailureBeforeStart();
  else if (process.argv[2] === "early-microphone-fault")
    await microphoneFailureBeforeFormat();
  else await standardRecordingCases();
} finally {
  let shutdownError;
  try {
    await native?.close();
  } catch (error) {
    shutdownError = error;
    await stop(native?.child);
  }
  dropSockets();
  const cleanup = await Promise.allSettled([
    browser.stop(),
    stop(coordinator),
    ...[...children].map(stop),
    new Promise((r) => sockets.close(r)),
    (async () => {
      proxy.closeAllConnections();
      await new Promise((r) => proxy.close(r));
    })(),
  ]);
  for (const result of cleanup)
    if (result.status === "rejected") throw result.reason;
  if (shutdownError) throw shutdownError;
}
assert.equal(children.size, 0);
assert.equal(proxy.listening, false);
assert.equal(pairs.size, 0);
console.log(
  JSON.stringify(
    {
      root,
      browser: browser.version,
      cases,
      recordMessages,
      connections,
      stoppedMessages,
      unhandled: browser.failures.length,
      remainingOwnedChildren: children.size,
      devicesOpened: false,
      clockRepliesSynthetic: false,
      nativeSource:
        "paced synthetic NV12 320x180 + F32 44.1 kHz stereo/PCM24 48 kHz mono; synthetic device counters/QPC, actual coordinator clock; no writer-capacity wait, sensor or physical timing proof",
      browserStopped: true,
      proxyStopped: true,
    },
    null,
    2,
  ),
);
