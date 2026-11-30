// Actual Vue Opus sender -> native room actor/decoder/mixer -> synthetic output.
// No physical capture or playback endpoint is opened by the probe.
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
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/playback-room-"));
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
      resolve("target/debug/examples/playback_room_probe.exe"),
      [directory, origin],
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
    assert.equal(this.latest.playback, null);
    assert.equal(this.latest.metrics.opens, this.latest.metrics.closes);
    await writeFile(
      join(this.directory, "trace.json"),
      JSON.stringify(this.trace, null, 2) + "\n",
    );
    await writeFile(join(this.directory, "stderr.log"), this.child.errors);
  }
}
let native;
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
    "Vue reliable channels",
  );
  const r = await browser.read(
    "(()=>{const r=[...s.mesh.remotes.values()][0];return{id:r.linkId,directions:r.pc.getTransceivers().map(t=>t.currentDirection)}})()",
  );
  assert.equal(r.id, m.state.links[0].linkId);
  assert.deepEqual(r.directions, ["sendonly", "inactive", "inactive"]);
  assert.equal(
    m.state.archive.available,
    false,
    "receive needs no original archive",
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
    "s.setName('Synthetic Opus sender');await s.diagnosticStorage();await s.capture.synthetic();const keep=s.capture.sources.find(x=>x.kind==='audio').id;for(const source of [...s.capture.sources])if(source.id!==keep)s.capture.remove(source.id);await s.mesh.pause(false);s.invalidate();",
  );
  await browser.wait(
    "s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))",
    "synthetic Web readiness",
  );
  await browser.act("s.roomName='Native playback test';await s.createRoom();");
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
        name: "Synthetic native listener",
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
        name: "Synthetic listener",
        credentials,
      }),
      { flag: "wx" },
    );
    native.send({ type: "resume", key });
    const initial = await direct();
    await native.wait(
      (m) => m.playback?.peers === 1,
      "actual remote audio track",
    );
    await delay(300);
    native.send({ type: "stats" });
    await delay(100);
    assert.equal(native.latest.metrics.opens, 0);
    assert.equal(native.latest.metrics.frames, 0);
    assert.deepEqual(native.latest.playback.written, []);
    assert.equal(native.latest.playback.head, null);
    native.send({ type: "listen" });
    await native.wait(
      (m) =>
        m.playback?.ready &&
        m.metrics.toneWindows >= 50 &&
        writtenReady(m) &&
        headReady(m) &&
        deviceReady(m),
      "native decoded tone reaches synthetic output",
    );
    const first = { ...native.latest.metrics };
    const timingInitial = native.latest.playback.written;
    const headInitial = native.latest.playback.head;
    assert(first.toneWindows > 0 && first.invalidValues === 0);
    assert(first.lastAmplitude > 0.06 && first.lastAmplitude < 0.1);
    native.send({ type: "mute" });
    await native.wait(
      (m) => !m.playback.enabled && m.metrics.opens === m.metrics.closes,
      "mute joins actual output",
    );
    const muted = native.latest.metrics.frames;
    assert.deepEqual(native.latest.playback.written, []);
    assert.equal(native.latest.playback.head, null);
    await delay(300);
    native.send({ type: "stats" });
    await delay(100);
    assert.equal(native.latest.metrics.frames, muted);
    assert.equal(await direct(), initial);
    native.send({ type: "listen" });
    await native.wait(
      (m) => m.metrics.toneWindows >= first.toneWindows + 30,
      "same-link audio resumes",
    );
    native.send({ type: "failOutput" });
    await native.wait(
      (m) =>
        !m.playback.enabled &&
        m.playback.error &&
        m.metrics.opens === m.metrics.closes,
      "output fault closes only playback",
    );
    assert.deepEqual(native.latest.playback.written, []);
    assert.equal(native.latest.playback.head, null);
    assert.equal(await direct(), initial);
    native.send({ type: "listen" });
    await native.wait(
      (m) => m.playback.ready && m.metrics.opens >= 3,
      "explicit output retry",
    );
    native.send({ type: "mute" });
    await native.wait(
      (m) => !m.playback.enabled && m.metrics.opens === m.metrics.closes,
      "mute before link rebuild",
    );
    const opens = native.latest.metrics.opens;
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
    assert.equal(native.latest.metrics.opens, opens);
    assert.equal(native.latest.playback.enabled, false);
    native.send({ type: "listen" });
    const before = native.latest.metrics.toneWindows;
    await native.wait(
      (m) =>
        m.playback.ready &&
        m.metrics.toneWindows >= before + 40 &&
        writtenReady(m) &&
        headReady(m) &&
        deviceReady(m),
      "new stream decoded after rebuild",
    );
    const timingRebuilt = native.latest.playback.written;
    const headRebuilt = native.latest.playback.head;
    native.send({ type: "disconnect" });
    await native.wait(
      (m) => !m.state.sessionOpen && m.playback === null,
      "room owns output through actual close",
    );
    assert.equal(native.latest.metrics.opens, native.latest.metrics.closes);
    const beforeReopen = { ...native.latest.metrics };
    native.send({ type: "resume", key });
    await direct();
    await native.wait(
      (m) => m.playback && !m.playback.enabled,
      "reopened room starts muted",
    );
    assert.equal(native.latest.metrics.opens, beforeReopen.opens);
    assert.deepEqual(native.latest.playback.written, []);
    assert.equal(native.latest.playback.head, null);
    native.send({ type: "listen" });
    await native.wait(
      (m) =>
        m.playback.ready &&
        m.metrics.toneWindows >= beforeReopen.toneWindows + 40 &&
        writtenReady(m) &&
        headReady(m) &&
        deviceReady(m),
      "reopened room has fresh time on written audio",
    );
    const timingReopened = native.latest.playback.written;
    const headReopened = native.latest.playback.head;
    native.send({ type: "mute" });
    await native.wait(
      (m) => !m.playback.enabled && m.metrics.opens === m.metrics.closes,
      "reopened output actually joined",
    );
    assert.deepEqual(native.latest.playback.written, []);
    assert.equal(native.latest.playback.head, null);
    const final = { ...native.latest.metrics };
    assert.equal(final.invalidValues, 0);
    assert(
      final.toneWindows >= 120 && final.toneWindows > final.badToneWindows * 4,
      "stationary decoded sine dominates startup/underflow windows",
    );
    await native.close();
    native = null;
    await browser.wait("s.mesh.remotes.size===0", "retired native peer");
    cases.push({
      sdpOfferer: nativeOfferer ? "native" : "web",
      generations: 3,
      ...final,
      noArchive: true,
      explicitOutputOnly: true,
      muteJoined: true,
      reliableChannelsSurvivedOutputFailure: true,
      reopenMuted: true,
      headTiming: {
        initial: headInitial,
        rebuilt: headRebuilt,
        reopened: headReopened,
      },
      writtenTiming: {
        initial: timingInitial,
        rebuilt: timingRebuilt,
        reopened: timingReopened,
      },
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
      scope:
        "Actual coordinator/Vue Opus sender and native actor/decoder/mixer with synthetic paced output, both SDP roles, no archive dependency, explicit listen/mute/retry/rebuild/reopen/owned joins. No physical speaker/capture, AEC/acoustic quality/latency/drift/thermal or full parity proof.",
    },
    null,
    2,
  ),
);
