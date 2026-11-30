// Actual Vue H.264 camera -> normal native actor/Microsoft decoder/bounded RGB hub.
// --av adds a paced in-memory audio sink. No physical endpoint or archive.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, createHmac, randomBytes } from "node:crypto";
import { mkdir, mkdtemp, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";
const writtenReady = (m) =>
  m.playback?.written?.some(
    (w) =>
      w.hasTime &&
      w.frames === 960 &&
      w.acceptedAgeMs <= 200 &&
      w.sourceSamples >= 958 &&
      w.sourceSamples <= 960 &&
      Math.abs(w.durationUs - (w.sourceSamples / 48000) * 1e6) <= 25,
  );
assert.equal(process.platform, "win32");
const headReady = (m) => {
  const h = m.playback?.head;
  return (
    h?.queued > 0 &&
    h.queued <= 9600 &&
    h.ageMs <= 100 &&
    h.uncertaintyUs <= 10000 &&
    h.sources.length === 1 &&
    h.sources.every(
      (p) =>
        p.hasTime &&
        p.inputAgeMs <= 400 &&
        Number.isFinite(p.writtenAheadUs) &&
        p.writtenAheadUs >= 20000 &&
        p.writtenAheadUs <= 200000,
    )
  );
};
const deviceReady = (m) => {
  const d = m.playback?.head?.device;
  return (
    d?.continuous &&
    d.ageMs <= 100 &&
    d.uncertaintyUs <= 10000 &&
    Math.abs(d.lagFrames - 480) < 0.001 &&
    d.sources.length === 1 &&
    d.sources.every(
      (p) =>
        p.hasTime &&
        p.inputAgeMs <= 600 &&
        Number.isFinite(p.clientAheadUs) &&
        p.clientAheadUs >= 1000 &&
        p.clientAheadUs <= 30000,
    )
  );
};
assert(process.argv.slice(2).every((arg) => arg === "--av"));
const av = process.argv.includes("--av");
const independentPicture = (m) =>
  m.video.rows.some(
    (r) =>
      r.hasFrame &&
      r.presentation &&
      r.presentation.audioDifferenceUs === null &&
      !r.presentation.waitLimit,
  );
const presentationReady = (m) =>
  m.video.rows.some((r) => {
    const p = r.presentation;
    return (
      r.hasSenderTime &&
      p &&
      p.heldUs >= 0 &&
      p.heldUs <= 250000 &&
      (av
        ? Number.isFinite(p.audioDifferenceUs) &&
          p.audioDifferenceUs <= 10000 &&
          !p.waitLimit
        : p.audioDifferenceUs === null && !p.waitLimit)
    );
  });
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(
  resolve(av ? "work/av-receive-room-" : "work/video-receive-room-"),
);
const children = new Set(),
  cases = [];
const browser = new TestBrowser(join(root, "browser"));
await mkdir(browser.profile);
function launch(file, args, env = process.env, input = false) {
  const c = spawn(file, args, {
    env,
    windowsHide: true,
    stdio: [input ? "pipe" : "ignore", input ? "pipe" : "ignore", "pipe"],
  });
  children.add(c);
  c.once("exit", () => children.delete(c));
  c.once("error", () => children.delete(c));
  c.errors = "";
  c.stderr.on("data", (b) => {
    c.errors = (c.errors + b).slice(-4000);
  });
  c.stdin?.on("error", () => {});
  return c;
}
async function stop(c) {
  if (!c || c.exitCode !== null || c.signalCode !== null) return;
  const ended = once(c, "close");
  c.kill();
  await ended;
}
async function port() {
  const s = createServer();
  s.listen(0, "127.0.0.1");
  await once(s, "listening");
  const p = s.address().port;
  await new Promise((r) => s.close(r));
  return p;
}
async function ready(url, child) {
  for (let n = 0; n < 150; n++) {
    assert.equal(child.exitCode, null, child.errors);
    try {
      if ((await fetch(url, { signal: AbortSignal.timeout(1000) })).ok) return;
    } catch {}
    await delay(200);
  }
  throw Error("owned service readiness");
}
const origin = `http://127.0.0.1:${await port()}`;
class Native {
  constructor(directory) {
    this.directory = directory;
    this.serial = 0;
    this.trace = [];
    this.child = launch(
      resolve("target/debug/examples/video_receive_room_probe.exe"),
      [directory, origin, ...(av ? ["--av"] : [])],
      process.env,
      true,
    );
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      this.latest = JSON.parse(line);
      this.serial++;
      this.trace.push(this.latest);
    });
  }
  send(v) {
    this.child.stdin.write(JSON.stringify(v) + "\n");
  }
  async wait(predicate, label) {
    for (let n = 0; n < 600; n++) {
      if (this.latest && predicate(this.latest)) return this.latest;
      assert.equal(this.child.exitCode, null, this.child.errors);
      this.send({ type: "stats" });
      await delay(50);
    }
    throw Error(`${label}: ${JSON.stringify(this.latest)}`);
  }
  async close() {
    if (this.child.exitCode !== null) return;
    const ended = once(this.child, "close");
    this.send({ type: "shutdown" });
    this.child.stdin.end();
    const [code] = await Promise.race([
      ended,
      delay(15000, undefined, { ref: false }).then(() => {
        throw Error("joined native shutdown");
      }),
    ]);
    assert.equal(code, 0, this.child.errors);
    assert.equal(this.latest.state.sessionOpen, false);
    assert.equal(this.latest.video, null);
    assert.equal(this.latest.playback, null);
    assert.equal(this.latest.metrics.opens, this.latest.metrics.closes);
    assert.equal(
      this.latest.audioMetrics.opens,
      this.latest.audioMetrics.closes,
    );
    await writeFile(
      join(this.directory, "trace.json"),
      JSON.stringify(this.trace, null, 2) + "\n",
    );
    await writeFile(join(this.directory, "stderr.log"), this.child.errors);
  }
}

