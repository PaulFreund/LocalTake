// Fresh room captures through the actual Rust/Vue recorders and RTC originals.
// Only synthetic sources, disposable storage and owned loopback services.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readFile, readdir, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";
import { syntheticReplacementDevices } from "./source-lifecycle-cases.mjs";

assert.equal(process.platform, "win32");
const changeSources = process.argv[2] === "source-changes";
const restartWeb = process.argv[2] === "web-restart";
const restartNative = process.argv[2] === "native-restart";
const addNativeSources = process.argv[2] === "native-additions";
const switchNativeSources = process.argv[2] === "native-switch";
const removeAllNativeSources = process.argv[2] === "native-remove-all";
const removeNativeSources =
  removeAllNativeSources || process.argv[2] === "native-removals";
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/capture-transfer-"));
const children = new Set(),
  cases = [];
const browser = new TestBrowser(join(root, "browser"));
await mkdir(browser.profile);
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const mediabunnyUrl = `/@fs/${resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs").replaceAll("\\", "/")}`;
function launch(file, args, env = process.env, input = false) {
  const child = spawn(file, args, {
    env,
    windowsHide: true,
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
async function port() {
  const server = createServer();
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const value = server.address().port;
  await new Promise((r) => server.close(r));
  return value;
}
async function ready(url, child) {
  for (let n = 0; n < 150; n++) {
    assert.equal(child.exitCode, null, child.errors);
    try {
      if ((await fetch(url, { signal: AbortSignal.timeout(1000) })).ok) return;
    } catch {}
    await delay(200);
  }
  throw Error("Owned service readiness deadline");
}
const origin = `http://127.0.0.1:${await port()}`;
class Native {
  constructor(directory, startup = "create", layout = "mixed") {
    this.directory = directory;
    this.child = launch(
      resolve("target/debug/examples/recording_room_probe.exe"),
      [directory, origin, layout, startup],
      {
        ...process.env,
        LOCALTAKE_PROBE_RESUME_ACTIVE: restartNative ? "1" : "0",
      },
      true,
    );
    this.serial = 0;
    this.previewEvents = [];
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      const message = JSON.parse(line);
      if (message.event === "preview") {
        this.previewEvents.push(message);
        return;
      }
      this.latest = message;
      assert(!("inviteLink" in this.latest));
      this.serial++;
    });
  }
  send(command) {
    const serial = this.serial;
    this.child.stdin.write(JSON.stringify(command) + "\n");
    return serial;
  }
  async wait(predicate, label, after = -1) {
    const until = Date.now() + 60_000;
    while (Date.now() < until) {
      if (this.serial > after && this.latest && predicate(this.latest))
        return this.latest;
      if (this.child.exitCode !== null || this.child.signalCode !== null)
        throw Error(`${label}: native exited: ${this.child.errors}`);
      await delay(100);
    }
    const s = this.latest;
    throw Error(
      `${label}: ${JSON.stringify(s && { connected: s.connected, error: s.error, clock: s.clock, recorder: s.recorder, links: s.links, participants: s.participants })}`,
    );
  }
  async close() {
    if (this.child.exitCode !== null || this.child.signalCode !== null) return;
    const closed = once(this.child, "close");
    this.send({ type: "shutdown" });
    this.child.stdin.end();
    const [code] = await Promise.race([
      closed,
      delay(20_000, undefined, { ref: false }).then(() => {
        throw Error("Native shutdown deadline");
      }),
    ]);
    assert.equal(code, 0, this.child.errors);
  }
}
const nativeReady = (s) =>
  s.connected &&
  s.clock.synchronized &&
  s.participants.length === 2 &&
  s.participants.every((p) => p.ready);
async function direct(native) {
  await native.wait(
    (s) =>
      s.links.length === 1 && s.links[0].controlOpen && s.links[0].filesOpen,
    "actual native RTC channels",
  );
  await browser.wait(
    "s.mesh.remotes.size===1 && [...s.mesh.remotes.values()].every(r=>r.control?.readyState==='open'&&r.files?.readyState==='open')",
    "actual Vue RTC channels",
  );
  const link = native.latest.links[0];
  const web = await browser.read(
    "(()=>{const r=[...s.mesh.remotes.values()][0];return {id:r.linkId,directions:r.pc.getTransceivers().map(t=>t.currentDirection)}})()",
  );
  assert.equal(link.linkId, web.id);
  assert.deepEqual(web.directions, ["inactive", "inactive", "inactive"]);
}
async function webSources() {
  await browser.act(`
    s.setName('Synthetic Web recorder');await s.diagnosticStorage();
    await s.capture.synthetic();
    for(const kind of ['audio','video']){const keep=s.capture.sources.find(x=>x.kind===kind&&x.synthetic);for(const x of [...s.capture.sources].filter(x=>x.kind===kind&&x!==keep))s.capture.remove(x.id);}
    await s.mesh.pause(true);if(!s.room.credentials||s.isHost)await s.setQuality('720');s.invalidate();
    globalThis.wire={pause:false,firstMediaReceipt:false,held:false,incoming:[],outgoing:[],deferredExports:0};
    // Export has separate coverage. Keep this test's received originals available
    // for byte/media verification instead of automatically moving them to cutter files.
    s.exportAll=async()=>{wire.deferredExports++;};
    const attached=new WeakSet();
    const attach=channel=>{
      if(channel.label!=='localtake-control'||attached.has(channel))return;attached.add(channel);
      channel.addEventListener('message',e=>wire.incoming.push(JSON.parse(e.data)),{capture:true});
      const send=channel.send.bind(channel);
      channel.send=data=>{const m=JSON.parse(data),t=s.transfer.transfers.get(m.id);
        if(m.type==='get'&&wire.pause&&wire.firstMediaReceipt){wire.held=true;return;}
        send(data);wire.outgoing.push(m);
        if(m.type==='stored'&&t?.files[m.index]?.path.endsWith('.segment.json'))wire.firstMediaReceipt=true;
      };
    };
    s.mesh.addEventListener('channel',e=>attach(e.detail.channel));
    for(const r of s.mesh.remotes.values())if(r.control)attach(r.control);
  `);
  await browser.wait(
    "s.probePassed && !s.probing && (s.armed||(s.arm(true),s.armed))",
    "actual synthetic Web source check",
  );
}
async function saved(native, key) {
  const bytes = await readFile(
    join(native.directory, "profile", "rooms", key + ".json"),
  );
  return { value: JSON.parse(bytes), hash: digest(bytes) };
}
async function report(native, id, participantId) {
  const child = launch(
    resolve("target/debug/examples/archive_probe.exe"),
    [join(native.directory, "archive")],
    process.env,
    true,
  );
  let output = "";
  child.stdout.on("data", (b) => {
    output += b;
    if (output.length > 2 * 1024 * 1024) child.kill();
  });
  child.stdin.end(
    JSON.stringify({ type: "report", recordingId: id, participantId }) + "\n",
  );
  assert.equal((await once(child, "close"))[0], 0, child.errors);
  const event = output
    .trim()
    .split(/\r?\n/)
    .map((x) => JSON.parse(x))
    .find((e) => e.event === "report");
  assert(event);
  return event.report;
}
async function manifest(native, id, participantId) {
  const base = join(native.directory, "archive", "local", id, participantId);
  const files = [];
  async function walk(path, prefix = "") {
    for (const item of await readdir(path, { withFileTypes: true })) {
      const name = prefix + item.name;
      if (item.isDirectory()) {
        if (name !== "metadata") await walk(join(path, item.name), name + "/");
      } else if (
        item.isFile() &&
        !item.name.startsWith(".") &&
        !item.name.endsWith(".lock")
      ) {
        const bytes = await readFile(join(path, item.name));
        files.push({ path: name, bytes: bytes.length, hash: digest(bytes) });
      }
    }
  }
  await walk(base);
  return files.sort((a, b) => a.path.localeCompare(b.path));
}
async function receipts(native, id, participantId, area = "transfers") {
  const folder = join(
    native.directory,
    "archive",
    "local",
    id,
    participantId,
    "metadata",
    area,
  );
  try {
    return await Promise.all(
      (await readdir(folder)).map(async (name) =>
        JSON.parse(await readFile(join(folder, name), "utf8")),
      ),
    );
  } catch (error) {
    if (error.code === "ENOENT") return [];
    throw error;
  }
}
let native;
async function removeNativeInputs(native, takeId) {
  const active = await native.wait(
    (s) =>
      s.recorder.phase === "recording" &&
      s.recorder.status?.sources.length === 3 &&
      s.recorder.status.sources.every((track) => track.segments > 0),
    "Each native original has committed media",
  );
  const [camera, firstMicrophone, remaining] = active.recorder.status.sources;
  const removed = [camera.trackId, firstMicrophone.trackId];
  const remove = async (track) => {
    const after = native.send({ type: "removeSource", index: 0 });
    await native.wait(
      (s) =>
        s.recorder.phase === "recording" &&
        s.recorder.status.sources.some(
          (t) => t.trackId === track && t.state === "saved",
        ),
      "Removed native source saves within the active take",
      after,
    );
  };
  for (const track of removed) await remove(track);
  const seconds = native.latest.recorder.status.sources.find(
    (t) => t.trackId === remaining.trackId,
  ).savedSeconds;
  await native.wait(
    (s) =>
      s.recorder.phase === "recording" &&
      s.recorder.status.sources.some(
        (t) => t.trackId === remaining.trackId && t.savedSeconds > seconds,
      ),
    "The remaining microphone commits more media after both removals",
  );
  if (removeAllNativeSources) {
    await remove(remaining.trackId);
    removed.push(remaining.trackId);
    await native.wait(
      (s) =>
        s.recorder.phase === "recording" &&
        !s.recorder.sourceReady &&
        s.recorder.status.sources.every((track) => track.state === "saved"),
      "Native participant finishes all its sources within the continuing take",
    );
    await browser.wait(
      `s.recording?.meta.recordingId===${JSON.stringify(takeId)} && s.groupRecording`,
      "The Web participant still records after the last native source is removed",
    );
  }
  return removed;
}
function verifyRemovedWindows(report, removed) {
  const windows = report.recording.trackWindows;
  assert.deepEqual(new Set(windows.map((t) => t.trackId)), new Set(removed));
  assert(windows.every((t) => t.stopMs > t.startMs));
}
async function addNativeInputs(native, takeId) {
  const initial = await native.wait(
    (s) =>
      s.recorder.recordingId === takeId &&
      s.recorder.status?.sources.length === 3 &&
      s.recorder.status.sources.every((track) => track.segments > 0),
    "The existing native sources commit before adding another source",
  );
  const first = initial.recorder.status.sources[0];
  const failed = native.send({
    type: "addSource",
    kind: "unavailableMicrophone",
  });
  await native.wait(
    (s) =>
      s.recorder.phase === "recording" &&
      s.recorder.reason.includes("Synthetic unavailable microphone:") &&
      s.recorder.status.sources.length === 3,
    "A failed addition stays outside the archive while the take continues",
    failed,
  );
  native.send({ type: "removeSource", index: 3 });
  const held = native.send({ type: "addSource", kind: "heldMicrophone" });
  await native.wait(
    (s) =>
      s.recorder.phase === "recording" &&
      s.recorder.reason.includes(
        "Synthetic pending microphone wird vorbereitet",
      ),
    "A provisional microphone is awaiting preparation",
    held,
  );
  native.send({ type: "removeSource", index: 3 });
  native.send({ type: "addSource", kind: "microphone" });
  const added = native.send({ type: "addSource", kind: "camera" });
  const active = await native.wait(
    (s) =>
      s.recorder.recordingId === takeId &&
      s.recorder.phase === "recording" &&
      s.recorder.status.sources.length === 5 &&
      s.recorder.status.sources.every((track) => track.segments > 0),
    "Both new sources commit media in the same take",
    added,
  );
  const [microphone, camera] = active.recorder.status.sources.slice(3);
  assert.equal(microphone.label, "Synthetic added microphone");
  assert.equal(camera.label, "Synthetic added camera");
  assert(active.recorder.status.sources[0].savedSeconds > first.savedSeconds);
  const removed = native.send({ type: "removeSource", index: 3 });
  await native.wait(
    (s) =>
      s.recorder.phase === "recording" &&
      s.recorder.status.sources.some(
        (t) => t.trackId === microphone.trackId && t.state === "saved",
      ),
    "The added microphone can stop while both cameras continue",
    removed,
  );
  await delay(350);
  const pendingStop = native.send({
    type: "addSource",
    kind: "heldMicrophone",
  });
  await native.wait(
    (s) =>
      s.recorder.phase === "recording" &&
      s.recorder.reason.includes(
        "Synthetic pending microphone wird vorbereitet",
      ),
    "A new provisional source is still pending when the group stops",
    pendingStop,
  );
  return {
    first: first.trackId,
    microphone: microphone.trackId,
    camera: camera.trackId,
  };
}
function verifyAddedWindows(report, added) {
  const windows = report.recording.trackWindows;
  assert.deepEqual(
    new Set(windows.map((t) => t.trackId)),
    new Set([added.microphone, added.camera]),
  );
  const firstMedia =
    Math.min(
      ...report.segments
        .filter((s) => s.trackId === added.first)
        .map((s) => s.mediaStartUs),
    ) / 1000;
  assert(
    windows.every((t) => t.startMs > firstMedia + 1000 && t.stopMs > t.startMs),
  );
  assert(
    windows.find((t) => t.trackId === added.camera).stopMs >
      windows.find((t) => t.trackId === added.microphone).stopMs,
  );
}
async function switchNativeInputs(native, takeId) {
  const initial = await native.wait(
    (s) =>
      s.recorder.recordingId === takeId &&
      s.recorder.status?.sources.length === 3 &&
      s.recorder.status.sources.every((track) => track.segments > 0),
    "The existing native sources commit before switching devices",
  );
  const [camera, microphone, retained] = initial.recorder.status.sources;
  const held = native.send({
    type: "replaceSource",
    index: 0,
    variant: true,
    preparation: "hold",
  });
  await native.wait(
    (s) =>
      s.recorder.reason.includes(`${camera.label} wird vorbereitet`) &&
      s.recorder.status.sources[0].trackId === camera.trackId &&
      s.recorder.status.sources[0].savedSeconds > camera.savedSeconds,
    "The original camera keeps committing while its replacement prepares",
    held,
  );
  const restored = native.send({
    type: "replaceSource",
    index: 0,
    variant: false,
  });
  await native.wait(
    (s) =>
      !s.recorder.reason.includes("wird vorbereitet") &&
      s.recorder.status.sources.length === 3 &&
      s.recorder.status.sources[0].state === "recording",
    "Choosing the running camera cancels the provisional replacement",
    restored,
  );
  const failed = native.send({
    type: "replaceSource",
    index: 1,
    variant: true,
    preparation: "fail",
  });
  await native.wait(
    (s) =>
      s.recorder.reason.includes(`${microphone.label}:`) &&
      s.recorder.status.sources.find((t) => t.trackId === microphone.trackId)
        ?.state === "recording" &&
      s.recorder.status.sources.length === 3,
    "The original microphone survives its replacement's preparation failure",
    failed,
  );
  native.send({ type: "replaceSource", index: 0, variant: true });
  const replaced = native.send({
    type: "replaceSource",
    index: 1,
    variant: true,
  });
  const active = await native.wait(
    (s) => {
      const tracks = s.recorder.status?.sources ?? [];
      const state = (id) => tracks.find((t) => t.trackId === id)?.state;
      return (
        s.recorder.recordingId === takeId &&
        s.recorder.phase === "recording" &&
        tracks.length === 5 &&
        state(camera.trackId) === "saved" &&
        state(microphone.trackId) === "saved" &&
        state(retained.trackId) === "recording" &&
        tracks.slice(3).every((t) => t.segments > 0)
      );
    },
    "Both replacement sources write in the original take after the old tracks save",
    replaced,
  );
  const replacementCamera = active.recorder.status.sources.find(
    (t) => t.label === `${camera.label} (2)`,
  );
  const replacementMicrophone = active.recorder.status.sources.find(
    (t) => t.label === `${microphone.label} (2)`,
  );
  assert(replacementCamera && replacementMicrophone);
  return {
    camera: [camera.trackId, replacementCamera.trackId],
    microphone: [microphone.trackId, replacementMicrophone.trackId],
  };
}
function verifySwitchedWindows(report, switched) {
  assert.equal(report.coverageVerified, true);
  const windows = new Map(
    report.recording.trackWindows.map((track) => [track.trackId, track]),
  );
  assert.deepEqual(
    new Set(windows.keys()),
    new Set([...switched.camera, ...switched.microphone]),
  );
  for (const [first, second] of [switched.camera, switched.microphone]) {
    const old = windows.get(first),
      next = windows.get(second);
    assert(old.startMs < next.startMs && old.stopMs >= next.startMs);
    assert(old.stopMs < next.stopMs);
  }
}
async function startServices() {
  const backend = await port();
  const env = {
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
}
async function restartWebCapture(id, participantId) {
  const active = `s.recording?.meta.recordingId===${JSON.stringify(id)} && s.recording.status.sources.length===2 && s.recording.status.sources.every(t=>t.segments>0)`;
  const scan = () =>
    browser.read(
      `await s.store.scan(${JSON.stringify(id)},${JSON.stringify(participantId)})`,
    );
  await browser.wait(active, "Browser originals are durable before restart");
  const before = await scan();
  const link = await browser.read("location.href");
  await browser.stop(true);
  await browser.start();
  await browser.open(link);
  await browser.wait(
    `s.interruptedTake?.id===${JSON.stringify(id)} && s.room.credentials.participantId===${JSON.stringify(participantId)} && !!s.store`,
    "Original browser identity and active take restored",
  );
  await browser.act(`
    s.exportAll=async()=>{};
    await s.mesh.pause(true);
    await s.ensureDefaultSources(); await s.capture.synthetic();
    for (const kind of ['audio','video']) {
      const keep=s.capture.sources.find(x=>x.kind===kind&&x.synthetic);
      for (const src of s.capture.sources.filter(x=>x.kind===kind&&x!==keep)) s.capture.remove(src.id);
    }
    s.invalidate(); s.syncDialog=false; s.changed();
  `);
  await browser.wait(
    "!s.resumeBlocked",
    "Sources ready to resume in mixed room",
  );
  await browser.act("await s.resumeRecording();");
  await browser.wait(
    active,
    "Browser writes new originals under the same take",
  );
  const continued = await scan();
  assert.equal(continued.tracks.length, 4);
  verifyResumedSegments(before, continued);
  const previous = new Set(before.recording.trackIds);
  assert(continued.segments.some((segment) => !previous.has(segment.trackId)));
  return continued;
}
function verifyResumedSegments(expected, actual) {
  for (const segment of expected.segments)
    assert(
      actual.segments.some(
        (target) =>
          target.trackId === segment.trackId &&
          target.epochId === segment.epochId &&
          target.sequence === segment.sequence &&
          target.sha256 === segment.sha256,
      ),
    );
}
function verifyResumedOriginals(expected, actual) {
  assert.equal(actual.recording.recordingId, expected.recording.recordingId);
  assert.equal(
    actual.recording.participantId,
    expected.recording.participantId,
  );
  assert.deepEqual(actual.recording.trackIds, expected.recording.trackIds);
  assert.equal(actual.complete, false);
  verifyResumedSegments(expected, actual);
}
async function restartNativeCapture(id, key) {
  const durable = (s) =>
    s.recorder.phase === "recording" &&
    s.recorder.recordingId === id &&
    s.recorder.status?.sources.length === 3 &&
    s.recorder.status.sources.every((source) => source.segments > 0);
  const started = await native.wait(
    durable,
    "Native original sources committed before restart",
  );
  const identity = started.participantId;
  await stop(native.child);
  const before = await report(native, id, identity);
  assert.equal(before.tracks.length, 3);
  assert.equal(before.complete, false);

  native = new Native(native.directory, "reopen");
  await native.wait(
    (s) => s.archive.available && !s.busy,
    "Native archive reopened",
  );
  native.send({ type: "resume", key });
  await native.wait(
    (s) =>
      s.connected &&
      s.clock.synchronized &&
      s.participantId === identity &&
      s.resumableTake === id &&
      s.recorder.phase === "idle",
    "Native process rejoined with the old take but no recorder",
  );
  await browser.wait(
    `s.recording?.meta.recordingId===${JSON.stringify(id)} && s.recording.sourcesEditable`,
    "Web recorder continues on the same take",
  );
  const serial = native.send({ type: "resumeRecording", recordingId: id });
  const continued = await native.wait(
    durable,
    "Native process commits fresh tracks",
    serial,
  );
  const fresh = continued.recorder.status.sources.map((t) => t.trackId);
  assert(fresh.every((id) => !before.recording.trackIds.includes(id)));
  return { before, fresh };
}
function verifyResumedNative({ before, fresh }, actual) {
  assert.equal(actual.recording.recordingId, before.recording.recordingId);
  assert.equal(actual.recording.participantId, before.recording.participantId);
  assert.deepEqual(actual.recording.trackIds, [
    ...before.recording.trackIds,
    ...fresh,
  ]);
  assert.equal(actual.complete, false);
  verifyResumedSegments(before, actual);
  for (const track of fresh)
    assert(actual.segments.some((segment) => segment.trackId === track));
}
async function nativeToWeb() {
  await browser.open(origin);
  await webSources();
  await browser.act(
    "s.roomName='Fresh native originals';await s.createRoom();",
  );
  await browser.wait("s.room.connected", "Web host room");
  const webHost = await browser.read("s.room.credentials.participantId");
  native = new Native(join(root, "native-source"), "manual");
  await native.wait(
    (s) => s.archive.available && !s.busy,
    "native archive selected",
  );
  native.send({ type: "join", link: await browser.read("s.invitation()") });
  await native.wait(nativeReady, "both actual recorders ready");
  await direct(native);
  const sourceId = native.latest.participantId,
    key = native.latest.active.key;
  const credentials = await saved(native, key);
  await browser.act("wire.pause=true;await s.record();");
  const started = await native.wait(
    (s) => s.recorder.phase === "recording",
    "native capture started",
  );
  const id = started.recorder.recordingId;
  await browser.wait(
    `s.recording?.meta.recordingId===${JSON.stringify(id)}`,
    "Web host captures the same take",
  );
  if (restartNative) {
    const expected = await restartNativeCapture(id, key);
    await browser.act("wire.pause=false; await s.record();");
    await native.wait(
      (s) => s.recorder.status?.state === "partial",
      "Resumed native guest joins the shared stop",
    );
    await native.wait(
      (s) => s.links.some((link) => link.archiveDone),
      "Web host acknowledged the expanded archive",
    );
    await browser.wait(
      `!s.recording && s.library.some(item=>item.recording.recordingId===${JSON.stringify(id)} && item.recording.participantId===${JSON.stringify(sourceId)})`,
      "Web host receives both native capture intervals",
    );
    verifyResumedNative(
      expected,
      await browser.read(
        `await s.store.scan(${JSON.stringify(id)},${JSON.stringify(sourceId)})`,
      ),
    );
    cases.push({ nativeRole: "guest", take: id, earlierAndNewOriginals: true });
    await native.close();
    await browser.act("await s.leave(true);");
    return;
  }
  if (restartWeb) {
    const expected = await restartWebCapture(id, webHost);
    await browser.act("await s.record();");
    await native.wait(
      (s) => s.recorder.status?.state === "saved",
      "Native guest finalizes across Web host restart",
    );
    await browser.wait(
      `!s.recording && s.library.some(item=>item.recording.recordingId===${JSON.stringify(id)} && item.recording.participantId===${JSON.stringify(sourceId)} && item.complete)`,
      "Reopened Web host receives the uninterrupted native originals",
    );
    verifyResumedOriginals(
      expected,
      await browser.read(
        `await s.store.scan(${JSON.stringify(id)},${JSON.stringify(webHost)})`,
      ),
    );
    cases.push({ browserRole: "host", take: id, earlierAndNewOriginals: true });
    await native.close();
    await browser.act("await s.leave(true);");
    return;
  }
  let removed = [];
  let added;
  let switched;
  if (switchNativeSources) {
    switched = await switchNativeInputs(native, id);
  } else if (addNativeSources) {
    added = await addNativeInputs(native, id);
  } else if (removeNativeSources) {
    removed = await removeNativeInputs(native, id);
  } else {
    await delay(3500);
  }
  assert.equal(
    await browser.read("wire.incoming.filter(m=>m.type==='offer').length"),
    0,
    "active capture must never offer a mutable inventory",
  );
  await browser.act("await s.record();");
  const finished = await native.wait(
    (s) =>
      s.recorder.phase === "finished" && s.recorder.status.state === "saved",
    "native actual capture finalization",
  );
  if (removeAllNativeSources)
    assert.equal(finished.recorder.sourceReady, false);
  await browser.wait(
    "wire.held",
    "automatic offer after capture completion, partial RTC transfer",
  );
  const hostCapture = await browser.act(
    `return await s.store.scan(${JSON.stringify(id)},${JSON.stringify(webHost)});`,
  );
  assert.equal(hostCapture.complete, true, JSON.stringify(hostCapture.issues));
  assert.equal(hostCapture.tracks.length, 2);
  const partial = await browser.act(
    `return await s.store.scan(${JSON.stringify(id)},${JSON.stringify(sourceId)});`,
  );
  assert.equal(partial.segments.length, 1);
  assert.equal(partial.complete, false);
  assert.deepEqual(
    await receipts(native, id, sourceId),
    [],
    "no target receipt before the final ACK",
  );
  const originals = await manifest(native, id, sourceId);
  assert(
    originals.some((f) => f.path.endsWith(".mp4")) &&
      originals.some((f) => f.path.endsWith(".wav")),
  );
  await stop(native.child);
  await browser.wait(
    "s.mesh.remotes.size===0",
    "Web host observes native sender process stop",
  );
  const local = await report(native, id, sourceId);
  assert.equal(local.complete, true, JSON.stringify(local.issues));
  assert.equal(
    local.tracks.length,
    addNativeSources || switchNativeSources ? 5 : 3,
  );
  if (added) verifyAddedWindows(local, added);
  if (switched) verifySwitchedWindows(local, switched);
  if (removeNativeSources) verifyRemovedWindows(local, removed);
  await browser.act("wire.pause=false;");
  native = new Native(native.directory, "reopen");
  native.send({ type: "resume", key });
  await native.wait(
    (s) => s.connected && s.participantId === sourceId,
    "source identity after process restart",
  );
  await direct(native);
  await native.wait(
    (s) => s.links.some((l) => l.archiveStatus.includes("Keine ausstehenden")),
    "new capture durable target receipt",
  );
  assert.equal((await saved(native, key)).hash, credentials.hash);
  const sourceReceipts = await receipts(native, id, sourceId);
  assert.equal(sourceReceipts.length, 1);
  assert.equal(sourceReceipts[0].complete, true);
  assert.equal(sourceReceipts[0].destinationId, webHost);
  const received = await browser.act(`
    const inv=await s.store.scan(${JSON.stringify(id)},${JSON.stringify(sourceId)});
    const t=[...s.transfer.transfers.values()].find(t=>t.recording.recordingId===inv.recording.recordingId&&t.state==='done');
    const files=[];for(const f of t.files){const b=await s.store.fileBytes(inv.recording,f.path);const h=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b)),n=>n.toString(16).padStart(2,'0')).join('');files.push({path:f.path,bytes:b.byteLength,hash:h});}
    const outgoing=wire.outgoing.filter(m=>m.id===t.id);
    return {inventory:inv,files,get:outgoing.filter(m=>m.type==='get').length,stored:outgoing.filter(m=>m.type==='stored').length,complete:outgoing.filter(m=>m.type==='complete').length,offers:wire.incoming.filter(m=>m.type==='offer').length};
  `);
  assert.equal(
    received.inventory.complete,
    true,
    JSON.stringify(received.inventory.issues),
  );
  assert.deepEqual(
    received.inventory.recording.trackWindows,
    local.recording.trackWindows,
  );
  assert.deepEqual(
    received.files.sort((a, b) => a.path.localeCompare(b.path)),
    originals,
  );
  assert(received.get > 0 && received.get < received.files.length);
  assert.equal(received.stored, received.files.length);
  assert.equal(received.complete, 1);
  assert.deepEqual(
    await manifest(native, id, sourceId),
    originals,
    "native originals unchanged after ACK",
  );
  const decoded = await browser.act(`
    const m=await import(${JSON.stringify(mediabunnyUrl)}),inv=await s.store.scan(${JSON.stringify(id)},${JSON.stringify(sourceId)});
    let frames=0,audioFrames=0,audioValues=0;
    for(const track of inv.tracks){
      const segs=inv.segments.filter(x=>x.trackId===track.trackId).sort((a,b)=>a.sequence-b.sequence);let offset=0,trackFrames=0;
      for(const segment of segs){const b=await s.store.segmentBytes(segment);
        if(track.kind==='video'){
          const input=new m.Input({source:new m.BufferSource(new Uint8Array(b)),formats:m.ALL_FORMATS});
          try{const video=await input.getPrimaryVideoTrack();if(video.codec!=='avc')throw Error('AVC expected');
            const canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d',{willReadFrequently:true});let count=0,time=0;
            for await(const sample of new m.VideoSampleSink(video).samples()){
              if(sample.displayWidth!==320||sample.displayHeight!==180||Math.round(sample.timestamp*1e6)!==time)throw Error('video layout/time');
              sample.draw(ctx,0,0);const pixel=ctx.getImageData(4,4,1,1).data,luma=track.trackId===${JSON.stringify(switched?.camera[1] ?? null)}?255:Math.round(((32+3*(trackFrames%60)-16)*255)/219);
              if([...pixel].slice(0,3).some(v=>Math.abs(v-luma)>12)||pixel[3]!==255)throw Error('video content');
              time+=Math.round(sample.duration*1e6);sample.close();count++;frames++;trackFrames++;
            }
            if(count!==segment.frameCount||time!==segment.mediaDurationUs)throw Error('video count/duration');
          }finally{input.dispose();}
        }else{
          const view=new DataView(b),channels=track.channels;if(view.getUint32(4,true)+8!==b.byteLength||view.getUint16(20,true)!==3||view.getUint16(22,true)!==channels||view.getUint32(24,true)!==track.sampleRate)throw Error('WAV format');
          let at=12,data;while(at+8<=b.byteLength){const size=view.getUint32(at+4,true),name=String.fromCharCode(...new Uint8Array(b,at,4));if(name==='data')data=new DataView(b,at+8,size);at+=8+size+(size%2);}
          if(!data||data.byteLength!==segment.sampleCount*channels*4||at!==b.byteLength)throw Error('WAV length');
          for(let n=0;n<segment.sampleCount;n++){const value=((offset+n)%257)/256-.5;if(data.getFloat32(n*channels*4,true)!==value)throw Error('PCM value');if(channels===2&&data.getFloat32((n*2+1)*4,true)!==-value*.5)throw Error('PCM channel');}
          offset+=segment.sampleCount;audioFrames+=segment.sampleCount;audioValues+=segment.sampleCount*channels;
        }
      }
    }
    return {frames,audioFrames,audioValues};
  `);
  assert(decoded.frames >= 60 && decoded.audioFrames > 100_000);
  native.send({ type: "syncArchive" });
  await delay(1500);
  assert.equal(
    await browser.read("wire.incoming.filter(m=>m.type==='offer').length"),
    received.offers,
    "receipt suppresses another completed-capture offer",
  );
  assert.equal(native.latest.recorder.phase, "idle");
  assert.equal(
    (await readdir(join(native.directory, "archive", "local"))).length,
    1,
    "resuming completed take cannot capture again",
  );
  cases.push({
    case: switchNativeSources
      ? "Windows guest switches camera and microphone during the same take; all five tracks verify at the Web host"
      : addNativeSources
        ? "Windows guest adds camera and microphone during the take; five tracks verify at the Web host"
        : removeAllNativeSources
          ? "All native sources removed while the Web host continues; three verified tracks delivered"
          : removeNativeSources
            ? "Native camera and microphone removed during one take; three verified tracks delivered to the Web host"
            : "fresh native MP4 + two WAV tracks -> actual Web host, process stop/resume",
    tracks: local.tracks.length,
    segments: local.segments.length,
    files: received.files.length,
    requestedAfterRestart: received.get,
    reusedAfterRestart: received.files.length - received.get,
    finalAck: received.complete,
    originalsRetained: true,
    hostCaptureTracks: hostCapture.tracks.length,
    ...decoded,
  });
  console.log(JSON.stringify(cases.at(-1)));
  await native.close();
  await browser.act("await s.leave(true);");
}
async function webToNative() {
  // Actual Web recorder and AutomaticSync -> native receiver.
  const nativeLayout = changeSources ? "audio-only" : "mixed";
  native = new Native(join(root, "native-target"), "create", nativeLayout);
  await native.wait(
    (s) => s.connected && s.clock.synchronized,
    "native host creates room",
  );
  const targetId = native.latest.participantId,
    targetKey = native.latest.active.key;
  const targetCredentials = await saved(native, targetKey);
  await browser.open(origin);
  await webSources();
  await browser.act(
    `s.invite=${JSON.stringify(targetCredentials.value.credentials.inviteToken)};await s.joinRoom();`,
  );
  await native.wait(nativeReady, "both opposite-role recorders ready");
  await direct(native);
  const webId = await browser.read("s.room.credentials.participantId");
  await browser.act(`
    const allowed=s.transfer.canTransfer.bind(s.transfer);
    s.transfer.canTransfer=peerId=>allowed(peerId)&&!(wire.pause&&wire.firstMediaReceipt);
    wire.pause=true;
    // Here incoming native ACKs gate the real Web sender after one media receipt.
    const attach=channel=>channel.addEventListener('message',e=>{const m=JSON.parse(e.data),t=s.transfer.transfers.get(m.id);if(m.type==='stored'&&t?.files[m.index]?.path.endsWith('.segment.json'))wire.firstMediaReceipt=true;if(m.type==='get'&&wire.pause&&wire.firstMediaReceipt)wire.held=true;},{capture:true});
    attach([...s.mesh.remotes.values()][0].control);s.mesh.addEventListener('channel',e=>{if(e.detail.channel.label==='localtake-control')attach(e.detail.channel);});
  `);
  native.send({ type: "prepare", commandId: randomUUID() });
  const second = await native.wait(
    (s) => s.recorder.phase === "recording",
    "opposite-role native capture start",
  );
  const secondId = second.recorder.recordingId;
  await browser.wait(
    `s.recording?.meta.recordingId===${JSON.stringify(secondId)}&&s.recording.sourcesEditable`,
    "actual Web guest capture",
  );
  if (restartNative) {
    const expected = await restartNativeCapture(secondId, targetKey);
    await browser.act("wire.pause=false;");
    native.send({
      type: "stop",
      commandId: randomUUID(),
      recordingId: secondId,
    });
    await native.wait(
      (s) => s.recorder.status?.state === "partial",
      "Resumed native host joins the shared stop",
    );
    await browser.wait(
      `s.sync.items.some(item=>item.state==='done' && item.inventory.recording.recordingId===${JSON.stringify(secondId)} && item.inventory.complete)`,
      "Resumed native host acknowledges the uninterrupted Web originals",
    );
    await native.close();
    verifyResumedNative(expected, await report(native, secondId, targetId));
    assert.equal((await report(native, secondId, webId)).complete, true);
    cases.push({
      nativeRole: "host",
      take: secondId,
      earlierAndNewOriginals: true,
    });
    return;
  }
  if (restartWeb) {
    const expected = await restartWebCapture(secondId, webId);
    native.send({
      type: "stop",
      commandId: randomUUID(),
      recordingId: secondId,
    });
    await native.wait(
      (s) => s.recorder.status?.state === "saved",
      "Native host finalizes across Web guest restart",
    );
    await browser.wait(
      `s.sync.items.some(item=>item.state==='done' && item.inventory.recording.recordingId===${JSON.stringify(secondId)})`,
      "Reopened Web guest receives the native archive acknowledgement",
    );
    await native.close();
    verifyResumedOriginals(expected, await report(native, secondId, webId));
    cases.push({
      browserRole: "guest",
      take: secondId,
      earlierAndNewOriginals: true,
    });
    return;
  }
  let addedTrack;
  let removed = [];
  let added;
  let switched;
  if (switchNativeSources) {
    switched = await switchNativeInputs(native, secondId);
  } else if (addNativeSources) {
    added = await addNativeInputs(native, secondId);
  } else if (removeNativeSources) {
    removed = await removeNativeInputs(native, secondId);
  } else if (changeSources) {
    await syntheticReplacementDevices(browser);
    await browser.act("await s.add('audio','extra-audio');");
    addedTrack = await browser.read(
      "s.capture.sources.find(x=>x.settings.deviceId==='extra-audio').id",
    );
    await browser.wait(
      `s.recording.status.sources.some(x=>x.trackId===${JSON.stringify(addedTrack)}&&x.segments>0)`,
      "Web microphone added to the active mixed-platform take",
    );
    await browser.act(`s.removeSource(${JSON.stringify(addedTrack)});`);
  } else {
    await delay(3500);
  }
  assert.equal(
    await browser.read("wire.outgoing.filter(m=>m.type==='offer').length"),
    0,
    "Web capture must finish before offering originals",
  );
  native.send({ type: "stop", commandId: randomUUID(), recordingId: secondId });
  const finished = await native.wait(
    (s) =>
      s.recorder.phase === "finished" && s.recorder.status.state === "saved",
    "native host capture joined",
  );
  if (removeAllNativeSources)
    assert.equal(finished.recorder.sourceReady, false);
  await browser.wait(
    "wire.held",
    "Web AutomaticSync pauses after actual durable native media ACK",
  );
  const webOriginals = await browser.act(`
    const inv=await s.store.scan(${JSON.stringify(secondId)},${JSON.stringify(webId)});
    const t=[...s.transfer.transfers.values()].find(t=>t.recording.recordingId===inv.recording.recordingId&&t.direction==='send');
    return {inventory:inv,files:t.files};
  `);
  assert.equal(
    webOriginals.inventory.complete,
    true,
    JSON.stringify(webOriginals.inventory.issues),
  );
  assert.equal(webOriginals.inventory.tracks.length, changeSources ? 3 : 2);
  const windows = webOriginals.inventory.recording.trackWindows;
  if (changeSources) {
    assert.equal(windows.length, 1);
    assert.equal(windows[0].trackId, addedTrack);
    assert(windows[0].stopMs > windows[0].startMs);
  }
  assert.deepEqual(await receipts(native, secondId, webId, "received"), []);
  await stop(native.child);
  await browser.wait(
    "s.mesh.remotes.size===0",
    "Web sender sees native receiver process stop",
  );
  const partialTarget = await report(native, secondId, webId);
  assert.equal(partialTarget.segments.length, 1);
  assert.equal(partialTarget.complete, false);
  await browser.act("wire.pause=false;");
  native = new Native(native.directory, "reopen", nativeLayout);
  native.send({ type: "resume", key: targetKey });
  await native.wait(
    (s) => s.connected && s.participantId === targetId,
    "receiver identity resumes",
  );
  await direct(native);
  await browser.wait(
    "s.sync.items.some(i=>i.state==='done')",
    "actual Web AutomaticSync final receipt",
  );
  await native.close();
  const target = await report(native, secondId, webId);
  assert.equal(target.complete, true, JSON.stringify(target.issues));
  assert.equal(target.coverageVerified, true);
  assert.deepEqual(target.recording.trackWindows, windows);
  const nativeHostCapture = await report(native, secondId, targetId);
  assert.equal(
    nativeHostCapture.complete,
    true,
    JSON.stringify(nativeHostCapture.issues),
  );
  assert.equal(
    nativeHostCapture.tracks.length,
    changeSources ? 2 : addNativeSources || switchNativeSources ? 5 : 3,
  );
  if (added) verifyAddedWindows(nativeHostCapture, added);
  if (switched) verifySwitchedWindows(nativeHostCapture, switched);
  if (removeNativeSources) verifyRemovedWindows(nativeHostCapture, removed);
  assert.deepEqual(
    target.segments.map((s) => s.sha256).sort(),
    webOriginals.inventory.segments.map((s) => s.sha256).sort(),
  );
  assert.deepEqual(
    await manifest(native, secondId, webId),
    webOriginals.files.slice().sort((a, b) => a.path.localeCompare(b.path)),
  );
  const targetReceipts = await receipts(native, secondId, webId, "received");
  assert.equal(targetReceipts.length, 1);
  assert.equal(targetReceipts[0].complete, true);
  const webReceipt = await browser.act(`
    const item=s.sync.items.find(i=>i.state==='done'),t=s.transfer.transfers.get(item.transferId),msgs=wire.incoming.filter(m=>m.id===t.id);
    let remaining=0;try{remaining=(await s.store.scan(item.inventory.recording.recordingId,item.inventory.recording.participantId)).segments.length;}catch(e){if(e.name!=='NotFoundError')throw e;}
    return {files:t.count,get:msgs.filter(m=>m.type==='get').length,stored:msgs.filter(m=>m.type==='stored').length,complete:msgs.filter(m=>m.type==='complete').length,receipt:!!await s.store.transferReceipt(item.inventory,${JSON.stringify(targetId)},item.fingerprint),remaining};
  `);
  assert(webReceipt.receipt);
  assert.equal(webReceipt.complete, 1);
  assert.equal(webReceipt.stored, webReceipt.files);
  assert(webReceipt.get > 0 && webReceipt.get < webReceipt.files);
  assert.equal(webReceipt.remaining, 0);
  assert.equal((await saved(native, targetKey)).hash, targetCredentials.hash);
  const targetMedia = target.segments.map((segment) => ({
    segment,
    track: target.tracks.find((t) => t.trackId === segment.trackId),
    url: `/@fs/${join(native.directory, "archive", "local", secondId, webId, "tracks", segment.trackId, segment.epochId, segment.fileName).replaceAll("\\", "/")}`,
  }));
  // Reopen the actual native destination files after the receiver has joined.
  // This independently checks the Web-produced MP4s and every finite WAV value.
  const webDecoded = await browser.act(`
    const m=await import(${JSON.stringify(mediabunnyUrl)});let frames=0,audioFrames=0,audioValues=0,peak=0,maxContainerDurationErrorUs=0;const videoTimeResolutions=[];
    for(const {segment,track,url} of ${JSON.stringify(targetMedia)}){
      const response=await fetch(url);if(!response.ok)throw Error('destination media unavailable');const b=await response.arrayBuffer();
      if(b.byteLength!==segment.byteLength)throw Error('destination size');
      if(track.kind==='video'){
        const input=new m.Input({source:new m.BufferSource(new Uint8Array(b)),formats:m.ALL_FORMATS});
        try{const video=await input.getPrimaryVideoTrack();if(video.codec!=='avc')throw Error('Web AVC expected');
          const resolution=await video.getTimeResolution();if(!Number.isFinite(resolution)||resolution<=0)throw Error('Web MP4 time resolution');
          if(!videoTimeResolutions.includes(resolution))videoTimeResolutions.push(resolution);
          // The Web muxer chooses its own integer media timescale. Metadata is
          // in microseconds, so permit one actual container tick plus rounding.
          const toleranceUs=Math.ceil(1e6/resolution)+2;
          const canvas=new OffscreenCanvas(track.width,track.height),ctx=canvas.getContext('2d',{willReadFrequently:true});let count=0,end=0;
          for await(const sample of new m.VideoSampleSink(video).samples()){
            const at=Math.round(sample.timestamp*1e6);if(sample.displayWidth!==track.width||sample.displayHeight!==track.height||Math.abs(at-end)>2)throw Error('Web video layout/time');
            sample.draw(ctx,0,0);const pixel=ctx.getImageData(4,4,1,1).data;
            if([36,35,81].some((v,c)=>Math.abs(pixel[c]-v)>15)||pixel[3]!==255)throw Error('Web synthetic video content');
            end=at+Math.round(sample.duration*1e6);sample.close();count++;frames++;
          }
          const difference=Math.abs(end-segment.mediaDurationUs);maxContainerDurationErrorUs=Math.max(maxContainerDurationErrorUs,difference);
          if(count!==segment.frameCount||difference>toleranceUs)throw Error('Web video count/duration');
        }finally{input.dispose();}
      }else{
        const v=new DataView(b),channels=track.channels,count=segment.sampleCount;
        if(v.getUint32(4,true)+8!==b.byteLength||v.getUint16(20,true)!==3||v.getUint16(22,true)!==channels||v.getUint32(24,true)!==track.sampleRate||v.getUint32(44,true)!==count||v.getUint32(52,true)!==count*channels*4||b.byteLength!==56+count*channels*4)throw Error('Web WAV header/count');
        for(let i=0;i<count*channels;i++){const n=v.getFloat32(56+i*4,true);if(!Number.isFinite(n)||Math.abs(n)>.081)throw Error('Web WAV value');peak=Math.max(peak,Math.abs(n));}
        audioFrames+=count;audioValues+=count*channels;
      }
    }
    if(peak<.05)throw Error('Web synthetic oscillator missing');return{frames,audioFrames,audioValues,peak,videoTimeResolutions,maxContainerDurationErrorUs};
  `);
  assert(webDecoded.frames >= 60 && webDecoded.audioFrames > 100_000);
  cases.push({
    case: switchNativeSources
      ? "Windows host switches camera and microphone during the same take and receives the complete Web original"
      : addNativeSources
        ? "Windows host adds camera and microphone during the take and receives the complete Web original"
        : removeAllNativeSources
          ? "Native host removes all inputs; Web recording and original delivery succeed"
          : removeNativeSources
            ? "Native host retires capture inputs during the take and receives the complete Web original"
            : changeSources
              ? "Web MP4 and WAVs (including an in-take microphone) -> native host with interrupted and resumed delivery"
              : "fresh Web MP4 + WAV -> actual native host, receiver process stop/resume",
    tracks: target.tracks.length,
    segments: target.segments.length,
    files: webReceipt.files,
    requestedAfterRestart: webReceipt.get,
    reusedAfterRestart: webReceipt.files - webReceipt.get,
    finalAck: webReceipt.complete,
    sourceReceipt: true,
    sourceRetiredAfterAck: true,
    hostCaptureTracks: nativeHostCapture.tracks.length,
    ...webDecoded,
  });
  console.log(JSON.stringify(cases.at(-1)));
}
try {
  await startServices();
  await browser.start();
  if (!changeSources) await nativeToWeb();
  await webToNative();
  assert.deepEqual(browser.failures, []);
} finally {
  const cleanup = await Promise.allSettled([
    browser.stop(),
    ...[...children].map(stop),
  ]);
  console.log("Disposable synthetic profiles retained: " + root);
  for (const r of cleanup) if (r.status === "rejected") throw r.reason;
  assert.equal(children.size, 0);
  assert(
    !browser.child ||
      browser.child.exitCode !== null ||
      browser.child.signalCode !== null,
  );
  console.log("Owned processes remaining: 0");
}
const result = {
  root,
  browser: browser.version,
  cases,
  unhandledOrCsp: browser.failures.length,
  remainingOwnedChildren: children.size,
  devicesOpened: false,
  scope: restartNative
    ? "Loopback Windows/Web rooms in both host roles. Native process restart, continuation and transfer of originals from both processes. Synthetic media only."
    : restartWeb
      ? "Loopback Windows/Web rooms in both host roles. Browser process restart, continuation and transfer of originals from both processes. Synthetic media only."
      : switchNativeSources
        ? "Loopback Windows/Web rooms in both host roles. In-take native camera/microphone switches, failed and cancelled replacements, covered track windows, independent decode and resumable transfer. Synthetic media only."
        : addNativeSources
          ? "Loopback Windows/Web rooms in both host roles with synthetic in-take native camera and microphone additions and unsuccessful/cancelled preparation. Original transfer resumes after native process restart."
          : removeNativeSources
            ? "Loopback rooms with synthetic native and Web recorders in both host roles. Native camera and microphone retire during capture. Original transfers resume after the native process restarts. Synthetic devices only."
            : changeSources
              ? "Loopback room with native synthetic audio host and Web canvas/oscillator guest. Microphone added and removed in the take. RTC delivery resumes after the native receiver restarts. Live paused, export deferred, synthetic devices only."
              : "actual loopback HTTP/WS clock/auth/room + production native/Vue recorders, file storage, AutomaticSync and RTC originals; paced synthetic native 320x180 NV12/44.1k stereo/48k mono, Web canvas/oscillator; live paused/inactive slots; automatic export deferred; no sensor, TLS, physical timing, mobile or full parity proof",
};
await writeFile(
  join(root, "result.json"),
  JSON.stringify(result, null, 2) + "\n",
);
console.log(JSON.stringify(result, null, 2));
