// Actual Rust file worker + actual Web TransferManager/AutomaticSync. NDJSON
// forwards the existing channel messages; this is not an RTC/room/UI proof.
// All files, identities, Canvas/PCM sources and browser profiles are synthetic.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readFile, readdir } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";

const root = await mkdtemp(join(tmpdir(), "localtake-native-transfer-"));
const children = new Set(),
  extension = process.platform === "win32" ? ".exe" : "";
const binary = resolve(`target/debug/examples/archive_probe${extension}`);
const browser = new TestBrowser(join(root, "web"));
await mkdir(browser.profile);
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
function launch(file, args = [], env = process.env, pipe = false) {
  const child = spawn(file, args, {
    env,
    windowsHide: true,
    stdio: [pipe ? "pipe" : "ignore", pipe ? "pipe" : "ignore", "pipe"],
  });
  children.add(child);
  child.once("exit", () => children.delete(child));
  child.on("error", () => {});
  child.stdin?.on("error", () => {});
  child.errors = "";
  child.stderr.on(
    "data",
    (b) => (child.errors = (child.errors + b).slice(-2000)),
  );
  return child;
}
async function stop(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const exit = once(child, "exit");
  child.kill();
  await exit;
}
async function port() {
  const server = createServer();
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const value = server.address().port;
  await new Promise((r) => server.close(r));
  return value;
}
async function ready(url, child) {
  for (let i = 0; i < 150; i++) {
    assert.equal(child.exitCode, null, child.errors);
    try {
      if ((await fetch(url, { signal: AbortSignal.timeout(1000) })).ok) return;
    } catch {}
    await delay(200);
  }
  throw new Error("owned service readiness deadline");
}
class Probe {
  constructor(directory, env = process.env) {
    this.child = launch(binary, [directory], env, true);
    this.events = [];
    createInterface({ input: this.child.stdout }).on("line", (line) =>
      this.events.push(JSON.parse(line)),
    );
  }
  send(command) {
    const after = this.events.length;
    this.child.stdin.write(JSON.stringify(command) + "\n");
    return after;
  }
  async wait(predicate, after = 0) {
    const until = Date.now() + 45000;
    while (Date.now() < until) {
      const event = this.events
        .slice(after)
        .find((e) =>
          typeof predicate === "function"
            ? predicate(e)
            : e.event === predicate,
        );
      if (event) return event;
      if (this.child.exitCode !== null || this.child.signalCode !== null)
        throw new Error("native worker stopped: " + this.child.errors);
      await delay(10);
    }
    throw new Error("native worker event deadline");
  }
  async request(command, event) {
    return this.wait(event, this.send(command));
  }
  async close() {
    const exit = once(this.child, "exit");
    await this.request({ type: "close" }, "closed");
    const [code] = await exit;
    assert.equal(code, 0, this.child.errors);
  }
}
function metadata() {
  const now = new Date().toISOString(),
    audio = randomUUID(),
    video = randomUUID();
  const recording = {
    formatVersion: 1,
    recordingId: randomUUID(),
    participantId: randomUUID(),
    participantName: "Synthetic source",
    createdAt: now,
    appVersion: "native-transfer-test",
    trackIds: [audio, video],
    roomId: randomUUID(),
    sessionName: "Native worker interoperability",
    sessionStartedAt: now,
    purpose: "recording",
  };
  const track = (id, kind) => ({
    formatVersion: 1,
    trackId: id,
    epochId: randomUUID(),
    label: "Synthetic " + kind,
    kind,
    codec: kind === "audio" ? "pcm-f32" : "avc",
    ...(kind === "audio"
      ? { sampleRate: 48000, channels: 2 }
      : { width: 320, height: 180, frameRate: 30, bitrate: 2000000 }),
    localStartMs: 0,
    clock: {
      id: randomUUID(),
      epoch: "synthetic-clock",
      localMs: 0,
      offsetMs: 0,
      drift: 1,
      uncertaintyMs: 0.1,
      samples: 8,
    },
    settings: { synthetic: true },
  });
  return {
    recording,
    audio: track(audio, "audio"),
    video: track(video, "video"),
  };
}
function pcm(frames, start = 0) {
  const bytes = Buffer.alloc(frames * 8);
  for (let i = 0; i < frames; i++)
    for (let c = 0; c < 2; c++)
      bytes.writeFloatLE(
        Math.sin((2 * Math.PI * (c ? 880 : 660) * (start + i)) / 48000) * 0.25,
        i * 8 + c * 4,
      );
  return bytes;
}
async function audio(probe, track, sequence, start, bytes) {
  await probe.request(
    {
      type: "audio.begin",
      trackId: track.trackId,
      sequence,
      sampleStart: start,
    },
    "audio.begin",
  );
  for (let offset = 0; offset < bytes.length; offset += 16384)
    await probe.request(
      {
        type: "audio.data",
        data: bytes.subarray(offset, offset + 16384).toString("base64"),
      },
      "audio.data",
    );
  return (await probe.request({ type: "audio.finish" }, "committed")).segment;
}
async function manifest(directory, relative = "") {
  const output = [];
  for (const entry of await readdir(join(directory, relative), {
    withFileTypes: true,
  })) {
    const path = relative ? relative + "/" + entry.name : entry.name;
    if (entry.isDirectory()) output.push(...(await manifest(directory, path)));
    else if (
      entry.isFile() &&
      path.startsWith("local/") &&
      !entry.name.startsWith(".") &&
      !entry.name.endsWith(".lock")
    )
      output.push([
        path,
        (await readFile(join(directory, path))).toString("base64"),
      ]);
  }
  return output;
}
async function report(probe, r) {
  return (
    await probe.request(
      {
        type: "report",
        recordingId: r.recordingId,
        participantId: r.participantId,
      },
      "report",
    )
  ).report;
}
async function bootstrap(data, files, rootName, destinationId, seed = true) {
  return browser.act(`
 const root=await(await navigator.storage.getDirectory()).getDirectoryHandle(${JSON.stringify(rootName)},{create:true});
 for(const [path,value]of ${JSON.stringify(seed ? files : [])}){const parts=path.split('/');let dir=root;for(const part of parts.slice(0,-1))dir=await dir.getDirectoryHandle(part,{create:true});const writer=await(await dir.getFileHandle(parts.at(-1),{create:true})).createWritable();await writer.write(Uint8Array.from(atob(value),c=>c.charCodeAt(0)));await writer.close();}
 const {LocalStore}=await import('/src/storage/store.ts');const {TransferManager}=await import('/src/transfer/manager.ts');const {AutomaticSync}=await import('/src/transfer/sync.ts');
 const store=new LocalStore(root),recording=${JSON.stringify(data.recording)},destination=${JSON.stringify(destinationId)},queue=[],received=[];
 class Channel extends EventTarget{constructor(label){super();this.label=label;this.readyState='open';this.bufferedAmount=0;}send(data){if(typeof data==='string')queue.push({channel:this.label,data});else{const bytes=new Uint8Array(data);let encoded='';for(let i=0;i<bytes.length;i+=8192)encoded+=String.fromCharCode(...bytes.subarray(i,i+8192));queue.push({channel:this.label,bytes:btoa(encoded)});}}}
 const mesh=new EventTarget();mesh.remotes=new Map();const remote={id:destination,pc:{sctp:{maxMessageSize:16384}},control:new Channel('localtake-control'),files:new Channel('localtake-files')};mesh.remotes.set(destination,remote);
 const transfer=new TransferManager(mesh,()=>true);for(const channel of [remote.control,remote.files])mesh.dispatchEvent(new CustomEvent('channel',{detail:{remote,channel}}));
 const library=await store.list();const sync=new AutomaticSync(transfer,()=>({roomId:recording.roomId,selfId:recording.participantId,destinationId:destination,store,library,canWork:true,destinationReady:true}));
 globalThis.wire={root,store,recording,library,queue,received,remote,transfer,sync};await sync.refresh();await sync.tick();
 return {library:library.map(i=>({complete:i.complete,coverage:i.coverageVerified,transferredTo:i.transferredTo,segments:i.segments.length,issues:i.issues})),items:sync.items.map(i=>i.state)};
 `);
}
async function sourcePresent() {
  return browser.act(
    `try{const i=await wire.store.scan(wire.recording.recordingId,wire.recording.participantId);return {segments:i.segments.length,complete:i.complete};}catch{return null;}`,
  );
}
async function openReceiver(
  directory,
  data,
  destinationId,
  pause,
  pauseCount = 1,
) {
  const probe = new Probe(
    directory,
    pause
      ? {
          ...process.env,
          LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: pause,
          LOCALTAKE_ARCHIVE_PROBE_PAUSE_COUNT: String(pauseCount),
        }
      : process.env,
  );
  await probe.wait("ready");
  await probe.request(
    {
      type: "receive.context",
      context: {
        roomId: data.recording.roomId,
        sourceId: data.recording.participantId,
        destinationId,
      },
    },
    "receive.ready",
  );
  return probe;
}
async function bridge(probe, { pause } = {}) {
  const stats = {
    get: [],
    stored: [],
    reused: [],
    complete: false,
  };
  async function apply(command) {
    const after = probe.send(command);
    const event = await probe.wait(
      (e) =>
        e.event === "receive" ||
        (pause && e.event === "stage" && e.stage === pause && e.paused),
      after,
    );
    if (event.event === "stage") return { paused: true };
    const reply = event.reply;
    if (!reply) return {};
    if (reply.type === "get") stats.get.push(reply.index);
    if (reply.type === "stored") stats.stored.push(reply.index);
    if (reply.type === "stored" && command.type === "receive.advance")
      stats.reused.push(reply.index);
    if (reply.type === "complete") stats.complete = true;
    await browser.act(
      `wire.received.push(${JSON.stringify(reply)});wire.remote.control.dispatchEvent(new MessageEvent('message',{data:${JSON.stringify(JSON.stringify(reply))}}));`,
    );
    return { reply };
  }
  async function advance() {
    for (;;) {
      const result = await apply({ type: "receive.advance" });
      if (result.paused) return true;
      if (result.reply?.type !== "stored") return false;
    }
  }
  const end = Date.now() + 90000;
  while (Date.now() < end) {
    const queued = await browser.act("return wire.queue.splice(0,8);");
    for (const message of queued) {
      const command = message.bytes
        ? { type: "receive.bytes", data: message.bytes }
        : {
            type:
              message.channel === "localtake-control"
                ? "receive.control"
                : "receive.marker",
            data: message.data,
          };
      const result = await apply(command);
      if (result.paused) return { ...stats, paused: true };
      if (
        result.reply?.type === "stored" ||
        (message.channel === "localtake-control" &&
          message.data &&
          JSON.parse(message.data).type === "offer-end")
      ) {
        if (await advance()) return { ...stats, paused: true };
      }
    }
    if (stats.complete) return stats;
    const state = await browser.read(
      "[...wire.transfer.transfers.values()].map(t=>({state:t.state,error:t.error}))",
    );
    assert(!state.some((t) => t.state === "error"), JSON.stringify(state));
    await delay(10);
  }
  throw new Error("wire integration deadline");
}
const cases = [];
try {
  const sp = await port(),
    vp = await port(),
    origin = `http://127.0.0.1:${vp}`;
  const env = {
    ...process.env,
    HOST: "127.0.0.1",
    PORT: String(sp),
    NODE_ENV: "development",
    PUBLIC_ORIGIN: origin,
    ROOM_SIGNING_SECRET: randomBytes(32).toString("hex"),
    TURN_ENABLED: "false",
    TURN_URLS: "",
    TURN_SHARED_SECRET: "",
    TELEMETRY_DIR: "",
    CLIENT_DIR: resolve("dist/client"),
  };
  const server = launch(
    resolve(`target/debug/localtake-server${extension}`),
    [],
    env,
  );
  await ready(`http://127.0.0.1:${sp}/healthz`, server);
  const vite = launch(
    process.execPath,
    [
      "node_modules/vite/bin/vite.js",
      "--config",
      "apps/client/vite.config.ts",
      "--host",
      "127.0.0.1",
      "--port",
      String(vp),
      "--strictPort",
    ],
    env,
  );
  await ready(origin, vite);
  await browser.start();
  await browser.open(origin);
  const encoded = await browser.act(
    `const packets=[],canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d');let description=null,failure=null;const encode=bytes=>{let s='';for(let i=0;i<bytes.length;i+=8192)s+=String.fromCharCode(...bytes.subarray(i,i+8192));return btoa(s)};const encoder=new VideoEncoder({output(chunk,meta){const b=new Uint8Array(chunk.byteLength);chunk.copyTo(b);packets.push({timestampUs:chunk.timestamp,key:chunk.type==='key',data:encode(b)});if(meta.decoderConfig?.description)description=encode(new Uint8Array(meta.decoderConfig.description));},error:e=>failure=e.message});let timestamp=0;const durations=Array.from({length:40},(_,i)=>[33333,50001,16667,50000][i%4]);try{encoder.configure({codec:'avc1.42001f',width:320,height:180,bitrate:2000000,framerate:30,latencyMode:'realtime',avc:{format:'avc'}});for(let i=0;i<40;i++){ctx.fillStyle=i%2?'#19a0dc':'#dc2814';ctx.fillRect(0,0,320,180);const frame=new VideoFrame(canvas,{timestamp,duration:durations[i]});encoder.encode(frame,{keyFrame:i===0});frame.close();timestamp+=durations[i];}await encoder.flush();if(failure)throw Error(failure);}finally{encoder.close();}if(!description||packets.length!==40)throw Error('synthetic AVC output missing');packets.forEach((p,i)=>p.durationUs=durations[i]);return {packets,description,duration:timestamp};`,
  );
  const data = metadata(),
    sourceDir = join(root, "source"),
    producer = new Probe(sourceDir);
  await producer.wait("ready");
  await producer.request(
    {
      type: "init",
      recording: data.recording,
      tracks: [data.audio, data.video],
    },
    "initialized",
  );
  const segments = [
    await audio(producer, data.audio, 0, 0, pcm(48000)),
    await audio(producer, data.audio, 1, 48000, pcm(24000, 48000)),
  ];
  await producer.request(
    {
      type: "video.begin",
      trackId: data.video.trackId,
      sequence: 0,
      mediaStartUs: 0,
      description: encoded.description,
    },
    "video.begin",
  );
  for (const packet of encoded.packets)
    await producer.request({ type: "video.packet", ...packet }, "video.packet");
  segments.push(
    (await producer.request({ type: "video.finish" }, "committed")).segment,
  );
  const completion = {
    formatVersion: 1,
    recordingId: data.recording.recordingId,
    participantId: data.recording.participantId,
    finishedAt: new Date().toISOString(),
    sources: [data.audio, data.video].map((t) => {
      const own = segments.filter((s) => s.trackId === t.trackId),
        seconds = own.reduce((n, s) => n + s.mediaDurationUs, 0) / 1e6;
      return {
        trackId: t.trackId,
        label: t.label,
        kind: t.kind,
        state: "saved",
        savedSeconds: seconds,
        capturedSeconds: seconds,
        bytes: own.reduce((n, s) => n + s.byteLength, 0),
        segments: own.length,
      };
    }),
    timing: { startMs: 0, stopMs: encoded.duration / 1000 },
  };
  const finished = await producer.request(
    { type: "finish", completion },
    "finished",
  );
  assert.equal(
    finished.report.complete,
    true,
    JSON.stringify(finished.report.issues),
  );
  assert.equal(finished.report.coverageVerified, true);
  await producer.close();
  const files = await manifest(sourceDir);
  assert.equal(files.length, 14);
  const destinationId = randomUUID();
  for (const pause of [
    null,
    "fileSynced",
    "filePublished",
    "inventoryPublished",
  ]) {
    const name = pause || "complete",
      rootName = "native-transfer-" + randomUUID(),
      directory = join(root, name);
    let state = await bootstrap(data, files, rootName, destinationId);
    assert.equal(state.library[0].complete, true);
    assert.equal(state.library[0].coverage, true);
    const offered = await browser.read(
      "wire.queue.filter(m=>m.channel==='localtake-control').flatMap(m=>JSON.parse(m.data).files??[])",
    );
    const mediaIndex = offered.findIndex((f) => f.path.endsWith(".wav"));
    assert(mediaIndex >= 0);
    let native = await openReceiver(
      directory,
      data,
      destinationId,
      pause,
      pause === "inventoryPublished" ? 1 : mediaIndex + 1,
    );
    let stats = await bridge(native, { pause });
    if (pause) {
      assert.equal(stats.paused, true);
      assert.equal(stats.complete, false);
      if (pause !== "inventoryPublished")
        assert(!stats.stored.includes(mediaIndex));
      const mediaPath = join(
        directory,
        "local",
        data.recording.recordingId,
        data.recording.participantId,
        offered[mediaIndex].path,
      );
      if (pause === "filePublished")
        assert.equal(
          digest(await readFile(mediaPath)),
          offered[mediaIndex].hash,
        );
      if (pause === "fileSynced")
        await assert.rejects(readFile(mediaPath), { code: "ENOENT" });
      assert.deepEqual(await sourcePresent(), { segments: 3, complete: true });
      await stop(native.child);
      await browser.reload();
      state = await bootstrap(data, files, rootName, destinationId, false);
      assert.equal(state.library[0].complete, true);
      native = await openReceiver(directory, data, destinationId);
      stats = await bridge(native);
      assert.equal(stats.complete, true);
      if (pause === "inventoryPublished") assert.equal(stats.get.length, 0);
      if (pause === "filePublished") {
        assert.equal(stats.reused.length, mediaIndex + 1);
        assert.equal(stats.get.length, offered.length - mediaIndex - 1);
      }
      if (pause === "fileSynced") {
        assert.equal(stats.reused.length, mediaIndex);
        assert.equal(stats.get.length, offered.length - mediaIndex);
      }
    }
    const incoming = await report(native, data.recording);
    assert.equal(incoming.complete, true, JSON.stringify(incoming.issues));
    assert.deepEqual(
      incoming.segments.map((s) => s.sha256).sort(),
      segments.map((s) => s.sha256).sort(),
    );
    await browser.wait(
      "wire.sync.items.length===1&&wire.sync.items[0].state==='done'",
      "web persists native receipt",
    );
    assert.equal(await sourcePresent(), null);
    await native.close();
    await browser.reload();
    state = await bootstrap(data, files, rootName, destinationId, false);
    assert.deepEqual(state.items, ["done"]);
    assert.equal(state.library[0].transferredTo, destinationId);
    assert.equal(await browser.read("wire.queue.length"), 0);
    cases.push({
      case: name,
      webComplete: true,
      nativeComplete: true,
      requestedFilesAfterResume: stats.get.length,
      reusedFilesAfterResume: stats.reused.length,
      webRetiredOnlyAfterFinalAck: true,
      reloadHasDurableReceipt: true,
    });
    console.log(JSON.stringify(cases.at(-1)));
  }
  const partialFiles = files.filter(
      ([path]) => !path.endsWith("/completion.json"),
    ),
    rootName = "native-partial-" + randomUUID();
  const state = await bootstrap(data, partialFiles, rootName, destinationId);
  assert.equal(state.library[0].complete, false);
  const partial = await openReceiver(
    join(root, "partial"),
    data,
    destinationId,
  );
  const stats = await bridge(partial);
  assert.equal(stats.complete, true);
  assert.equal((await report(partial, data.recording)).complete, false);
  await browser.wait(
    "wire.sync.items[0]?.state==='done'",
    "partial byte receipt saved",
  );
  assert.deepEqual(await sourcePresent(), { segments: 3, complete: false });
  await partial.close();
  await browser.reload();
  const reopened = await bootstrap(
    data,
    partialFiles,
    rootName,
    destinationId,
    false,
  );
  assert.deepEqual(reopened.items, ["done"]);
  assert.deepEqual(await sourcePresent(), { segments: 3, complete: false });
  assert.equal(await browser.read("wire.queue.length"), 0);
  cases.push({
    case: "partial inventory",
    byteTransferComplete: true,
    recordingComplete: false,
    originalsRetained: true,
    reloadHasDurableReceipt: true,
  });
  assert.deepEqual(browser.failures, []);
  const source = createHash("sha256");
  for (const file of [
    "packages/native-core/src/original_finalization.rs",
    "packages/native-core/src/original_transfer.rs",
    "packages/native-core/src/original_worker.rs",
    "packages/native-core/examples/archive_probe.rs",
    "scripts/native-transfer-smoke.mjs",
  ]) {
    source.update(file);
    source.update(await readFile(file));
  }
  console.log(
    JSON.stringify({
      browser: browser.version,
      sourceSha256: source.digest("hex"),
      cases,
      unhandledOrCsp: 0,
      scope:
        "actual native file worker and Web transfer/sync/storage via test message bridge; no RTC, room admission, OS capture, native UI or export proof",
    }),
  );
} finally {
  const cleanup = await Promise.allSettled([
    browser.stop(),
    ...[...children].map(stop),
  ]);
  console.log("Disposable synthetic transfer files retained: " + root);
  assert.equal(children.size, 0, "owned processes stopped");
  for (const result of cleanup)
    if (result.status === "rejected") throw result.reason;
  console.log("Owned processes remaining: 0");
}