let native;
async function phase(name) {
  if (!av) return;
  native.send({ type: "phase", name });
  await native.wait(
    (m) => m.audioMetrics.phase === name,
    "audio phase marker " + name,
  );
}
async function direct() {
  const m = await native.wait(
    (m) =>
      m.state.links.length === 1 &&
      m.state.links[0].controlOpen &&
      m.state.links[0].filesOpen,
    "native reliable channels",
  );
  await browser.wait(
    "s.mesh.remotes.size===1&&[...s.mesh.remotes.values()].every(r=>r.connection==='connected'&&r.control?.readyState==='open'&&r.files?.readyState==='open')",
    "Web reliable channels",
  );
  const r = await browser.read(
    "(()=>{const r=[...s.mesh.remotes.values()][0];return{id:r.linkId,directions:r.pc.getTransceivers().map(t=>t.currentDirection)}})()",
  );
  assert.equal(r.id, m.state.links[0].linkId);
  assert.deepEqual(r.directions, ["sendonly", "sendonly", "inactive"]);
  assert.equal(
    m.state.archive.available,
    false,
    "view needs no original archive",
  );
  return r.id;
}
try {
  const backend = await port(),
    env = {
      ...process.env,
      HOST: "127.0.0.1",
      PORT: String(backend),
      NODE_ENV: "development",
      PUBLIC_ORIGIN: origin,
      ROOM_SIGNING_SECRET: randomBytes(32).toString("hex"),
      TURN_ENABLED: "false",
      TURN_URLS: "",
      TURN_SHARED_SECRET: "",
      TELEMETRY_DIR: "",
      CLIENT_DIR: resolve("dist/client"),
    };
  const server = launch(resolve("target/debug/localtake-server.exe"), [], env);
  await ready(`http://127.0.0.1:${backend}/healthz`, server);
  const vite = launch(
    process.execPath,
    [
      "node_modules/vite/bin/vite.js",
      "--config",
      "apps/client/vite.config.ts",
      "--host",
      "127.0.0.1",
      "--port",
      new URL(origin).port,
      "--strictPort",
    ],
    env,
  );
  await ready(origin, vite);
  await browser.start();
  await browser.open(origin);
  await browser.act(
    "s.setName('Synthetic H264 sender');await s.diagnosticStorage();await s.capture.synthetic();const keep=[s.capture.sources.find(x=>x.kind==='video').id" +
      (av ? ",s.capture.sources.find(x=>x.kind==='audio').id" : "") +
      "];for(const source of [...s.capture.sources])if(!keep.includes(source.id))s.capture.remove(source.id);await s.mesh.pause(false);s.invalidate();",
  );
  await browser.wait(
    "s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))",
    "synthetic Web readiness",
  );
  await browser.act(
    "s.roomName='Native video receive test';await s.createRoom();",
  );
  await browser.wait("s.room.connected", "Web host");
  const webId = await browser.read("s.room.credentials.participantId"),
    link = await browser.read("s.invitation()");
  for (const nativeOfferer of [true, false]) {
    const directory = join(
      root,
      nativeOfferer ? "native-offerer" : "web-offerer",
    );
    native = new Native(directory);
    await native.wait((m) => !m.state.busy, "new native profile");
    const response = await fetch(origin + "/api/rooms/join", {
      method: "POST",
      headers: { "Content-Type": "application/json", Origin: origin },
      body: JSON.stringify({
        name: "Synthetic native viewer",
        inviteToken: new URLSearchParams(new URL(link).hash.slice(1)).get(
          "invite",
        ),
      }),
    });
    assert(response.ok);
    const credentials = await response.json();
    credentials.participantId = nativeOfferer
      ? "00000000-0000-4000-8000-000000000001"
      : "ffffffff-ffff-4fff-bfff-ffffffffffff";
    assert.equal(credentials.participantId < webId, nativeOfferer);
    const claims = JSON.parse(
      Buffer.from(credentials.token.split(".")[0], "base64url"),
    );
    claims.participantId = credentials.participantId;
    const payload = Buffer.from(JSON.stringify(claims)).toString("base64url");
    credentials.token =
      payload +
      "." +
      createHmac("sha256", env.ROOM_SIGNING_SECRET)
        .update(payload)
        .digest("base64url");
    const endpoint = new URL(origin).href,
      key =
        createHash("sha256").update(endpoint).digest("hex") +
        "-" +
        credentials.roomId;
    await mkdir(join(directory, "profile", "rooms"), { recursive: true });
    await writeFile(
      join(directory, "profile", "rooms", key + ".json"),
      JSON.stringify({
        version: 1,
        endpoint,
        name: "Synthetic viewer",
        credentials,
      }),
      { flag: "wx" },
    );

    native.send({ type: "resume", key });
    const initial = await direct();
    await native.wait(
      (m) =>
        m.video?.enabled &&
        m.video.rows.length === 1 &&
        m.video.rows[0].hasFrame &&
        m.metrics.frames >= 15 &&
        m.metrics.changing >= 5,
      "actual Web H264 decoded pixels",
    );
    const first = { ...native.latest.metrics };
    assert.deepEqual(first.dimensions, [[320, 180]]);
    assert.equal(first.invalid, 0);
    assert.equal(native.latest.playback.enabled, false);
    assert.equal(
      native.latest.audioMetrics.opens,
      0,
      "audio needs explicit listen",
    );
    await phase("initial-muted");
    let outbound = [];
    if (av) {
      await phase("listen-start");
      const frames = native.latest.metrics.frames;
      native.send({ type: "listen" });
      await native.wait(
        (m) =>
          m.playback.ready &&
          m.audioMetrics.toneWindows >= 20 &&
          m.metrics.frames >= frames + 4,
        "audio and changing video progress together",
      );
      outbound = await browser.read(
        "(async()=>{const r=[...s.mesh.remotes.values()][0];const stats=[...await r.pc.getStats()].map(x=>x[1]);return stats.filter(x=>x.type==='outbound-rtp').map(x=>({kind:x.kind,mid:x.mid,codec:stats.find(c=>c.id===x.codecId)?.mimeType,packetsSent:x.packetsSent,bytesSent:x.bytesSent,framesEncoded:x.framesEncoded}))})()",
      );
      const activeCodecs = [
        ...new Set(
          outbound
            .filter((x) => x.packetsSent > 0 && x.bytesSent > 0)
            .map((x) => x.codec),
        ),
      ].sort();
      assert.deepEqual(activeCodecs, ["audio/opus", "video/H264"]);
    }
    if (av) {
      await phase("steady");
      const before = {
        audio: native.latest.audioMetrics.toneWindows,
        video: native.latest.metrics.frames,
      };
      await delay(2000);
      await native.wait(
        (m) =>
          m.audioMetrics.toneWindows >= before.audio + 50 &&
          m.metrics.frames >= before.video + 10,
        "stationary AV progress",
      );
    }
    // Real SRTCP sender reports/SDES must reach both normal receive paths.
    // Require an actual audio-based publication decision in the AV phases.
    // Bounded wait fallback is tested separately; neither proves physical sync.
    await native.wait(
      (m) =>
        m.video.timing.some((t) => t.mapped >= 3 && t.hasTime) &&
        m.video.rows.some((r) => r.hasSenderTime) &&
        presentationReady(m) &&
        (!av ||
          (m.playback.timing.some((t) => t.mapped >= 10 && t.hasTime) &&
            m.commonSenderClocks === 1 &&
            m.decodedCommonClocks === 1 &&
            writtenReady(m) &&
            m.writtenCommonClocks === 1 &&
            headReady(m) &&
            m.readCommonClocks === 1 &&
            deviceReady(m) &&
            m.deviceCommonClocks === 1)),
      "fresh RTCP sender time on the current tracks",
    );
    const timingInitial = {
      video: native.latest.video.timing,
      audio: native.latest.playback.timing,
      common: native.latest.commonSenderClocks,
      decodedVideo: native.latest.video.rows.filter((r) => r.hasSenderTime)
        .length,
      decodedCommon: native.latest.decodedCommonClocks,
      writtenAudio: native.latest.playback.written,
      writtenCommon: native.latest.writtenCommonClocks,
      queueHead: native.latest.playback.head,
      readCommon: native.latest.readCommonClocks,
      deviceCommon: native.latest.deviceCommonClocks,
      presentation: native.latest.video.rows.map((r) => r.presentation),
    };
    const codec = await browser.read(
      "(async()=>{const r=[...s.mesh.remotes.values()][0];const stats=[...await r.pc.getStats()].map(x=>x[1]);const v=stats.find(x=>x.type==='outbound-rtp'&&x.kind==='video');return stats.find(x=>x.id===v?.codecId)?.mimeType})()",
    );
    assert.equal(codec, "video/H264");
    await phase("video-pause");
    native.send({ type: "pause" });
    await native.wait(
      (m) =>
        !m.video.enabled &&
        m.video.rows.every((r) => !r.hasFrame) &&
        m.metrics.opens === m.metrics.closes,
      "pause clears pixels and actually drops decoders",
    );
    const paused = { ...native.latest.metrics };
    await delay(350);
    native.send({ type: "stats" });
    await delay(100);
    assert.equal(native.latest.metrics.units, paused.units);
    assert.equal(native.latest.metrics.frames, paused.frames);
    if (av) {
      const tone = native.latest.audioMetrics.toneWindows;
      await native.wait(
        (m) => m.playback.ready && m.audioMetrics.toneWindows >= tone + 8,
        "audio continues while video paused",
      );
      assert.equal(native.latest.metrics.units, paused.units);
    }
    assert.equal(await direct(), initial);
    await phase("video-resume");
    native.send({ type: "view" });
    await native.wait(
      (m) => m.video.rows[0]?.hasFrame && m.metrics.frames >= first.frames + 10,
      "same-link keyframe recovery",
    );
    await phase("video-failure");
    native.send({ type: "failDecoder" });
    await native.wait(
      (m) =>
        m.video.rows.some((r) => r.error) &&
        m.video.rows.every((r) => !r.hasFrame) &&
        m.metrics.opens === m.metrics.closes,
      "decoder fault isolated to display",
    );
    assert.equal(await direct(), initial);
    assert.equal(native.latest.metrics.errors, 1);
    if (av) {
      const tone = native.latest.audioMetrics.toneWindows;
      await native.wait(
        (m) => m.playback.ready && m.audioMetrics.toneWindows >= tone + 8,
        "decoder fault preserves audio",
      );
      assert(native.latest.video.rows.every((r) => !r.hasFrame));
    }
    await phase("video-retry");
    const beforeRetry = native.latest.metrics.frames;
    native.send({ type: "pause" });
    await native.wait((m) => !m.video.enabled, "explicit retry off");
    native.send({ type: "view" });
    await native.wait(
      (m) => m.video.rows[0]?.hasFrame && m.metrics.frames >= beforeRetry + 10,
      "explicit decoder retry",
    );
    if (av) {
      await phase("audio-mute");
      native.send({ type: "mute" });
      await native.wait(
        (m) =>
          !m.playback.enabled && m.audioMetrics.opens === m.audioMetrics.closes,
        "mute joins output without pausing video",
      );
      const stopped = {
        audio: native.latest.audioMetrics.writes,
        video: native.latest.metrics.frames,
      };
      await native.wait(
        (m) => m.metrics.frames >= stopped.video + 4 && independentPicture(m),
        "video continues while audio muted",
      );
      assert.equal(native.latest.audioMetrics.writes, stopped.audio);
      await phase("audio-resume");
      native.send({ type: "listen" });
      const tone = native.latest.audioMetrics.toneWindows;
      await native.wait(
        (m) => m.playback.ready && m.audioMetrics.toneWindows >= tone + 10,
        "same-link audio retry",
      );
      await phase("audio-failure");
      native.send({ type: "failOutput" });
      await native.wait(
        (m) =>
          !m.playback.enabled &&
          m.playback.error &&
          m.audioMetrics.opens === m.audioMetrics.closes,
        "output failure actually closes synthetic sink",
      );
      const failed = {
        audio: native.latest.audioMetrics.writes,
        video: native.latest.metrics.frames,
      };
      await native.wait(
        (m) =>
          m.video.enabled &&
          m.metrics.frames >= failed.video + 4 &&
          independentPicture(m),
        "output failure preserves video",
      );
      assert.equal(native.latest.audioMetrics.writes, failed.audio);
      assert.equal(await direct(), initial);
      await phase("audio-retry");
      native.send({ type: "listen" });
      const before = {
        audio: native.latest.audioMetrics.toneWindows,
        video: native.latest.metrics.frames,
      };
      await native.wait(
        (m) =>
          m.playback.ready &&
          m.audioMetrics.toneWindows >= before.audio + 10 &&
          m.metrics.frames >= before.video + 4,
        "both recover before link rebuild",
      );
    }
    native.send({ type: "pause" });
    await native.wait(
      (m) => !m.video.enabled && m.metrics.opens === m.metrics.closes,
      "pause before rebuild",
    );
    await phase("rebuild");
    await browser.act("[...s.mesh.remotes.values()][0].control.close();");
    await native.wait(
      (m) =>
        m.state.links.length === 1 &&
        m.state.links[0].linkId !== initial &&
        m.state.links[0].controlOpen &&
        m.state.links[0].filesOpen,
      "real RTC rebuild",
    );
    const rebuilt = await direct();
    assert.notEqual(rebuilt, initial);
    assert.equal(native.latest.video.enabled, false);
    await phase("post-rebuild");
    const beforeRebuild = native.latest.metrics.frames;
    const audioBeforeRebuild = native.latest.audioMetrics.toneWindows;
    native.send({ type: "view" });
    await native.wait(
      (m) =>
        m.video.rows[0]?.hasFrame && m.metrics.frames >= beforeRebuild + 10,
      "rebuilt stream displays",
    );
    if (av)
      await native.wait(
        (m) =>
          m.playback.ready &&
          m.audioMetrics.toneWindows >= audioBeforeRebuild + 10,
        "audio stays enabled across rebuilt RTC stream",
      );
    await native.wait(
      (m) =>
        m.video.timing.some((t) => t.mapped >= 3 && t.hasTime) &&
        m.video.rows.some((r) => r.hasSenderTime) &&
        presentationReady(m) &&
        (!av ||
          (m.playback.timing.some((t) => t.mapped >= 10 && t.hasTime) &&
            m.commonSenderClocks === 1 &&
            m.decodedCommonClocks === 1 &&
            writtenReady(m) &&
            m.writtenCommonClocks === 1 &&
            headReady(m) &&
            m.readCommonClocks === 1 &&
            deviceReady(m) &&
            m.deviceCommonClocks === 1)),
      "fresh sender reports after actual RTC replacement",
    );
    const timingRebuilt = {
      video: native.latest.video.timing,
      audio: native.latest.playback.timing,
      common: native.latest.commonSenderClocks,
      decodedVideo: native.latest.video.rows.filter((r) => r.hasSenderTime)
        .length,
      decodedCommon: native.latest.decodedCommonClocks,
      writtenAudio: native.latest.playback.written,
      writtenCommon: native.latest.writtenCommonClocks,
      queueHead: native.latest.playback.head,
      readCommon: native.latest.readCommonClocks,
      deviceCommon: native.latest.deviceCommonClocks,
      presentation: native.latest.video.rows.map((r) => r.presentation),
    };
    await phase("disconnect");
    native.send({ type: "disconnect" });
    await native.wait(
      (m) => !m.state.sessionOpen && m.video === null && m.playback === null,
      "actual decoder join before room release",
    );
    assert.equal(native.latest.metrics.opens, native.latest.metrics.closes);
    assert.equal(
      native.latest.audioMetrics.opens,
      native.latest.audioMetrics.closes,
    );
    const audioClosed = native.latest.audioMetrics.opens;
    const closed = native.latest.metrics.frames;
    await phase("reopen-muted");
    native.send({ type: "resume", key });
    await direct();
    await native.wait(
      (m) =>
        m.video?.enabled &&
        m.video.rows[0]?.hasFrame &&
        m.metrics.frames >= closed + 5,
      "reopened room has fresh view",
    );
    assert.equal(
      native.latest.playback.enabled,
      false,
      "reopening starts muted",
    );
    assert.equal(native.latest.audioMetrics.opens, audioClosed);
    if (av) {
      await phase("reopen-audio");
      const before = {
        audio: native.latest.audioMetrics.toneWindows,
        video: native.latest.metrics.frames,
      };
      native.send({ type: "listen" });
      await native.wait(
        (m) =>
          m.playback.ready &&
          m.audioMetrics.toneWindows >= before.audio + 15 &&
          m.metrics.frames >= before.video + 4,
        "fresh room audio needs explicit listen and both progress",
      );
      assert.equal(native.latest.audioMetrics.invalidValues, 0);
      assert.equal(native.latest.audioMetrics.errors, 1);
      assert(native.latest.audioMetrics.toneWindows >= 70);
    }
    await native.wait(
      (m) =>
        m.video.timing.some((t) => t.mapped >= 3 && t.hasTime) &&
        m.video.rows.some((r) => r.hasSenderTime) &&
        presentationReady(m) &&
        (!av ||
          (m.playback.timing.some((t) => t.mapped >= 10 && t.hasTime) &&
            m.commonSenderClocks === 1 &&
            m.decodedCommonClocks === 1 &&
            writtenReady(m) &&
            m.writtenCommonClocks === 1 &&
            headReady(m) &&
            m.readCommonClocks === 1 &&
            deviceReady(m) &&
            m.deviceCommonClocks === 1)),
      "fresh sender reports after room reopen",
    );
    const timingReopened = {
      video: native.latest.video.timing,
      audio: native.latest.playback.timing,
      common: native.latest.commonSenderClocks,
      decodedVideo: native.latest.video.rows.filter((r) => r.hasSenderTime)
        .length,
      decodedCommon: native.latest.decodedCommonClocks,
      writtenAudio: native.latest.playback.written,
      writtenCommon: native.latest.writtenCommonClocks,
      queueHead: native.latest.playback.head,
      readCommon: native.latest.readCommonClocks,
      deviceCommon: native.latest.deviceCommonClocks,
      presentation: native.latest.video.rows.map((r) => r.presentation),
    };
    const final = { ...native.latest.metrics };
    assert.equal(final.invalid, 0);
    assert.equal(final.errors, 1);
    assert.equal(final.associatedFrames, final.frames);
    assert(final.timedFrames > 0);
    assert(final.changing >= 20);
    await native.close();
    const joined = { ...native.latest.metrics };
    const audioJoined = { ...native.latest.audioMetrics };
    native = null;
    await browser.wait("s.mesh.remotes.size===0", "retired native viewer");
    cases.push({
      sdpOfferer: nativeOfferer ? "native" : "web",
      generations: 3,
      ...joined,
      audio: audioJoined,
      combinedAv: av,
      senderTiming: {
        initial: timingInitial,
        rebuilt: timingRebuilt,
        reopened: timingReopened,
      },
      outbound,
      noArchive: true,
      codec,
      pauseJoined: true,
      reliableChannelsSurvivedDecoderFailure: true,
      reopenFresh: true,
      ...(av
        ? {
            audioSurvivesVideoFailure: true,
            videoSurvivesOutputFailure: true,
            independentPause: true,
            reopenMuted: true,
          }
        : {}),
    });
    console.log(JSON.stringify(cases.at(-1)));
  }
  assert.deepEqual(browser.failures, []);
} finally {
  try {
    await native?.close();
  } finally {
    await browser.stop().catch(() => {});
    await Promise.allSettled([...children].map(stop));
  }
  console.log("Disposable synthetic profiles retained: " + root);
}
assert.equal(children.size, 0);
console.log(
  JSON.stringify(
    {
      root,
      browser: browser.version,
      cases,
      unhandledOrCsp: browser.failures.length,
      remainingOwnedChildren: children.size,
      devicesOpened: false,
      combinedAv: av,
      scope:
        "Actual coordinator/Vue H264 sender and normal native actor/Microsoft software decoder/RGB hub, both SDP roles, pause/retry/rebuild/reopen/actual joins. " +
        (av
          ? "Concurrent Opus decoder/mixer with paced in-memory output; independent pause/failure/retry. "
          : "Video only. ") +
        "Synthetic inputs, no archive/capture/audio endpoint. No measured A/V synchronization, GPU/hardware decode, acoustic, latency or thermal acceptance.",
    },
    null,
    2,
  ),
);
