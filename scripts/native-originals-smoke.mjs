// Real Rust muxers/files + actual Web parser/decoders. Canvas/PCM test inputs
// only; no devices, user profiles, native folder picker or production service.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import {
  mkdir,
  cp,
  mkdtemp,
  readFile,
  readdir,
  stat,
  symlink,
  writeFile,
} from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";
import { sessionRosterCases } from "./native-session-roster-cases.mjs";
import { sessionExportCases } from "./native-session-export-cases.mjs";
import { sessionClockCases } from "./native-session-clock-cases.mjs";
import { webCatalogCases } from "./native-web-catalog-cases.mjs";
import { webPublishCases } from "./native-web-publish-cases.mjs";
import {
  structuredMetadataCases,
  verifyStructuredMetadata,
} from "./native-structured-metadata-cases.mjs";

const root = await mkdtemp(join(tmpdir(), "localtake-native-originals-"));
const children = new Set(),
  extension = process.platform === "win32" ? ".exe" : "";
const binary = resolve(`target/debug/examples/archive_probe${extension}`);
const exportBinary = resolve(`target/debug/examples/audio_export${extension}`);
const videoExportBinary = resolve(
  `target/debug/examples/video_export${extension}`,
);
const videoUiEnabled = process.argv.includes("--video-export-ui");
const recordingExportBinary = resolve(
  `target/debug/examples/recording_export${extension}`,
);
const mediabunnyUrl = `/@fs/${resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs").replaceAll("\\", "/")}`;
const browser = new TestBrowser(join(root, "web"));
await mkdir(browser.profile);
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
  const p = server.address().port;
  await new Promise((r) => server.close(r));
  return p;
}
async function ready(url, child) {
  for (let i = 0; i < 150; i++) {
    assert.equal(child.exitCode, null, "owned service exited");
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
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      this.events.push(JSON.parse(line));
    });
  }
  send(command) {
    const after = this.events.length;
    this.child.stdin.write(JSON.stringify(command) + "\n");
    return after;
  }
  async wait(event, after = 0) {
    const end = Date.now() + 45000;
    while (Date.now() < end) {
      const value = this.events
        .slice(after)
        .find((v) =>
          typeof event === "function" ? event(v) : v.event === event,
        );
      if (value) return value;
      if (this.child.exitCode !== null || this.child.signalCode !== null)
        throw new Error(`native original driver stopped: ${this.child.errors}`);
      await delay(20);
    }
    throw new Error("native original event deadline");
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
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
function filePath(directory, r, s) {
  return join(
    directory,
    "local",
    r.recordingId,
    r.participantId,
    "tracks",
    s.trackId,
    s.epochId,
    s.fileName,
  );
}
function metadata() {
  const audio = randomUUID(),
    video = randomUUID(),
    time = new Date().toISOString();
  const recording = {
    formatVersion: 1,
    recordingId: randomUUID(),
    participantId: randomUUID(),
    participantName: "Synthetic Native",
    createdAt: time,
    appVersion: "native-original-test",
    trackIds: [audio, video],
    roomId: randomUUID(),
    sessionName: "Native original interop",
    sessionStartedAt: time,
    purpose: "recording",
  };
  const track = (id, kind) => ({
    formatVersion: 1,
    trackId: id,
    epochId: randomUUID(),
    label: `Synthetic ${kind}`,
    kind,
    codec: kind === "audio" ? "pcm-f32" : "avc",
    ...(kind === "audio"
      ? { sampleRate: 48000, channels: 2 }
      : { width: 320, height: 180, frameRate: 30, bitrate: 2000000 }),
    localStartMs: 0,
    clock: {
      id: randomUUID(),
      epoch: "synthetic-native-clock",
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
function pcm(frames = 96000, start = 0) {
  const bytes = Buffer.alloc(frames * 2 * 4);
  for (let i = 0; i < frames; i++)
    for (let c = 0; c < 2; c++)
      bytes.writeFloatLE(
        Math.sin((2 * Math.PI * (c ? 880 : 660) * (start + i)) / 48000) * 0.25,
        (i * 2 + c) * 4,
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
  for (let offset = 0; offset < bytes.length; offset += 32768)
    await probe.request(
      {
        type: "audio.data",
        data: bytes.subarray(offset, offset + 32768).toString("base64"),
      },
      "audio.data",
    );
  return (await probe.request({ type: "audio.finish" }, "committed")).segment;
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
async function files(directory, relative = "") {
  const result = [];
  for (const entry of await readdir(join(directory, relative), {
    withFileTypes: true,
  })) {
    const name = relative ? relative + "/" + entry.name : entry.name;
    if (entry.isDirectory()) result.push(...(await files(directory, name)));
    else if (
      entry.isFile() &&
      name.startsWith("local/") &&
      !entry.name.endsWith(".lock") &&
      !entry.name.startsWith(".uncommitted-")
    )
      result.push([
        name,
        (await readFile(join(directory, name))).toString("base64"),
      ]);
  }
  return result;
}
const cases = [];
async function exportCli(
  source,
  destination,
  recording,
  succeeds = true,
  binaryPath = exportBinary,
) {
  const child = launch(
    binaryPath,
    [source, destination, recording.recordingId, recording.participantId],
    process.env,
    true,
  );
  let result = "";
  child.stdout.on("data", (bytes) => {
    result += bytes;
    assert(result.length <= 256 * 1024);
  });
  child.stdin.end();
  const [code] = await once(child, "close");
  if (!succeeds) {
    assert.notEqual(code, 0);
    return;
  }
  assert.equal(code, 0, child.errors);
  return JSON.parse(result);
}
async function decodedWav(bytes) {
  return browser.act(`
  const m=await import(${JSON.stringify(mediabunnyUrl)});const bytes=Uint8Array.from(atob(${JSON.stringify(bytes.toString("base64"))}),c=>c.charCodeAt(0));const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});
  try{const track=await input.getPrimaryAudioTrack();if(!track)throw new Error('native WAV audio missing');const blocks=[];let frames=0,channels=0,rate=0;for await(const sample of new m.AudioSampleSink(track).samples()){const values=new Float32Array(sample.numberOfFrames*sample.numberOfChannels);sample.copyTo(values,{planeIndex:0,format:'f32'});blocks.push(new Uint8Array(values.buffer));frames+=sample.numberOfFrames;channels=sample.numberOfChannels;rate=sample.sampleRate;sample.close();}const all=new Uint8Array(blocks.reduce((n,b)=>n+b.length,0));let at=0;for(const block of blocks){all.set(block,at);at+=block.length;}const hash=[...new Uint8Array(await crypto.subtle.digest('SHA-256',all))].map(x=>x.toString(16).padStart(2,'0')).join('');return {frames,channels,rate,hash};}finally{input.dispose();}
 `);
}
async function videoUiExport(source) {
  const child = launch(
    resolve(`target/debug/examples/video_export_ui_smoke${extension}`),
    [root, source],
    process.env,
    true,
  );
  let output = "";
  child.stdout.on("data", (bytes) => {
    output += bytes;
    assert(output.length <= 512 * 1024);
  });
  child.stdin.end();
  const deadline = setTimeout(() => child.kill(), 60000);
  let code;
  try {
    [code] = await once(child, "close");
  } finally {
    clearTimeout(deadline);
  }
  assert.equal(code, 0, child.errors);
  assert(
    output.includes(
      "Owned video/audio/recording export worker joined; archive/profile leases released.",
    ),
  );
  const result = JSON.parse(
    output
      .split(/\r?\n/)
      .find((line) => line.startsWith("{") && line.includes('"passed":true')),
  );
  assert.equal(result.passed, true);
  assert.equal(result.physicalDevicesOpened, false);
  assert.equal(result.networkOpened, false);
  for (const key of [
    "selectionBlankAfterUiEvents",
    "partialAndOmissionRendered",
    "repeatPreservedBytesAndMtime",
    "conflictRenderedAndPreserved",
    "emptyVideoScopeRendered",
    "audioAfterVideoExact",
    "recordingScopeAndInvalidMetadataRendered",
    "recordingRawMetadataExact",
    "recordingRepeatPreservedBytesAndMtime",
    "recordingMetadataConflictRenderedAndPreserved",
    "sourcePreserved",
  ])
    assert.equal(result[key], true, key);
  return result;
}
async function decodedMp4(bytes) {
  return browser.act(`
  const m=await import(${JSON.stringify(mediabunnyUrl)});const bytes=Uint8Array.from(atob(${JSON.stringify(bytes.toString("base64"))}),c=>c.charCodeAt(0));
  const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});
  try{const track=await input.getPrimaryVideoTrack();if(!track)throw new Error('export MP4 video missing');const packets=[],frames=[],canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d');
  for await(const packet of new m.EncodedPacketSink(track).packets()){const hash=[...new Uint8Array(await crypto.subtle.digest('SHA-256',packet.data))].map(x=>x.toString(16).padStart(2,'0')).join('');packets.push({time:Math.round(packet.timestamp*1e6),duration:Math.round(packet.duration*1e6),key:packet.type==='key',hash});}
  for await(const sample of new m.VideoSampleSink(track).samples()){sample.draw(ctx,0,0);frames.push({time:Math.round(sample.timestamp*1e6),width:sample.displayWidth,height:sample.displayHeight,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});sample.close();}return {codec:track.codec,packets,frames};}finally{input.dispose();}
 `);
}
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
  await sessionRosterCases({ Probe, root, browser, cases, stop });
  const encoded = await browser.act(`
  const durations=Array.from({length:40},(_,i)=>[33333,50001,16667,41666][i%4]);
  const canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d'),packets=[];let description=null,error=null;
  const b64=bytes=>{let s='';for(let i=0;i<bytes.length;i+=8192)s+=String.fromCharCode(...bytes.subarray(i,i+8192));return btoa(s)};
  const config={codec:'avc1.42001f',width:320,height:180,bitrate:2000000,framerate:30,latencyMode:'realtime',avc:{format:'avc'}};
  if(!(await VideoEncoder.isConfigSupported(config)).supported)throw new Error('test H264 encoder unavailable');
  const encoder=new VideoEncoder({output(chunk,meta){const bytes=new Uint8Array(chunk.byteLength);chunk.copyTo(bytes);packets.push({timestampUs:chunk.timestamp,key:chunk.type==='key',data:b64(bytes)});if(meta.decoderConfig?.description)description=b64(new Uint8Array(meta.decoderConfig.description));},error:e=>error=e.message});
  try{encoder.configure(config);let timestamp=0;for(let i=0;i<durations.length;i++){ctx.fillStyle=i%2?'rgb(25,160,220)':'rgb(220,40,20)';ctx.fillRect(0,0,320,180);ctx.fillStyle='white';ctx.fillRect(20+i*3,50,30,30);const frame=new VideoFrame(canvas,{timestamp,duration:durations[i]});encoder.encode(frame,{keyFrame:i===0});frame.close();timestamp+=durations[i];}await encoder.flush();if(error)throw new Error(error);}finally{encoder.close();}
  if(packets.length!==durations.length||!description)throw new Error('incomplete synthetic encoder output');
  for(let i=0;i<packets.length;i++)packets[i].durationUs=durations[i];
  return {packets,description};
 `);
  const data = metadata(),
    directory = join(root, "committed");
  let probe = new Probe(directory);
  await probe.wait("ready");
  await probe.request(
    {
      type: "init",
      recording: data.recording,
      tracks: [data.audio, data.video],
    },
    "initialized",
  );
  const pcm0 = pcm(),
    pcm1 = pcm(96000, 96000);
  const wav0 = await audio(probe, data.audio, 0, 0, pcm0),
    wav1 = await audio(probe, data.audio, 1, 96000, pcm1);
  await probe.request(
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
    await probe.request({ type: "video.packet", ...packet }, "video.packet");
  const video = (await probe.request({ type: "video.finish" }, "committed"))
    .segment;
  const native = await report(probe, data.recording);
  assert.equal(native.segments.length, 3);
  assert.equal(native.complete, false);
  assert.deepEqual(native.uncommitted, []);
  for (const segment of native.segments) {
    const bytes = await readFile(filePath(directory, data.recording, segment));
    assert.equal(bytes.length, segment.byteLength);
    assert.equal(digest(bytes), segment.sha256);
  }
  for (const [segment, expected] of [
    [wav0, pcm0],
    [wav1, pcm1],
  ])
    assert.deepEqual(
      (await readFile(filePath(directory, data.recording, segment))).subarray(
        56,
      ),
      expected,
    );
  const nativeVideo = await readFile(
    filePath(directory, data.recording, video),
  );
  const decodedVideo = await browser.act(`
  const m=await import(${JSON.stringify(mediabunnyUrl)});const bytes=Uint8Array.from(atob(${JSON.stringify(nativeVideo.toString("base64"))}),c=>c.charCodeAt(0));
  const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});
  try{const track=await input.getPrimaryVideoTrack();if(!track)throw new Error('native MP4 video missing');const frames=[],canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d');for await(const sample of new m.VideoSampleSink(track).samples()){sample.draw(ctx,0,0);const pixel=Array.from(ctx.getImageData(4,4,1,1).data);frames.push({time:Math.round(sample.timestamp*1e6),width:sample.displayWidth,height:sample.displayHeight,pixel});sample.close();}return {codec:track.codec,frames};}finally{input.dispose();}
 `);
  assert.equal(decodedVideo.codec, "avc");
  assert.equal(decodedVideo.frames.length, encoded.packets.length);
  for (let i = 0; i < decodedVideo.frames.length; i++) {
    const frame = decodedVideo.frames[i];
    assert.equal(frame.time, encoded.packets[i].timestampUs);
    assert.equal(frame.width, 320);
    assert.equal(frame.height, 180);
    if (i % 2) assert(frame.pixel[2] > frame.pixel[0] + 80);
    else assert(frame.pixel[0] > frame.pixel[2] + 80);
  }
  const nativeWav = await readFile(filePath(directory, data.recording, wav0));
  const decodedAudio = await decodedWav(nativeWav);
  assert.deepEqual(decodedAudio, {
    frames: 96000,
    channels: 2,
    rate: 48000,
    hash: digest(pcm0),
  });
  const manifest = await files(directory);
  const exportRoot = join(root, "audio-export");
  await mkdir(exportRoot);
  const exported = (
    await probe.request(
      {
        type: "audio.export",
        recordingId: data.recording.recordingId,
        participantId: data.recording.participantId,
        destination: exportRoot,
      },
      "audio.export",
    )
  ).export;
  assert.equal(exported.timeline.scope, "audio");
  assert.equal(exported.timeline.sourceComplete, false);
  assert.equal(exported.timeline.auxiliaryCopied, false);
  assert.deepEqual(exported.timeline.omittedTracks, [data.video.trackId]);
  assert.equal(exported.timeline.outputs.length, 1);
  const exportedFile = join(
    exported.directory,
    exported.timeline.outputs[0].file,
  );
  const exportedBytes = await readFile(exportedFile),
    expectedExport = Buffer.concat([pcm0, pcm1]);
  assert.deepEqual(exportedBytes.subarray(56), expectedExport);
  assert.equal(exported.timeline.outputs[0].sha256, digest(exportedBytes));
  const decodedExport = await decodedWav(exportedBytes);
  assert.deepEqual(decodedExport, {
    frames: 192000,
    channels: 2,
    rate: 48000,
    hash: digest(expectedExport),
  });
  assert.deepEqual(
    await files(directory),
    manifest,
    "export preserves every source file",
  );
  const web = await browser.act(`
  const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('native-interop-${randomUUID()}',{create:true});
  for(const [path,encoded]of ${JSON.stringify(manifest)}){const parts=path.split('/');let dir=root;for(const part of parts.slice(0,-1))dir=await dir.getDirectoryHandle(part,{create:true});const stream=await(await dir.getFileHandle(parts.at(-1),{create:true})).createWritable();await stream.write(Uint8Array.from(atob(encoded),c=>c.charCodeAt(0)));await stream.close();}
  const {LocalStore}=await import('/src/storage/store.ts');const store=new LocalStore(root);const inventory=await store.scan(${JSON.stringify(data.recording.recordingId)},${JSON.stringify(data.recording.participantId)});return {complete:inventory.complete,segments:inventory.segments,tracks:inventory.tracks.length,issues:inventory.issues};
 `);
  assert.equal(web.complete, false);
  assert.equal(web.segments.length, 3);
  assert.equal(web.tracks, 2);
  assert(
    web.issues.every((issue) =>
      issue.includes("Kein gültiger Aufnahmeabschluss"),
    ),
    JSON.stringify(web.issues),
  );
  assert.deepEqual(
    web.segments.map((s) => s.sha256).sort(),
    native.segments.map((s) => s.sha256).sort(),
  );
  await probe.close();
  probe = new Probe(directory);
  await probe.wait("ready");
  const catalog = await probe.request({ type: "catalog" }, "catalog");
  assert.equal(catalog.entries.length, 1);
  assert.equal(catalog.entries[0].recordingId, data.recording.recordingId);
  assert.equal((await report(probe, data.recording)).segments.length, 3);
  await probe.close();
  cases.push({
    case: "native WAV/MP4 + actual Web inventory/decoders",
    videoFrames: decodedVideo.frames.length,
    vfrMicrosecondsPreserved: true,
    audioFrames: decodedAudio.frames,
    audioChannels: 2,
    audioRate: 48000,
    exactF32Payload: true,
    nativeAndWebSegments: 3,
    complete: false,
  });

  const repeated = await exportCli(directory, exportRoot, data.recording);
  assert.deepEqual(repeated.timeline, exported.timeline);
  assert.deepEqual(await readFile(exportedFile), exportedBytes);
  cases.push({
    case: "native audio export decoded independently by Web",
    frames: decodedExport.frames,
    channels: decodedExport.channels,
    rate: decodedExport.rate,
    exactF32Payload: true,
    outputs: 1,
    sourceComplete: false,
    omittedVideoTracks: 1,
    auxiliaryCopied: false,
    repeatedWithoutReplacement: true,
  });
  for (const stage of [
    "audioExportSourceVerified",
    "audioExportOutputSynced",
    "audioExportOutputPublished",
    "audioExportTimelineSynced",
    "audioExportTimelinePublished",
  ]) {
    const destination = join(root, stage);
    await mkdir(destination);
    const crashed = new Probe(directory, {
      ...process.env,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: stage,
    });
    await crashed.wait("ready");
    const after = crashed.send({
      type: "audio.export",
      recordingId: data.recording.recordingId,
      participantId: data.recording.participantId,
      destination,
    });
    await crashed.wait(
      (v) => v.event === "stage" && v.stage === stage && v.paused,
      after,
    );
    const target = join(destination, `audio-${exported.timeline.fingerprint}`),
      marker = join(target, "audio-timeline.json");
    const beforeMarker = await readFile(marker).then(
      () => true,
      (e) => {
        if (e.code === "ENOENT") return false;
        throw e;
      },
    );
    assert.equal(beforeMarker, stage === "audioExportTimelinePublished");
    await stop(crashed.child);
    const resumed = await exportCli(directory, destination, data.recording);
    assert.deepEqual(resumed.timeline, exported.timeline);
    assert.deepEqual(
      await readFile(join(resumed.directory, resumed.timeline.outputs[0].file)),
      exportedBytes,
    );
    assert.equal(
      (await readdir(target)).filter((name) => name.endsWith(".wav")).length,
      1,
    );
    assert.deepEqual(await files(directory), manifest);
    cases.push({
      case: `audio export process terminated at ${stage}`,
      resumed: true,
      sourcePreserved: true,
      canonicalOutputs: 1,
      markerOnlyAfterCommit: beforeMarker,
    });
  }
  const conflictRoot = join(root, "export-conflict");
  await mkdir(conflictRoot);
  const conflict = await exportCli(directory, conflictRoot, data.recording),
    conflictPath = join(conflict.directory, conflict.timeline.outputs[0].file);
  const damaged = Buffer.from(exportedBytes);
  damaged[56] ^= 1;
  await writeFile(conflictPath, damaged);
  const markerBefore = await readFile(
    join(conflict.directory, "audio-timeline.json"),
  );
  await exportCli(directory, conflictRoot, data.recording, false);
  assert.deepEqual(await readFile(conflictPath), damaged);
  assert.deepEqual(
    await readFile(join(conflict.directory, "audio-timeline.json")),
    markerBefore,
  );
  assert.deepEqual(await files(directory), manifest);
  cases.push({
    case: "modified derived audio export refused",
    conflictPreserved: true,
    sourcePreserved: true,
  });

  // Independent video-only export fixture: two adjacent segments plus a
  // deliberate sequence/time gap. The original 19 cases keep their source.
  const videoData = metadata(),
    videoDirectory = join(root, "video-export-source");
  const videoDuration = encoded.packets.reduce((n, p) => n + p.durationUs, 0);
  const videoProbe = new Probe(videoDirectory);
  await videoProbe.wait("ready");
  await videoProbe.request(
    {
      type: "init",
      recording: videoData.recording,
      tracks: [videoData.audio, videoData.video],
    },
    "initialized",
  );
  await audio(videoProbe, videoData.audio, 0, 0, pcm());
  for (const [sequence, start] of [
    [0, 0],
    [1, videoDuration],
    [3, 3 * videoDuration],
  ]) {
    await videoProbe.request(
      {
        type: "video.begin",
        trackId: videoData.video.trackId,
        sequence,
        mediaStartUs: start,
        description: encoded.description,
      },
      "video.begin",
    );
    for (const packet of encoded.packets)
      await videoProbe.request(
        {
          type: "video.packet",
          ...packet,
          timestampUs: packet.timestampUs + start,
        },
        "video.packet",
      );
    await videoProbe.request({ type: "video.finish" }, "committed");
  }
  await videoProbe.close();
  const videoManifest = await files(videoDirectory),
    videoDestination = join(root, "video-export");
  await mkdir(videoDestination);
  const videoExport = await exportCli(
    videoDirectory,
    videoDestination,
    videoData.recording,
    true,
    videoExportBinary,
  );
  assert.equal(videoExport.timeline.scope, "video");
  assert.equal(videoExport.timeline.sourceComplete, false);
  assert.equal(videoExport.timeline.auxiliaryCopied, false);
  assert.deepEqual(videoExport.timeline.omittedTracks, [
    videoData.audio.trackId,
  ]);
  assert.equal(videoExport.timeline.outputs.length, 2);
  const exportedVideoBytes = [],
    videoDecodedExpected = [];
  for (let i = 0; i < 2; i++) {
    const out = videoExport.timeline.outputs[i],
      copies = i === 0 ? 2 : 1;
    assert.equal(out.mediaStartUs, i === 0 ? 0 : 3 * videoDuration);
    assert.equal(out.durationUs, copies * videoDuration);
    assert.equal(out.frameCount, copies * 40);
    const bytes = await readFile(join(videoExport.directory, out.file));
    assert.equal(digest(bytes), out.sha256);
    exportedVideoBytes.push(bytes);
    const decoded = await decodedMp4(bytes);
    videoDecodedExpected.push(decoded);
    assert.equal(decoded.codec, "avc");
    const expectedFrames = [],
      expectedPackets = [];
    for (let copy = 0; copy < copies; copy++)
      for (let n = 0; n < 40; n++) {
        expectedFrames.push({
          ...decodedVideo.frames[n],
          time: decodedVideo.frames[n].time + copy * videoDuration,
        });
        const p = encoded.packets[n];
        expectedPackets.push({
          time: p.timestampUs + copy * videoDuration,
          duration: p.durationUs,
          key: p.key,
          hash: digest(Buffer.from(p.data, "base64")),
        });
      }
    assert.deepEqual(decoded.frames, expectedFrames);
    assert.deepEqual(decoded.packets, expectedPackets);
  }
  const videoTimes = await Promise.all(
    videoExport.timeline.outputs.map(
      async (o) => (await stat(join(videoExport.directory, o.file))).mtimeMs,
    ),
  );
  const videoRepeated = await exportCli(
    videoDirectory,
    videoDestination,
    videoData.recording,
    true,
    videoExportBinary,
  );
  assert.deepEqual(videoRepeated.timeline, videoExport.timeline);
  assert.deepEqual(
    await Promise.all(
      videoExport.timeline.outputs.map(
        async (o) => (await stat(join(videoExport.directory, o.file))).mtimeMs,
      ),
    ),
    videoTimes,
  );
  assert.deepEqual(await files(videoDirectory), videoManifest);
  cases.push({
    case: "native video export remux independently parsed and decoded by Web",
    frames: 120,
    outputs: 2,
    contiguousFrames: 80,
    separateGapStartUs: 3 * videoDuration,
    vfrMicrosecondsPreserved: true,
    encodedPayloadHashesExact: true,
    decodedPixelsExact: true,
    repeatedWithoutReplacement: true,
    sourcePreserved: true,
    sourceComplete: false,
    omittedAudioTracks: 1,
    auxiliaryCopied: false,
  });
  if (videoUiEnabled) {
    const ui = await videoUiExport(videoDirectory);
    assert.equal(ui.selectedRecording, videoData.recording.recordingId);
    assert.equal(ui.selectedParticipant, videoData.recording.participantId);
    assert.notEqual(ui.otherRecording, ui.selectedRecording);
    const timeline = JSON.parse(
      await readFile(join(ui.exportDirectory, "video-timeline.json"), "utf8"),
    );
    assert.deepEqual(timeline, videoExport.timeline);
    for (let i = 0; i < timeline.outputs.length; i++) {
      const bytes = await readFile(
        join(ui.exportDirectory, timeline.outputs[i].file),
      );
      assert.deepEqual(bytes, exportedVideoBytes[i]);
      assert.deepEqual(await decodedMp4(bytes), videoDecodedExpected[i]);
    }
    assert.deepEqual(await files(videoDirectory), videoManifest);
    cases.push({
      case: "Slint video export with owned actor and independent Web decode",
      ...ui,
      independentlyDecodedFrames: 120,
      encodedPacketsAndProbePixelsExact: true,
      sourceFixturePreserved: true,
      ownerJoinAndLeaseRelease: true,
    });
    const manifest = JSON.parse(
      await readFile(
        join(ui.recordingExportDirectory, "recording-export.json"),
        "utf8",
      ),
    );
    assert.equal(manifest.scope, "recording");
    assert.equal(manifest.report.recording.recordingId, ui.selectedRecording);
    assert.equal(
      manifest.report.recording.participantId,
      ui.selectedParticipant,
    );
    for (const key of [
      "sourceComplete",
      "metadataVerified",
      "sessionMembershipVerified",
      "uncommittedCopied",
      "retirementAllowed",
    ])
      assert.equal(manifest[key], false, key);
    assert.equal(manifest.media.length, 3);
    assert.equal(manifest.metadata.length, 15);
    assert.equal(manifest.metadata.filter((m) => !m.valid).length, 3);
    assert(manifest.metadata.some((m) => !m.valid && m.output.bytes === 0));
    for (const file of [
      ...manifest.media,
      ...manifest.metadata.map((m) => m.output),
      manifest.audioTimeline,
      manifest.videoTimeline,
    ]) {
      const bytes = await readFile(
        join(ui.recordingExportDirectory, file.file),
      );
      assert.equal(bytes.length, file.bytes);
      assert.equal(digest(bytes), file.sha256);
    }
    for (const m of manifest.metadata)
      assert.deepEqual(
        await readFile(join(ui.recordingExportDirectory, m.output.file)),
        await readFile(
          join(
            ui.sourceDirectory,
            "local",
            ui.selectedRecording,
            ui.selectedParticipant,
            m.path,
          ),
        ),
      );
    const recordingVideos = manifest.media.filter((f) =>
      f.file.endsWith(".mp4"),
    );
    assert.equal(recordingVideos.length, 2);
    for (let i = 0; i < recordingVideos.length; i++)
      assert.deepEqual(
        await decodedMp4(
          await readFile(
            join(ui.recordingExportDirectory, recordingVideos[i].file),
          ),
        ),
        videoDecodedExpected[i],
      );
    const recordingAudio = manifest.media.filter((f) =>
      f.file.endsWith(".wav"),
    );
    assert.equal(recordingAudio.length, 1);
    const decoded = await decodedWav(
      await readFile(join(ui.recordingExportDirectory, recordingAudio[0].file)),
    );
    assert.equal(decoded.frames, 96000);
    assert.equal(decoded.hash, digest(pcm()));
    assert.deepEqual(await files(videoDirectory), videoManifest);
    cases.push({
      case: "Slint combined recording export with raw metadata and independent Web decode",
      ...ui,
      independentlyDecodedVideoFrames: 120,
      independentlyDecodedAudioFrames: 96000,
      encodedPacketsAndProbePixelsExact: true,
      exactF32Payload: true,
      allPublishedHashesVerified: true,
      zeroByteEvidencePreserved: true,
      sourceFixturePreserved: true,
      ownerJoinAndLeaseRelease: true,
    });
  }
  // Combined participant export, kept separate from the earlier fixture.
  const recordingSource = join(root, "recording-export-source");
  await cp(videoDirectory, recordingSource, {
    recursive: true,
    force: false,
    errorOnExist: true,
  });
  const recordingBase = join(
    recordingSource,
    "local",
    videoData.recording.recordingId,
    videoData.recording.participantId,
  );
  await mkdir(join(recordingBase, "events"), { recursive: true });
  const validEvent = join(recordingBase, "events", randomUUID() + ".json"),
    validEventBytes = Buffer.from(
      JSON.stringify({ type: "mute", localMs: 12 }),
    );
  await writeFile(validEvent, validEventBytes);
  await writeFile(
    join(recordingBase, "events", randomUUID() + ".json"),
    Buffer.alloc(0),
  );
  await writeFile(
    join(recordingBase, "events", randomUUID() + ".json"),
    "{broken",
  );
  await writeFile(join(recordingBase, "completion.json"), Buffer.alloc(0));
  const recordingSourceFiles = await files(recordingSource),
    recordingTarget = join(root, "recording-export");
  await mkdir(recordingTarget);
  const combined = await exportCli(
      recordingSource,
      recordingTarget,
      videoData.recording,
      true,
      recordingExportBinary,
    ),
    combinedManifest = combined.manifest;
  assert.equal(combinedManifest.scope, "recording");
  const structured = await verifyStructuredMetadata({
    manifest: combinedManifest,
    directory: combined.directory,
    sourceBase: recordingBase,
    browser,
  });
  for (const key of [
    "sourceComplete",
    "metadataVerified",
    "sessionMembershipVerified",
    "uncommittedCopied",
    "retirementAllowed",
  ])
    assert.equal(combinedManifest[key], false, key);
  assert.equal(combinedManifest.media.length, 3);
  assert.equal(combinedManifest.metadata.filter((m) => !m.valid).length, 3);
  assert(combinedManifest.audioTimeline && combinedManifest.videoTimeline);
  const combinedFiles = [
    ...combinedManifest.media,
    ...combinedManifest.metadata.map((m) => m.output),
    combinedManifest.audioTimeline,
    combinedManifest.videoTimeline,
  ];
  for (const file of combinedFiles) {
    const bytes = await readFile(join(combined.directory, file.file));
    assert.equal(bytes.length, file.bytes);
    assert.equal(digest(bytes), file.sha256);
  }
  for (const entry of combinedManifest.metadata)
    assert.deepEqual(
      await readFile(join(combined.directory, entry.output.file)),
      await readFile(join(recordingBase, entry.path)),
    );
  const combinedAudio = combinedManifest.media.find((f) =>
      f.file.endsWith(".wav"),
    ),
    audioDecoded = await decodedWav(
      await readFile(join(combined.directory, combinedAudio.file)),
    );
  assert.equal(audioDecoded.frames, 96000);
  assert.equal(audioDecoded.hash, digest(pcm()));
  const combinedVideos = combinedManifest.media.filter((f) =>
    f.file.endsWith(".mp4"),
  );
  for (let i = 0; i < combinedVideos.length; i++)
    assert.deepEqual(
      await decodedMp4(
        await readFile(join(combined.directory, combinedVideos[i].file)),
      ),
      videoDecodedExpected[i],
    );
  const combinedMarker = join(combined.directory, "recording-export.json"),
    combinedMarkerBytes = await readFile(combinedMarker);
  const combinedPaths = [
      ...combinedFiles.map((f) => join(combined.directory, f.file)),
      combinedMarker,
    ],
    combinedTimes = await Promise.all(
      combinedPaths.map(async (p) => (await stat(p)).mtimeMs),
    );
  const repeatedCombined = await exportCli(
    recordingSource,
    recordingTarget,
    videoData.recording,
    true,
    recordingExportBinary,
  );
  assert.deepEqual(repeatedCombined.manifest, combinedManifest);
  assert.equal(repeatedCombined.directory, combined.directory);
  assert.deepEqual(
    await Promise.all(combinedPaths.map(async (p) => (await stat(p)).mtimeMs)),
    combinedTimes,
  );
  assert.deepEqual(await files(recordingSource), recordingSourceFiles);
  cases.push({
    case: "combined recording export independently decoded with exact raw metadata",
    mediaFiles: 3,
    videoFrames: 120,
    audioFrames: 96000,
    metadataFiles: combinedManifest.metadata.length,
    invalidMetadataFiles: 3,
    structured,
    zeroByteEvidencePreserved: true,
    allFileHashesVerified: true,
    encodedPacketsAndProbePixelsExact: true,
    exactF32Payload: true,
    repeatPreservedMtime: true,
    sourcePreserved: true,
    sourceComplete: false,
    sessionMembershipVerified: false,
    retirementAllowed: false,
  });

  // A valid unused event can change while the media-only report stays the
  // same. The combined fingerprint must nevertheless create a new snapshot.
  await writeFile(validEvent, JSON.stringify({ type: "mute", localMs: 24 }));
  const changedCombined = await exportCli(
    recordingSource,
    recordingTarget,
    videoData.recording,
    true,
    recordingExportBinary,
  );
  assert.notEqual(
    changedCombined.manifest.fingerprint,
    combinedManifest.fingerprint,
  );
  assert.notEqual(changedCombined.directory, combined.directory);
  assert.deepEqual(await readFile(combinedMarker), combinedMarkerBytes);
  await writeFile(validEvent, validEventBytes);
  assert.deepEqual(await files(recordingSource), recordingSourceFiles);
  cases.push({
    case: "combined metadata bytes bind a distinct source snapshot",
    changedFingerprint: true,
    oldPackagePreserved: true,
    privateFixtureBytesRestored: true,
  });

  for (const stage of [
    "recordingExportSourceVerified",
    "recordingExportMediaSynced",
    "recordingExportMediaPublished",
    "recordingExportMetadataSynced",
    "recordingExportMetadataPublished",
    "recordingExportManifestSynced",
    "recordingExportManifestPublished",
  ]) {
    const destination = join(root, stage);
    await mkdir(destination);
    const crashed = new Probe(recordingSource, {
      ...process.env,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: stage,
    });
    await crashed.wait("ready");
    const after = crashed.send({
      type: "recording.export",
      recordingId: videoData.recording.recordingId,
      participantId: videoData.recording.participantId,
      destination,
    });
    await crashed.wait(
      (v) => v.event === "stage" && v.stage === stage && v.paused,
      after,
    );
    const target = join(
        destination,
        `recording-${combinedManifest.fingerprint}`,
      ),
      marker = join(target, "recording-export.json");
    const exists = await readFile(marker).then(
      () => true,
      (e) => {
        if (e.code === "ENOENT") return false;
        throw e;
      },
    );
    assert.equal(exists, stage === "recordingExportManifestPublished");
    await stop(crashed.child);
    const resumed = await exportCli(
      recordingSource,
      destination,
      videoData.recording,
      true,
      recordingExportBinary,
    );
    assert.deepEqual(resumed.manifest, combinedManifest);
    for (const f of combinedFiles)
      assert.deepEqual(
        await readFile(join(resumed.directory, f.file)),
        await readFile(join(combined.directory, f.file)),
      );
    const childNames = await Promise.all(
      [resumed.manifest.audioTimeline, resumed.manifest.videoTimeline].map(
        (f) => readdir(join(resumed.directory, f.file.split("/")[0])),
      ),
    );
    assert.equal(
      childNames.flat().filter((n) => n.endsWith(".wav") || n.endsWith(".mp4"))
        .length,
      3,
    );
    assert.deepEqual(await files(recordingSource), recordingSourceFiles);
    cases.push({
      case: `combined recording export process terminated at ${stage}`,
      resumed: true,
      sourcePreserved: true,
      canonicalOutputs: 3,
      allMetadataPreserved: true,
      markerOnlyAfterCommit: exists,
    });
  }
  for (const role of ["media", "metadata"]) {
    const destination = join(root, `recording-conflict-${role}`);
    await mkdir(destination);
    const result = await exportCli(
      recordingSource,
      destination,
      videoData.recording,
      true,
      recordingExportBinary,
    );
    const f =
      role === "media"
        ? result.manifest.media[0]
        : result.manifest.metadata.find((m) => m.output.bytes === 0).output;
    const path = join(result.directory, f.file),
      original = await readFile(path),
      changed = original.length ? Buffer.from(original) : Buffer.from("x");
    if (original.length) changed[0] ^= 1;
    await writeFile(path, changed);
    const marker = join(result.directory, "recording-export.json"),
      before = await readFile(marker);
    await exportCli(
      recordingSource,
      destination,
      videoData.recording,
      false,
      recordingExportBinary,
    );
    assert.deepEqual(await readFile(path), changed);
    assert.deepEqual(await readFile(marker), before);
    assert.deepEqual(await files(recordingSource), recordingSourceFiles);
  }
  cases.push({
    case: "combined modified media or empty metadata copy refused",
    mediaConflictPreserved: true,
    metadataConflictPreserved: true,
    previousMarkerPreserved: true,
    sourcePreserved: true,
  });
  assert.deepEqual(await files(videoDirectory), videoManifest);
  await sessionExportCases({
    Probe,
    root,
    browser,
    launch,
    stop,
    extension,
    cases,
    source: recordingSource,
    fixture: metadata,
    uiEnabled: videoUiEnabled,
    audio,
    pcm,
    recording: videoData.recording,
    files,
    decodedWav,
    decodedMp4,
    videoDecodedExpected,
  });
  await structuredMetadataCases({
    Probe,
    root,
    browser,
    cases,
    fixture: metadata,
    audio,
    pcm,
    files,
    exportCli,
    recordingExportBinary,
    decodedWav,
  });
  await sessionClockCases({
    Probe,
    root,
    browser,
    cases,
    fixture: metadata,
    audio,
    pcm,
    files,
    launch,
    extension,
    decodedWav,
  });
  await webCatalogCases({
    Probe,
    root,
    browser,
    cases,
    fixture: metadata,
    audio,
    pcm,
    files,
    decodedWav,
    launch,
    extension,
    uiEnabled: videoUiEnabled,
  });
  await webPublishCases({
    Probe,
    root,
    browser,
    cases,
    fixture: metadata,
    audio,
    pcm,
    encoded,
    decodedWav,
    decodedMp4,
    launch,
    stop,
    extension,
    uiEnabled: videoUiEnabled,
  });

  for (const stage of [
    "videoExportSourceVerified",
    "videoExportOutputSynced",
    "videoExportOutputPublished",
    "videoExportTimelineSynced",
    "videoExportTimelinePublished",
  ]) {
    const destination = join(root, stage);
    await mkdir(destination);
    const crashed = new Probe(videoDirectory, {
      ...process.env,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: stage,
    });
    await crashed.wait("ready");
    const after = crashed.send({
      type: "video.export",
      recordingId: videoData.recording.recordingId,
      participantId: videoData.recording.participantId,
      destination,
    });
    await crashed.wait(
      (v) => v.event === "stage" && v.stage === stage && v.paused,
      after,
    );
    const target = join(
        destination,
        `video-${videoExport.timeline.fingerprint}`,
      ),
      marker = join(target, "video-timeline.json");
    const exists = await readFile(marker).then(
      () => true,
      (e) => {
        if (e.code === "ENOENT") return false;
        throw e;
      },
    );
    assert.equal(exists, stage === "videoExportTimelinePublished");
    await stop(crashed.child);
    const resumed = await exportCli(
      videoDirectory,
      destination,
      videoData.recording,
      true,
      videoExportBinary,
    );
    assert.deepEqual(resumed.timeline, videoExport.timeline);
    for (let i = 0; i < 2; i++)
      assert.deepEqual(
        await readFile(
          join(resumed.directory, resumed.timeline.outputs[i].file),
        ),
        exportedVideoBytes[i],
      );
    assert.equal(
      (await readdir(target)).filter((n) => n.endsWith(".mp4")).length,
      2,
    );
    assert.deepEqual(await files(videoDirectory), videoManifest);
    cases.push({
      case: `video export process terminated at ${stage}`,
      resumed: true,
      sourcePreserved: true,
      canonicalOutputs: 2,
      markerOnlyAfterCommit: exists,
    });
  }
  const videoConflictRoot = join(root, "video-export-conflict");
  await mkdir(videoConflictRoot);
  const videoConflict = await exportCli(
      videoDirectory,
      videoConflictRoot,
      videoData.recording,
      true,
      videoExportBinary,
    ),
    videoConflictPath = join(
      videoConflict.directory,
      videoConflict.timeline.outputs[0].file,
    );
  const damagedVideo = Buffer.from(exportedVideoBytes[0]);
  damagedVideo[0] ^= 1;
  await writeFile(videoConflictPath, damagedVideo);
  const videoMarker = await readFile(
    join(videoConflict.directory, "video-timeline.json"),
  );
  await exportCli(
    videoDirectory,
    videoConflictRoot,
    videoData.recording,
    false,
    videoExportBinary,
  );
  assert.deepEqual(await readFile(videoConflictPath), damagedVideo);
  assert.deepEqual(
    await readFile(join(videoConflict.directory, "video-timeline.json")),
    videoMarker,
  );
  assert.deepEqual(await files(videoDirectory), videoManifest);
  cases.push({
    case: "modified derived video export refused",
    conflictPreserved: true,
    sourcePreserved: true,
  });

  for (const kind of ["audio", "video"]) {
    for (const stage of ["mediaSynced", "mediaPublished", "receiptPublished"]) {
      const track = data[kind],
        directory = join(root, `${kind}-${stage}`),
        r = { ...data.recording, trackIds: [track.trackId] },
        bytes = pcm(240);
      let child = new Probe(directory, {
        ...process.env,
        LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: stage,
      });
      await child.wait("ready");
      await child.request(
        { type: "init", recording: r, tracks: [track] },
        "initialized",
      );
      if (kind === "audio") {
        await child.request(
          {
            type: "audio.begin",
            trackId: track.trackId,
            sequence: 0,
            sampleStart: 0,
          },
          "audio.begin",
        );
        await child.request(
          { type: "audio.data", data: bytes.toString("base64") },
          "audio.data",
        );
      } else {
        await child.request(
          {
            type: "video.begin",
            trackId: track.trackId,
            sequence: 0,
            mediaStartUs: 0,
            description: encoded.description,
          },
          "video.begin",
        );
        for (const packet of encoded.packets)
          await child.request(
            { type: "video.packet", ...packet },
            "video.packet",
          );
      }
      const after = child.send({ type: kind + ".finish" });
      await child.wait(
        (event) => event.event === "stage" && event.stage === stage,
        after,
      );
      assert(!child.events.some((e) => e.event === "committed"));
      await stop(child.child);
      child = new Probe(directory);
      await child.wait("ready");
      assert.equal(
        (await child.request({ type: "catalog" }, "catalog")).entries.length,
        1,
      );
      const before = await report(child, r);
      assert.equal(
        before.segments.length,
        stage === "receiptPublished" ? 1 : 0,
      );
      if (stage !== "receiptPublished") assert(before.uncommitted.length > 0);
      const recovery = (
        await child.request(
          {
            type: "recover",
            recordingId: r.recordingId,
            participantId: r.participantId,
          },
          "recovered",
        )
      ).recovery;
      assert.deepEqual(recovery.issues, []);
      assert.equal(recovery.repaired, stage === "receiptPublished" ? 0 : 1);
      const resumed = await report(child, r);
      assert.equal(resumed.segments.length, 1);
      assert.equal(resumed.complete, false);
      assert.deepEqual(resumed.uncommitted, []);
      const recoveredBytes = await readFile(
        filePath(directory, r, resumed.segments[0]),
      );
      assert.equal(
        digest(kind === "audio" ? recoveredBytes.subarray(56) : recoveredBytes),
        digest(kind === "audio" ? bytes : nativeVideo),
      );
      assert.equal(
        (
          await child.request(
            {
              type: "recover",
              recordingId: r.recordingId,
              participantId: r.participantId,
            },
            "recovered",
          )
        ).recovery.repaired,
        0,
      );
      await child.close();
      cases.push({
        case: kind + " owned process terminated at " + stage,
        committedBeforeRecovery: before.segments.length,
        committedAfterRecovery: 1,
        sourceResupplied: false,
        identityPreserved: true,
        originalBytesPreserved: true,
      });
    }
  }
  for (const kind of ["audio", "video"]) {
    for (const corrupt of [false, true]) {
      const directory = join(
        root,
        `${kind}-${corrupt ? "changed" : "unfinished"}`,
      );
      const track = data[kind],
        r = { ...data.recording, trackIds: [track.trackId] };
      let child = new Probe(directory);
      await child.wait("ready");
      await child.request(
        { type: "init", recording: r, tracks: [track] },
        "initialized",
      );
      const bytes = pcm(240);
      if (kind === "audio") {
        await child.request(
          {
            type: "audio.begin",
            trackId: track.trackId,
            sequence: 0,
            sampleStart: 0,
          },
          "audio.begin",
        );
        await child.request(
          { type: "audio.data", data: bytes.toString("base64") },
          "audio.data",
        );
      } else {
        await child.request(
          {
            type: "video.begin",
            trackId: track.trackId,
            sequence: 0,
            mediaStartUs: 0,
            description: encoded.description,
          },
          "video.begin",
        );
        for (const packet of encoded.packets)
          await child.request(
            { type: "video.packet", ...packet },
            "video.packet",
          );
      }
      const epoch = join(
        directory,
        "local",
        r.recordingId,
        r.participantId,
        "tracks",
        track.trackId,
        track.epochId,
      );
      const names = await readdir(epoch),
        name = names.find(
          (n) =>
            n.startsWith(".uncommitted-") &&
            n.endsWith(kind === "audio" ? ".wav" : ".mp4"),
        );
      assert(name, "pending media exists");
      const path = join(epoch, name),
        journal = JSON.parse(await readFile(path + ".pending.json", "utf8"));
      assert.equal(journal.recordingId, r.recordingId);
      assert.equal(journal.participantId, r.participantId);
      assert.equal(journal.trackId, track.trackId);
      assert.equal(journal.epochId, track.epochId);
      assert.equal(journal.sequence, 0);
      assert.equal(journal.fileName, name);
      const staged = await readFile(path);
      let payloadOffset = 0,
        payloadEnd = staged.length;
      if (corrupt) {
        const offset =
          kind === "audio"
            ? 56
            : staged.indexOf(Buffer.from(encoded.packets[0].data, "base64"));
        assert(offset >= 0, "encoded first packet was flushed to actual file");
        payloadOffset = offset;
        if (kind === "video")
          payloadEnd =
            offset + Buffer.from(encoded.packets[0].data, "base64").length;
        staged[offset + Math.min(7, staged.length - offset - 1)] ^= 1;
        await writeFile(path, staged);
        const exit = once(child.child, "exit");
        child.send({ type: kind + ".finish" });
        const [code] = await exit;
        assert.notEqual(code, 0);
        assert(!child.events.some((e) => e.event === "committed"));
        assert(child.child.errors.includes("Checksum"), child.child.errors);
      } else await stop(child.child);
      child = new Probe(directory);
      await child.wait("ready");
      const recovery = (
        await child.request(
          {
            type: "recover",
            recordingId: r.recordingId,
            participantId: r.participantId,
          },
          "recovered",
        )
      ).recovery;
      assert.equal(recovery.repaired, 0);
      const inventory = await report(child, r);
      assert.equal(inventory.segments.length, 0);
      assert.equal(inventory.complete, false);
      assert.equal(inventory.uncommitted.length, 1);
      const preserved = await readFile(path);
      // finish patches WAV lengths / closes MP4 tables before the payload check.
      // The rejected payload must remain; finalized headers may have changed.
      assert.equal(
        digest(preserved.subarray(payloadOffset, payloadEnd)),
        digest(staged.subarray(payloadOffset, payloadEnd)),
      );
      assert.equal(
        JSON.parse(await readFile(path + ".pending.json", "utf8")).fileName,
        name,
      );
      await child.close();
      cases.push({
        case: `${kind} ${corrupt ? "payload changed before finish" : "process terminated before finish"}`,
        committed: 0,
        stagingAndIdentityRetained: true,
      });
    }
  }
  const redirected = join(root, "redirected"),
    outside = join(root, "outside");
  await mkdir(redirected);
  await mkdir(outside);
  await writeFile(join(outside, "canary"), "unchanged");
  await symlink(
    outside,
    join(redirected, "local"),
    process.platform === "win32" ? "junction" : "dir",
  );
  const rejected = new Probe(redirected);
  await rejected.wait("ready");
  const exit = once(rejected.child, "exit");
  rejected.send({
    type: "init",
    recording: data.recording,
    tracks: [data.audio],
  });
  const [code] = await exit;
  assert.notEqual(code, 0);
  assert.equal(await readFile(join(outside, "canary"), "utf8"), "unchanged");
  assert.deepEqual(await readdir(outside), ["canary"]);
  cases.push({
    case: "redirected local directory refused",
    canaryPreserved: true,
  });
  assert.deepEqual(browser.failures, []);
  const source = createHash("sha256");
  for (const file of [
    "packages/native-core/src/originals.rs",
    "packages/native-core/src/original_format.rs",
    "packages/native-core/src/original_media.rs",
    "packages/native-core/src/original_export.rs",
    "packages/native-core/src/original_export_io.rs",
    "packages/native-core/src/original_export_plan.rs",
    "packages/native-core/src/original_export_tests.rs",
    "packages/native-core/examples/audio_export.rs",
    "packages/native-core/examples/archive_probe.rs",
    "packages/native-core/src/original_session_export.rs",
    "packages/native-core/src/original_session_export_tests.rs",
    "packages/native-core/examples/session_export.rs",
    "apps/native/examples/session_export_ui_smoke.rs",
    "scripts/native-session-export-cases.mjs",
    "scripts/native-session-clock-cases.mjs",
    "scripts/native-web-catalog-cases.mjs",
    "scripts/native-web-publish-cases.mjs",
    "scripts/native-web-original-cases.mjs",
    "packages/native-core/src/original_web_originals_check.rs",
    "packages/native-core/src/original_web_originals_check_tests.rs",
    "packages/native-core/examples/web_archive_originals_check.rs",
    "packages/native-core/src/web_original_check_session.rs",
    "packages/native-core/src/web_original_check_session_tests.rs",
    "packages/native-core/src/web_original_ui_actor_tests.rs",
    "apps/native/examples/web_original_ui_smoke.rs",
    "packages/native-core/src/original_web_publish.rs",
    "packages/native-core/src/original_web_publish_tests.rs",
    "packages/native-core/examples/web_archive_export.rs",
    "packages/native-core/src/web_publication_ui_worker_tests.rs",
    "packages/native-core/src/web_publication_ui_actor_tests.rs",
    "apps/native/examples/web_publish_ui_smoke.rs",
    "packages/native-core/src/original_web_catalog.rs",
    "packages/native-core/src/original_web_archive_check.rs",
    "packages/native-core/src/original_web_fingerprint.rs",
    "packages/native-core/src/original_web_fingerprint_tests.rs",
    "packages/native-core/testdata/web-fingerprint-vectors.json",
    "packages/native-core/testdata/web-canonical-fingerprint-vectors.json",
    "apps/client/src/storage/inventory-fingerprint.ts",
    "packages/native-core/src/file_job.rs",
    "packages/native-core/src/web_archive_check_session.rs",
    "packages/native-core/src/web_archive_check_session_tests.rs",
    "packages/native-core/src/web_archive_check_actor_tests.rs",
    "apps/native/src/web_archive_check_ui.rs",
    "apps/native/examples/support/web_archive_check_ui.rs",
    "packages/native-core/src/original_web_archive_check_tests.rs",
    "packages/native-core/examples/web_archive_check.rs",
    "packages/native-core/src/original_web_catalog_tests.rs",
    "apps/native/examples/web_catalog_ui_smoke.rs",
    "packages/native-core/src/original_session_clock_evidence.rs",
    "packages/native-core/src/original_session_clock_tests.rs",
    "scripts/native-structured-metadata-cases.mjs",
    "packages/native-core/src/original_structured_metadata_tests.rs",
    "scripts/native-originals-smoke.mjs",
  ]) {
    source.update(file);
    source.update(await readFile(file));
  }
  console.log(
    JSON.stringify({
      root,
      browser: browser.version,
      sourceSha256: source.digest("hex"),
      cases,
      unhandledOrCsp: browser.failures.length,
      devicesOpened: false,
      videoUiEnabled,
      scope:
        "native muxing/commit/recovery, frozen session rosters, bounded media/session export, structured metadata and clock estimates, Web catalog metadata discovery and Web schema/format compatibility; " +
        (videoUiEnabled
          ? "owned Slint video, participant and roster-bound session export with raw metadata and independent Web decode; "
          : "no native UI integration; ") +
        "no OS capture, full recording-room actor finalization, durable transfer ACK, common timeline alignment or retirement",
    }),
  );
} finally {
  const cleanup = await Promise.allSettled([
    browser.stop(),
    ...[...children].map(stop),
  ]);
  console.log("Disposable synthetic originals retained: " + root);
  assert.equal(children.size, 0, "owned services and native processes stopped");
  for (const result of cleanup)
    if (result.status === "rejected") throw result.reason;
  console.log("Owned processes remaining: 0");
}
