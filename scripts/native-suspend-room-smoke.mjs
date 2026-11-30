// Actual coordinator HTTP/WSS -> native room actor -> Windows MFT originals.
// Paced synthetic video + two audio sources, through the production room adapter.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readFile, readdir, stat, writeFile } from "node:fs/promises";
import { createServer, request as httpRequest } from "node:http";
import { createServer as netServer } from "node:net";
import { basename, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { WebSocket, WebSocketServer } from "ws";
import { TestBrowser } from "./browser-test-driver.mjs";

assert.equal(process.platform, "win32");
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/suspend-room-"));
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
      if(!binary){const message=JSON.parse(data.toString());if(message.type==="record.status")finalStatuses.push({connection:connections,status:message.status});}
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
  constructor(directory, layout = "mixed") {
    this.directory = directory;
    this.layout = layout;
    this.child = launch(binary, [directory, origin, layout], true);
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
      `${label}: ${JSON.stringify({ connected: this.latest?.connected, phase: this.latest?.recorder?.phase, recording: this.latest?.recorder?.status?.state, error: this.latest?.error, archiveError: this.latest?.archive?.error })}`,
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
async function begin() {
  await native.wait(ready, "native source/clock readiness");
  if (native.lastTake) native.lastTake.previewTo = native.previewEvents.length;
  const commandId = randomUUID(),
    before = native.send({ type: "prepare", commandId });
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
      const y = 32 + 3 * (sourceIndex % 60),
        expected = Math.max(0, Math.min(255, (298 * (y - 16) + 128) >> 8));
      assert.deepEqual(
        p.pixel,
        [expected, expected, expected],
        "preview matches the actual original NV12 source frame",
      );
    }
    for (let i = 1; i < previewFrames.length; i++)
      assert(previewFrames[i].atUs - previewFrames[i - 1].atUs >= 200_000);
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
        assert(Math.abs(channel - luma) <= 12);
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

const lifecycleCases=[],finalStatuses=[];
let progress='startup';
async function fingerprints(directory){
 const out=[];
 async function walk(path,prefix=''){
  for(const e of await readdir(path,{withFileTypes:true}).catch(e=>{if(e.code==='ENOENT')return[];throw e;})){
   const child=join(path,e.name),name=prefix+e.name;
   if(e.isDirectory())await walk(child,name+'/');
   else if(!e.name.endsWith('.lock')){const b=await readFile(child),s=await stat(child);out.push({path:name,bytes:b.length,sha256:digest(b),mtimeMs:s.mtimeMs});}
  }
 }await walk(directory);return out.sort((a,b)=>a.path.localeCompare(b.path));
}
async function closedBySystem(generation,after){
 const value=await native.wait(s=>s.lifecycle?.generation===generation&&s.lifecycle.reopenRequired&&!s.sessionOpen&&!s.busy,'joined system interruption',after);
 assert(!value.connected);assert(value.status.includes('Systemunterbrechung'));
 if(native.lastTake){native.lastTake.previewTo=native.previewEvents.length;native.lastTake=null;}
 assert.equal(native.previewEvents.at(-1)?.active??false,false);
 return value;
}
async function reopen(key,generation,identity){
 let serial=native.send({type:'resume',key});
 await native.wait(s=>!s.sessionOpen&&s.error.includes('Systemunterbrechung'),'unconfirmed stale request refused',serial);
 serial=native.send({type:'resumeAfterInterruption',generation:generation-1,key});
 await native.wait(s=>!s.sessionOpen&&s.error.includes('Systemunterbrechung'),'old generation refused',serial);
 serial=native.send({type:'resumeAfterInterruption',generation,key});
 const s=await native.wait(s=>s.connected&&!s.lifecycle.reopenRequired&&s.active?.key===key,'explicit same-identity reopen',serial);
 assert.equal(s.participantId,identity);assert.equal(s.lifecycle.generation,generation);
 return s;
}
try{
 coordinator=launch(serverBinary,[],false,environment);await serverReady();
 for(const kind of ['idle-preview','preparing','recording','quick-audio','saved-repeated']){
  const layout=kind==='preparing'?'prepare-held':kind==='quick-audio'?'audio-only':'mixed';
  native=new Native(join(root,kind),layout);const initial=await native.wait(ready,'initial lifecycle readiness');
  progress=kind;
  const key=initial.active.key,identity=initial.participantId;
  let take,complete=false,heldId;
  if(kind==='idle-preview'){
   native.send({type:'idlePreview',enabled:true});
   for(let n=0;n<250&&!native.previewEvents.at(-1)?.active;n++)await delay(20);
   assert(native.previewEvents.at(-1)?.active);
  }else if(kind==='preparing'){
   const starts=recordMessages.start,serial=native.send({type:'prepare',commandId:randomUUID()});
   const s=await native.wait(s=>s.recorder?.phase==='preparing','held preparation',serial);
   heldId=s.recorder.recordingId;assert(heldId);assert.equal(recordMessages.start,starts);
  }else{
   // record.start announces a start scheduled 1000 ms in the future. Retain
   // more than one real second of source frames before asserting a 30-frame prefix.
   take=await begin();take.case=kind;await delay(2600);
   if(kind==='saved-repeated'){assert.equal(await finish(take),'saved');complete=true;}
  }
  const serial=native.send({type:'systemSuspend'});
  if(kind==='quick-audio')native.send({type:'systemResume'});
  const interrupted=await closedBySystem(1,serial);
  if(kind!=='quick-audio'){
   assert(interrupted.lifecycle.suspended);
   const blocked=native.send({type:'resumeAfterInterruption',generation:1,key});
   await native.wait(s=>!s.sessionOpen&&s.error.includes('Rückkehr'),'open while suspended refused',blocked);
   native.send({type:'systemResume'});
   await native.wait(s=>!s.lifecycle.suspended&&s.lifecycle.reopenRequired,'awake remains closed');
  }else assert(!interrupted.lifecycle.suspended);
  let generation=1;
  if(kind==='saved-repeated'){
   native.send({type:'systemSuspend'});native.send({type:'systemResume'});
   await closedBySystem(2,-1);generation=2;
  }
  const participant=take?join(native.directory,'archive','local',take.id,take.participantId):null;
  const savedFiles=participant?await fingerprints(participant):[];
  if(take){assert(savedFiles.length>0);assert.equal(interrupted.recorder.status.state,complete?'saved':'partial');takes.push(take);}
  const startCount=recordMessages.start;
  const statusBefore=finalStatuses.length;
  await reopen(key,generation,identity);await delay(250);
  assert.equal(recordMessages.start,startCount,'reopening must never start another take');
  if(participant)assert.deepEqual(await fingerprints(participant),savedFiles,'old participant bytes, sizes and file times retained');
  if(take){
   const expected=complete?'saved':'partial';
   await native.wait(s=>s.participants.find(p=>p.id===identity)?.recording?.state===expected&&finalStatuses.slice(statusBefore).some(v=>v.status.recordingId===take.id&&v.status.state===expected),'coordinator acknowledges actual predecessor completion');
  }
  if(kind==='recording'){
   await native.wait(ready,'ready for distinct new take');
   const fresh=await begin();fresh.case='explicit fresh take after interruption';assert.notEqual(fresh.id,take.id);
   await delay(2600);assert.equal(await finish(fresh),'saved');takes.push(fresh);
  }
  await native.close();
  if(participant)assert.deepEqual(await fingerprints(participant),savedFiles,'old files retained after final room shutdown');
  let rosterOnly=false;
  if(kind==='preparing'){
   const local=await readdir(join(native.directory,'archive','local'));
   assert.deepEqual(local,[heldId]);
   const entries=await readdir(join(native.directory,'archive','local',heldId));
   assert(entries.every(n=>['session.json','session-roster.lock'].includes(n)));
   const roster=JSON.parse(await readFile(join(native.directory,'archive','local',heldId,'session.json'),'utf8'));
   assert.equal(roster.participants[0].id,identity);rosterOnly=true;
  }
  if(kind==='idle-preview')assert.deepEqual(await readdir(join(native.directory,'archive','local')).catch(e=>{if(e.code==='ENOENT')return[];throw e;}),[]);
  lifecycleCases.push({case:kind,layout,generation,identityPreserved:true,explicitReopen:true,oldGenerationRejected:true,automaticTakeStarts:0,actualRoomJoin:true,clearedPreview:true,originalFilesRetained:savedFiles.length,rosterOnly,takeId:take?.id??null,complete,coordinatorFinalStatusReconciled:!!take,syntheticSystemSignal:true});
 }
 await browser.start();await browser.open(`${origin}/decoder`);
 for(const [index,take]of takes.entries())cases.push(await verify(take.directory,take,take.case==='saved-repeated'||take.case==='explicit fresh take after interruption',index));
 assert.deepEqual(browser.failures,[]);
}catch(error){
 await writeFile(join(root,'failure.json'),JSON.stringify({progress,lifecycleCases,lastNativeState:native?.latest,finalStatuses,recordMessages,error:String(error)},null,2)+'\n');throw error;
}finally{
 let shutdownError;try{await native?.close();}catch(error){shutdownError=error;await stop(native?.child);}
 dropSockets();const cleanup=await Promise.allSettled([browser.stop(),stop(coordinator),...[...children].map(stop),new Promise(r=>sockets.close(r)),(async()=>{proxy.closeAllConnections();await new Promise(r=>proxy.close(r));})()]);
 for(const result of cleanup)if(result.status==='rejected')throw result.reason;
 if(shutdownError)throw shutdownError;
}
assert.equal(children.size,0);assert.equal(proxy.listening,false);assert.equal(pairs.size,0);
const result={root,browser:browser.version,lifecycleCases,cases,recordMessages,finalStatuses,connections,unhandled:browser.failures.length,remainingOwnedChildren:children.size,devicesOpened:false,nativeAudioEndpointsOpened:false,browserStopped:true,proxyStopped:true,actualSystemSleepRequested:false};
await writeFile(join(root,'result.json'),JSON.stringify(result,null,2)+'\n');console.log(JSON.stringify(result,null,2));
