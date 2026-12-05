// Actual room/RTC Opus audio from the bounded microphone live adapter to Vue.
// Synthetic sources, disposable profiles and loopback services only.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, createHmac, randomBytes, randomUUID } from "node:crypto";
import {
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  stat,
  writeFile,
} from "node:fs/promises";
import { createServer } from "node:net";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";

assert.equal(process.platform, "win32");
const originalMute = process.argv.includes("--original-mute");
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve(originalMute ? "work/original-mute-room-" : "work/live-audio-room-"));
const children = new Set(),
  cases = [];
const browser = new TestBrowser(join(root, "browser"));
await mkdir(browser.profile);
const digest = (b) => createHash("sha256").update(b).digest("hex");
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
  constructor(directory, withCamera, frequency) {
    this.directory = directory;
    this.withCamera = withCamera;
    this.frequency = frequency;
    this.serial = 0;
    this.started = performance.now();
    this.trace = [];
    this.diagnosticSerial = 0;
    this.diagnostics = {};
    this.child = launch(
      resolve("target/debug/examples/recording_room_probe.exe"),
      [
        directory,
        origin,
        withCamera ? "mixed" : "audio-only",
        "manual",
        withCamera ? "live-av" : "live-audio",
        String(frequency),
      ],
      process.env,
      true,
    );
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      const m = JSON.parse(line);
      if (m.event === "preview") { this.latestPreview=m; this.previewSerial=(this.previewSerial||0)+1; return; }
      if (m.event === "audioDiagnostics") {
        this.latestDiagnostics = m.counters;
        this.latestOwners = m.captureOwners;
        this.latestCameraOwners=m.cameraOwners;
        this.originalMasks=m.originalMasks;
        this.diagnosticSerial++;
        return;
      }
      assert(!("inviteLink" in m));
      this.latest = m;
      this.serial++;
      const status = {
        phase: m.recorder?.phase,
        live: m.liveAudio,
        status: m.recorder?.status,
        error: m.recorder?.reason,
      };
      const signature = JSON.stringify(status);
      if (signature !== this.signature) {
        this.signature = signature;
        this.trace.push({
          afterMs: Math.round(performance.now() - this.started),
          ...status,
        });
      }
    });
  }
  send(value) {
    const serial = this.serial;
    this.child.stdin.write(JSON.stringify(value) + "\n");
    return serial;
  }
  async diagnostic(label, frames = []) {
    const serial = this.diagnosticSerial;
    this.send({ type: "audioDiagnostics" });
    const until = Date.now() + 10000;
    while (this.diagnosticSerial === serial && Date.now() < until)
      await delay(20);
    assert(this.diagnosticSerial > serial, "native audio diagnostic response");
    assert(this.latestDiagnostics);
    this.diagnostics[label] = this.latestDiagnostics;
    this.owners ??= {};
    this.owners[label] = this.latestOwners;
    this.cameraOwners??={};this.cameraOwners[label]=this.latestCameraOwners;
    assert.equal(this.latestCameraOwners.maximum,this.withCamera?1:0,"mixed room camera owners never overlap; audio-only opens no camera");
    if(this.withCamera){
      const c=this.latestCameraOwners;
      assert.equal(c.active,1,"independent consented camera stays open during audio-only pause");
      if(label==='beforeRecording'){assert.equal(c.originalOpens,0);assert.equal(c.liveOpens,1);}
      if(label==='initial'){assert.equal(c.originalOpens,1);assert.equal(c.liveOpens,c.liveEnds);}
      if(label==='afterRecording'){assert.equal(c.originalOpens,c.originalEnds);assert.equal(c.liveOpens,2);}
    }
    assert.equal(
      this.latestOwners.maximum,
      1,
      "first microphone never opened concurrently",
    );
    // Small failure evidence: timestamps only, no encoded or original media.
    await writeFile(
      join(this.directory, "audio-diagnostics.json"),
      JSON.stringify(
        {
          stages: this.diagnostics,
          cameraOwners:this.cameraOwners,
          lastObserved: frames.map(({ link, rtp }) => ({ link, rtp })),
        },
        null,
        2,
      ) + "\n",
    );
    return this.latestDiagnostics;
  }
  async wait(predicate, label, after = -1) {
    const until = Date.now() + 45000;
    while (Date.now() < until) {
      if (this.serial > after && this.latest && predicate(this.latest))
        return this.latest;
      if (
        this.latest?.recorder?.phase === "recording" &&
        this.latest.recorder.status?.sources.some((s) => s.error)
      )
        throw Error(
          `${label}: original source failed: ${JSON.stringify(this.latest.recorder.status)}`,
        );
      if (this.child.exitCode !== null)
        throw Error(`${label}: ${this.child.errors}`);
      await delay(50);
    }
    throw Error(
      `${label}: ${JSON.stringify({ error: this.latest?.error, phase: this.latest?.recorder?.phase, live: this.latest?.liveCamera, links: this.latest?.links })}`,
    );
  }
  async close() {
    if (this.child.exitCode !== null) return;
    const closed = once(this.child, "close");
    this.send({ type: "shutdown" });
    this.child.stdin.end();
    const [code] = await Promise.race([
      closed,
      delay(20000, undefined, { ref: false }).then(() => {
        throw Error("native joined shutdown");
      }),
    ]);
    assert.equal(code, 0, this.child.errors);
    await writeFile(
      join(this.directory, "native-stderr.log"),
      this.child.errors,
    );
    await writeFile(
      join(this.directory, "state-trace.json"),
      JSON.stringify(this.trace, null, 2) + "\n",
    );
    assert.equal(this.latest.sessionOpen, false);
    assert.equal(this.latest.liveAudio.active, false);
    assert.equal(this.latest.liveCamera.active, false);
  }
}
let native;
async function direct() {
  const snapshot = await native.wait(
    (s) =>
      s.links.length === 1 && s.links[0].controlOpen && s.links[0].filesOpen,
    "native RTC channels",
  );
  assert.equal(snapshot.links[0].audioError, "");
  assert.equal(snapshot.links[0].cameraError, "");
  await browser.wait(
    "s.mesh.remotes.size===1&&[...s.mesh.remotes.values()].every(r=>r.connection==='connected'&&r.control?.readyState==='open'&&r.files?.readyState==='open')",
    "Vue RTC channels",
  );
  const web = await browser.read(
    "(()=>{const r=[...s.mesh.remotes.values()][0];return{id:r.linkId,directions:r.pc.getTransceivers().map(t=>t.currentDirection)}})()",
  );
  assert.equal(web.id, snapshot.links[0].linkId);
  assert.deepEqual(web.directions, [
    "recvonly",
    native.withCamera ? "recvonly" : "inactive",
    "inactive",
  ]);
  return web.id;
}
async function report(take) {
  const child = launch(
    resolve("target/debug/examples/archive_probe.exe"),
    [join(native.directory, "archive")],
    process.env,
    true,
  );
  let out = "";
  child.stdout.on("data", (b) => (out += b));
  child.stdin.end(
    JSON.stringify({
      type: "report",
      recordingId: take.id,
      participantId: take.participantId,
    }) + "\n",
  );
  assert.equal((await once(child, "close"))[0], 0, child.errors);
  const r = out
    .trim()
    .split(/\r?\n/)
    .map((l) => JSON.parse(l))
    .find((e) => e.event === "report")?.report;
  assert(r);
  return r;
}

function fit(values, hz) {
  let ss = 0,
    cc = 0,
    sc = 0,
    ys = 0,
    yc = 0;
  values.forEach((y, n) => {
    const angle = (2 * Math.PI * hz * n) / 48000,
      s = Math.sin(angle),
      c = Math.cos(angle);
    ss += s * s;
    cc += c * c;
    sc += s * c;
    ys += y * s;
    yc += y * c;
  });
  const det = ss * cc - sc * sc,
    a = (ys * cc - yc * sc) / det,
    b = (yc * ss - ys * sc) / det;
  const amplitude = Math.hypot(a, b),
    phase = Math.atan2(b, a);
  const rms = Math.sqrt(
    values.reduce(
      (sum, v, n) =>
        sum +
        (v -
          a * Math.sin((2 * Math.PI * hz * n) / 48000) -
          b * Math.cos((2 * Math.PI * hz * n) / 48000)) **
          2,
      0,
    ) / values.length,
  );
  return { phase, amplitude, rms, finite: values.every(Number.isFinite) };
}
async function decodeOpus(collection = "audioFrames") {
  const code = String(fit);
  return browser.act(
    "const fit=(" +
      code +
      "),hz=" +
      native.frequency +
      ";" +
      "const output=[];let run=[],previous;const runs=[];for(const frame of globalThis[" +
      JSON.stringify(collection) +
      "]){if(previous&&(frame.link!==previous.link||((frame.rtp-previous.rtp)>>>0)!==960)){runs.push(run);run=[];}run.push(frame);previous=frame;}if(run.length)runs.push(run);" +
      'for(const [generation,frames] of runs.entries()){let error;const decoder=new AudioDecoder({error:e=>{error=e.name},output:data=>{try{const index=Math.round(data.timestamp/20000),frame=frames[index];if(!frame)throw Error("unmapped decoded frame");const pcm=new Float32Array(data.numberOfFrames);data.copyTo(pcm,{planeIndex:0,format:"f32-planar"});output.push({...frame,run:generation,index,sampleRate:data.sampleRate,channels:data.numberOfChannels,count:pcm.length,...fit(pcm,hz)});}finally{data.close();}}});' +
      'try{decoder.configure({codec:"opus",sampleRate:48000,numberOfChannels:1});for(const [index,frame] of frames.entries())decoder.decode(new EncodedAudioChunk({type:"key",timestamp:index*20000,data:Uint8Array.from(frame.data)}));await decoder.flush();if(error)throw Error(error);}finally{decoder.close();}}return output;',
  );
}
function cadence(frames) {
  assert(frames.length >= 25);
  let missing = 0;
  for (let n = 1; n < frames.length; n++) {
    assert.equal(frames[n].link, frames[n - 1].link);
    const delta = (frames[n].rtp - frames[n - 1].rtp) >>> 0;
    assert.equal(
      delta % 960,
      0,
      "no unexpected resampler discontinuity in uninterrupted fixture",
    );
    assert(delta >= 960);
    missing += delta / 960 - 1;
  }
  assert(
    missing <= 2,
    "uninterrupted live RTP timestamp gaps exceed fixture limit: " + missing,
  );
  return { observed: frames.length, missing };
}
function validate(frames, expectedLinks = 2, minimum = 80) {
  assert(frames.length >= minimum);
  const groups = Map.groupBy(frames, (f) => f.link);
  assert.equal(groups.size, expectedLinks);
  let phaseError = 0,
    maxRms = 0,
    minAmplitude = 1,
    maxAmplitude = 0,
    gaps = 0,
    checked = 0,
    warmup = 0,
    bytes = 0,
    maxPacket = 0;
  for (const group of groups.values()) {
    const stable = group.filter((f) => f.index >= 5);
    assert(stable.length >= 20);
    const first = stable[0];
    let previous;
    for (const frame of group) {
      assert.equal(frame.sampleRate, 48000);
      assert.equal(frame.channels, 1);
      assert.equal(frame.count, 960);
      assert(frame.finite);
      assert(frame.data.length > 0 && frame.data.length <= 1200);
      assert.equal(
        frame.data[0] & 4,
        0,
        "encoded mono, SDP capability remains two channels",
      );
      bytes += frame.data.length;
      maxPacket = Math.max(maxPacket, frame.data.length);
      if (previous !== undefined) {
        const delta = (frame.rtp - previous) >>> 0;
        assert(delta >= 960);
        if (delta !== 960) gaps++;
      }
      previous = frame.rtp;
      if (frame.index < 5) {
        warmup++;
        continue;
      }
      assert(
        frame.amplitude > 0.06 && frame.amplitude < 0.09,
        "decoded first microphone channel mean amplitude: " + frame.amplitude,
      );
      assert(frame.rms < 0.004, "Opus synthetic sinusoid RMS: " + frame.rms);
      const elapsed = (frame.rtp - first.rtp) >>> 0,
        angle =
          frame.phase -
          first.phase -
          (2 * Math.PI * native.frequency * elapsed) / 48000;
      const error = Math.abs(Math.atan2(Math.sin(angle), Math.cos(angle)));
      assert(
        error < 0.08,
        "RTP delta versus independently decoded source phase: " + error,
      );
      phaseError = Math.max(phaseError, error);
      maxRms = Math.max(maxRms, frame.rms);
      minAmplitude = Math.min(minAmplitude, frame.amplitude);
      maxAmplitude = Math.max(maxAmplitude, frame.amplitude);
      checked++;
    }
  }
  return {
    packets: frames.length,
    samples: frames.length * 960,
    generations: groups.size,
    stablePacketsChecked: checked,
    startupPacketsDecoded: warmup,
    maxPhaseErrorRad: phaseError,
    maxRms,
    minAmplitude,
    maxAmplitude,
    gaps,
    encodedBytes: bytes,
    maxPacketBytes: maxPacket,
    averagePayloadBitrate: (bytes * 8) / (frames.length * 0.02),
  };
}
function wav(bytes, rate, channels) {
  assert.equal(bytes.toString("ascii", 0, 4), "RIFF");
  assert.equal(bytes.toString("ascii", 8, 12), "WAVE");
  let data,
    format = false;
  for (let p = 12; p + 8 <= bytes.length;) {
    const kind = bytes.toString("ascii", p, p + 4),
      length = bytes.readUInt32LE(p + 4),
      start = p + 8;
    assert(start + length <= bytes.length);
    if (kind === "fmt ") {
      assert.equal(bytes.readUInt16LE(start), 3);
      assert.equal(bytes.readUInt16LE(start + 2), channels);
      assert.equal(bytes.readUInt32LE(start + 4), rate);
      assert.equal(bytes.readUInt16LE(start + 14), 32);
      format = true;
    }
    if (kind === "data") data = bytes.subarray(start, start + length);
    p = start + length + (length & 1);
  }
  assert(format && data);
  return data;
}
async function originals(take, r) {
  assert.equal(r.complete, true);
  assert.equal(r.tracks.length, native.withCamera ? 3 : 2);
  const completion = JSON.parse(await readFile(join(
    native.directory, "archive", "local", take.id, take.participantId, "completion.json",
  ), "utf8"));
  assert.equal(completion.recordingId, take.id);
  assert.equal(completion.participantId, take.participantId);
  let sampleFrames = 0,
    channelValues = 0,
    checkedFiles = 0;
  let sharedWindow;
  const audioMasks=[];
  for (const track of r.tracks.filter((t) => t.kind === "audio")) {
    assert.equal(track.kind, "audio");
    const stereo = track.label.endsWith("1"),
      rate = stereo ? 44100 : 48000,
      channels = stereo ? 2 : 1;
    assert.equal(track.sampleRate, rate);
    assert.equal(track.channels, channels);
    let offset = 0,
      first;
    let firstMasked, lastMasked, rawBefore=0,rawAfter=0,masked=0;
    for (const segment of r.segments
      .filter((s) => s.trackId === track.trackId)
      .sort((a, b) => a.sequence - b.sequence)) {
      if (first === undefined) first = segment.sampleStart;
      assert.equal(segment.sampleStart, first + offset);
      const bytes = await readFile(
        join(
          native.directory,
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
      assert.equal(digest(bytes), segment.sha256);
      assert.equal(bytes.length, segment.byteLength);
      const pcm = wav(bytes, rate, channels);
      assert.equal(pcm.length, segment.sampleCount * channels * 4);
      for (let n = 0; n < segment.sampleCount; n++) {
        const position = offset + n,
          expected = stereo
            ? Math.fround(
                Math.fround(
                  Math.sin((2 * Math.PI * native.frequency * (first + position)) / 44100),
                ) * Math.fround(0.3),
              )
            : (position % 257) / 256 - 0.5;
        const actual=pcm.readFloatLE(n*channels*4);
        if(originalMute && actual===0 && Math.abs(expected)>1e-7){
          assert.equal(rawAfter,0,"one contiguous original mask interval");
          firstMasked??=position;lastMasked=position;masked++;
        } else {
          assert(Math.abs(actual - expected) < 1e-7);
          if(Math.abs(expected)>1e-7){if(firstMasked===undefined)rawBefore++;else rawAfter++;}
        }
        if (stereo) {
          const right=pcm.readFloatLE((n*2+1)*4);
          if(originalMute&&actual===0)assert(right===0,"both channels contain zero");
          else assert.equal(right,-actual*0.5);
        }
      }
      offset += segment.sampleCount;
      sampleFrames += segment.sampleCount;
      channelValues += segment.sampleCount * channels;
      checkedFiles++;
    }
    assert(
      offset >= rate * 3,
      "original audio continued through live pause/rebuild",
    );
    if (stereo) {
      const { startMs, stopMs } = completion.timing;
      const expectedFirst = Math.ceil(startMs * rate / 1000);
      const expectedEnd = Math.ceil(stopMs * rate / 1000);
      assert.equal(first, expectedFirst, "first original frame at agreed take start");
      assert.equal(first + offset, expectedEnd, "last original frame before agreed take stop");
      sharedWindow = { first, end: expectedEnd, rate };
    }
    if(originalMute){assert(masked>=rate*0.5);assert(rawBefore>=rate*0.5&&rawAfter>=rate*0.5);audioMasks.push({trackId:track.trackId,rate,firstMasked,lastMasked,masked,rawBefore,rawAfter});}
  }
  let videoFrames = 0;
  let blackFrames=0,rawVideoBefore=0,rawVideoAfter=0;
  for (const track of r.tracks.filter((t) => t.kind === "video")) {
    for (const segment of r.segments
      .filter((s) => s.trackId === track.trackId)
      .sort((a, b) => a.sequence - b.sequence)) {
      const bytes = await readFile(
        join(
          native.directory,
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
      const frames =
        await browser.act(`const m=await import(${JSON.stringify(mediabunnyUrl)}),bytes=Uint8Array.from(atob(${JSON.stringify(bytes.toString("base64"))}),c=>c.charCodeAt(0));
        const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});try{const track=await input.getPrimaryVideoTrack(),canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d',{willReadFrequently:true}),out=[];
          for await(const f of new m.VideoSampleSink(track).samples()){f.draw(ctx,0,0);out.push({at:Math.round(f.timestamp*1e6),duration:Math.round(f.duration*1e6),width:f.displayWidth,height:f.displayHeight,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});f.close();}return out;}finally{input.dispose();}`);
      assert.equal(frames.length, segment.frameCount);
      let end = 0;
      for (const frame of frames) {
        assert.equal(frame.at, end);
        assert.equal(frame.width, 320);
        assert.equal(frame.height, 180);
        const luma = Math.round(
          ((32 + 3 * (videoFrames % 60) - 16) * 255) / 219,
        );
        if(originalMute && frame.pixel.slice(0,3).every(v=>v<=5)){
          assert.equal(rawVideoAfter,0,"one contiguous black original interval");blackFrames++;
        }else{
          for (const value of frame.pixel.slice(0, 3))assert(Math.abs(value - luma) <= 12);
          if(blackFrames)rawVideoAfter++;else rawVideoBefore++;
        }
        end += frame.duration;
        videoFrames++;
      }
      assert.equal(end, segment.mediaDurationUs);
      checkedFiles++;
    }
    assert(videoFrames >= 90);
    if(originalMute){assert(blackFrames>=15);assert(rawVideoBefore>=15&&rawVideoAfter>=15);}
  }
  let maskWarnings=[];
  if(originalMute){
    maskWarnings=completion.sources.map(s=>({trackId:s.trackId,warning:s.warning}));
    assert.equal(maskWarnings.length,r.tracks.length);
    for(const entry of maskWarnings){assert(r.tracks.some(t=>t.trackId===entry.trackId));assert.match(entry.warning,/Originalmaske: [1-9][0-9]* zugelassene/);}
  }
  assert(sharedWindow);
  return { sampleFrames, channelValues, checkedFiles, videoFrames, sharedWindow, ...(originalMute?{audioMasks,blackFrames,rawVideoBefore,rawVideoAfter,maskWarnings}:{}) };
}
async function liveVideoDuringMask(){
  const samples=await browser.act(`const r=[...s.mesh.remotes.values()][0],video=document.createElement('video');video.muted=true;video.autoplay=true;video.playsInline=true;video.srcObject=new MediaStream(r.stream.getVideoTracks());document.body.append(video);
    try{await video.play();if(video.readyState<2)await new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('mask live video readiness')),8000);video.addEventListener('loadeddata',()=>{clearTimeout(timer);resolve();},{once:true});});
      const canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d',{willReadFrequently:true}),samples=[];
      return await new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('mask live video frames')),8000);const frame=(_now,m)=>{try{ctx.clearRect(0,0,320,180);ctx.drawImage(video,0,0,320,180);let index=0;const marker=[];for(let bit=0;bit<16;bit++){const pixel=Array.from(ctx.getImageData(Math.floor((bit+.5)*320/16),157,1,1).data);marker.push(pixel);if(pixel[0]>128)index|=1<<bit;}samples.push({rtp:m.rtpTimestamp,width:m.width,height:m.height,readyState:video.readyState,index,marker,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});if(samples.length>=12){clearTimeout(timer);resolve(samples);}else video.requestVideoFrameCallback(frame);}catch(e){clearTimeout(timer);reject(e);}};video.requestVideoFrameCallback(frame);});
    }finally{video.pause();video.srcObject=null;video.remove();}`);
  assert(samples.length>=12);const first=samples[0];
  for(const f of samples){
    assert.equal(f.width,320);assert.equal(f.height,180);assert.equal(f.pixel[3],255);assert(f.readyState>=2);
    assert.equal(typeof f.rtp,'number');assert(Math.abs(((f.rtp-first.rtp)>>>0)-(f.index-first.index)*3000)<=2);
    for(let bit=0;bit<16;bit++)for(const value of f.marker[bit].slice(0,3))assert(Math.abs(value-(f.index&(1<<bit)?224:19))<=15);
    const y=Math.round(((32+3*(f.index%60)-16)*255)/219);for(const value of f.pixel.slice(0,3))assert(Math.abs(value-y)<=12);
  }
  return samples;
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
  await browser.act(`globalThis.audioFrames=[];globalThis.audioPipelines=[];globalThis.audioErrors=[];globalThis.audioAborts=[];
    const Original=globalThis.RTCPeerConnection;
    globalThis.RTCPeerConnection=class extends Original {
      constructor(config){super({...config,encodedInsertableStreams:true});
        this.addEventListener('track',event=>{
          const pc=this,streams=event.receiver.createEncodedStreams(),abort=new AbortController();audioAborts.push(abort);
          const pipeline=streams.readable.pipeThrough(new TransformStream({transform(frame,controller){
            const r=[...s.mesh.remotes.values()].find(r=>r.pc===pc);
            if(event.track.kind==='audio'&&audioFrames.length<2000)audioFrames.push({link:r?.linkId,rtp:frame.timestamp,data:Array.from(new Uint8Array(frame.data))});
            controller.enqueue(frame);
          }})).pipeTo(streams.writable,{signal:abort.signal}).catch(e=>{if(e.name!=='AbortError')audioErrors.push(e.name);});
          audioPipelines.push(pipeline);
        });
      }
    };`);
  await browser.act(
    `s.setName('Synthetic live receiver');await s.diagnosticStorage();await s.capture.synthetic();await s.mesh.pause(true);await s.setQuality('720');s.invalidate();`,
  );
  await browser.wait(
    "s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))",
    "Web synthetic readiness",
  );
  await browser.act(
    "s.roomName='Synthetic live audio';await s.createRoom();s.exportAll=async()=>{};",
  );
  await browser.wait("s.room.connected", "Web host");
  const webId = await browser.read("s.room.credentials.participantId"),
    link = await browser.read("s.invitation()");
  for (const { offerer, withCamera } of [false, true].flatMap((withCamera) =>
    [true, false].map((offerer) => ({ offerer, withCamera })),
  )) {
    native = new Native(
      join(
        root,
        (withCamera ? "av-" : "audio-") +
          (offerer ? "native-offerer" : "web-offerer"),
      ),
      withCamera,
      offerer ? 660 : 6000,
    );
    await native.wait(
      (s) => s.archive.available && !s.busy,
      "isolated native archive",
    );
    const response = await fetch(origin + "/api/rooms/join", {
      method: "POST",
      headers: { "Content-Type": "application/json", Origin: origin },
      body: JSON.stringify({
        name: "Synthetic live audio",
        inviteToken: new URLSearchParams(new URL(link).hash.slice(1)).get(
          "invite",
        ),
      }),
    });
    assert(response.ok);
    const credentials = await response.json();
    // This fixture owns the ephemeral coordinator key. Only participant ordering
    // is fixed; Rust still authenticates and signals through its normal actor.
    credentials.participantId = offerer
      ? "00000000-0000-4000-8000-000000000001"
      : "ffffffff-ffff-4fff-bfff-ffffffffffff";
    assert.equal(credentials.participantId < webId, offerer);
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
      key = digest(endpoint) + "-" + credentials.roomId;
    await mkdir(join(native.directory, "profile", "rooms"), {
      recursive: true,
    });
    await writeFile(
      join(native.directory, "profile", "rooms", key + ".json"),
      JSON.stringify({
        version: 1,
        endpoint,
        name: "Synthetic live audio",
        credentials,
      }),
      { flag: "wx" },
    );
    native.send({ type: "resume", key });
    await native.wait(
      (s) =>
        s.connected &&
        s.clock.synchronized &&
        s.participants.filter((p) => p.connected).every((p) => p.ready),
      "real room/clock/source readiness",
    );
    const initialLink = await direct();

    await native.wait(
      (s) => s.recorder.phase === "idle" && s.liveAudio.active,
      "live microphone before recording",
    );
    await browser.wait(
      "audioFrames.length>=40",
      "idle Opus before any recording",
    );
    const beforeRecording = validate(await decodeOpus(), 1, 25);
    const idleInitialCadence = cadence(await browser.read("audioFrames"));
    const rawBefore = (
      await readdir(join(native.directory, "archive"), { recursive: true })
    ).filter((p) => !p.endsWith(".lock"));
    assert.deepEqual(
      rawBefore,
      [],
      "live-only capture creates no recording, segment or metadata",
    );
    await native.diagnostic("beforeRecording");
    assert.equal(native.latestOwners.originalOpens, 0);
    const idlePause = native.send({ type: "liveAudio", enabled: false });
    await native.wait(
      (s) => !s.liveAudio.enabled && !s.liveAudio.active,
      "idle pause",
      idlePause,
    );
    await delay(300);
    await native.diagnostic("idlePaused");
    assert.equal(
      native.latestOwners.active,
      0,
      "idle pause actually closed the input",
    );
    const idlePaused = await browser.read("audioFrames.length");
    await delay(250);
    assert.equal(await browser.read("audioFrames.length"), idlePaused);
    assert.equal(await direct(), initialLink);
    const idleResume = native.send({ type: "liveAudio", enabled: true });
    await native.wait((s) => s.liveAudio.active, "idle resume", idleResume);
    await browser.wait(
      "audioFrames.length>=" + String(idlePaused + 30),
      "fresh idle microphone packets",
    );
    await native.diagnostic("idleResumed");
    assert.equal(native.latestOwners.liveOpens, 2);
    const sharedOwner = native.latestOwners;
    // Hold the other participant's actual preparation while retaining the
    // established RTC connection and the advancing synthetic microphone.
    await browser.act(`
      globalThis.audioFrames=[];
      const store=s.store,preflight=store.preflight;
      globalThis.peerPreparation={};
      const gate=new Promise(resolve=>{peerPreparation.release=resolve;});
      store.preflight=async function(...args) {
        this.preflight=preflight;
        peerPreparation.entered=performance.now();
        await gate;
        return preflight.apply(this,args);
      };
    `);
    await browser.wait("audioFrames.length>=20", "RTP baseline before Prepare");
    await browser.act("await s.record();");
    await browser.wait("Number.isFinite(peerPreparation.entered)", "second peer waiting to prepare");
    await native.wait(
      (s) => s.recorder.phase === "prepared" && s.liveAudio.active,
      "native ready with live microphone while the second peer waits",
    );
    const waitingFrames = await browser.read("audioFrames.length");
    await delay(2000);
    assert.equal(await browser.read("s.room.state.take.phase"), "preparing");
    assert.equal(native.latest.recorder.phase, "prepared");
    assert((await browser.read("audioFrames.length")) >= waitingFrames + 80,
      "two seconds of live media during peer preparation");
    await native.diagnostic("awaitingPeer");
    assert.deepEqual(native.latestOwners, sharedOwner);
    await browser.act("peerPreparation.release();");
    const started = await native.wait(
      (s) => s.recorder.phase === "recording" && s.liveAudio.active,
      "live audio with original capture",
    );
    const take = {
      id: started.recorder.recordingId,
      participantId: started.participantId,
    };
    await delay(1250);
    const startCadence = cadence(await browser.read("audioFrames"));
    await browser.act("globalThis.audioFrames=[];");
    await browser.wait(
      "audioFrames.length>=50",
      "received Opus source packets",
    );
    const initialFrames = await browser.read("audioFrames");
    await native.diagnostic("initial", initialFrames);
    assert.deepEqual(native.latestOwners, sharedOwner);
    const initialCadence = cadence(initialFrames);
    const getStats = () =>
      browser.act(
        "const r=[...s.mesh.remotes.values()][0],all=[...await r.pc.getStats()].map(([,v])=>v),a=all.find(x=>x.type==='inbound-rtp'&&x.kind==='audio');return{codec:all.find(x=>x.id===a?.codecId),packets:a?.packetsReceived,samples:a?.totalSamplesReceived,energy:a?.totalAudioEnergy,duration:a?.totalSamplesDuration,video:all.filter(x=>x.type==='inbound-rtp'&&x.kind==='video').reduce((sum,x)=>sum+(x.framesDecoded||0),0)};",
      );
    const stats = await getStats();
    let maskedLiveVideo=[];
    assert.equal(stats.codec.mimeType, "audio/opus");
    assert.equal(stats.codec.clockRate, 48000);
    assert(
      stats.packets >= 50 &&
        stats.samples > 4800 &&
        stats.energy > 0 &&
        stats.duration > 0,
      "browser actually decodes audio",
    );
    if(originalMute){
      const previewBefore=native.previewSerial||0;
      native.send({type:'originalMute',audio:true,video:true});
      await native.diagnostic('originalMasked');
      assert.deepEqual(native.originalMasks,{audio:true,video:true});
      assert.deepEqual(native.latestOwners, sharedOwner);
      const before=await browser.read('audioFrames.length');
      await browser.wait('audioFrames.length>='+String(before+50),'live tone continues through original mute');
      // Full existing strict independent Opus content decoder; no mask exemption
      // on the live branch, even while both original kinds are masked.
      validate(await decodeOpus(),1,25);
      const during=await getStats();assert(during.packets>stats.packets&&during.energy>stats.energy);
      if(withCamera){
        assert(during.video>stats.video);assert(native.previewSerial>previewBefore);assert(native.latestPreview.active);assert(native.latestPreview.pixel.slice(0,3).some(v=>v>5));
        maskedLiveVideo=await liveVideoDuringMask();
        await writeFile(join(native.directory,'masked-live-video.json'),JSON.stringify(maskedLiveVideo)+'\n');
      }
      assert.equal(await direct(),initialLink);
      native.send({type:'originalMute',audio:false,video:false});
      await native.diagnostic('originalUnmasked');
      assert.deepEqual(native.originalMasks,{audio:false,video:false});
      assert(native.latest.liveAudio.active);if(withCamera)assert(native.latest.liveCamera.active);
    }
    const pause = native.send({ type: "liveAudio", enabled: false });
    await native.wait(
      (s) => !s.liveAudio.enabled && !s.liveAudio.active,
      "explicit pause",
      pause,
    );
    await browser.wait(
      "s.room.state.peers.find(p=>p.id===" +
        JSON.stringify(credentials.participantId) +
        ")?.media.micMuted===true",
      "coordinator microphone pause",
    );
    await delay(300);
    const paused = await browser.read("audioFrames.length");
    await delay(300);
    assert.equal(
      await browser.read("audioFrames.length"),
      paused,
      "no encoded packets while paused",
    );
    if (withCamera) {
      assert(native.latest.liveCamera.active);
      assert(
        (await getStats()).video > stats.video,
        "camera decode continues while only audio is paused",
      );
      const media = await browser.read(
        "s.room.state.peers.find(p=>p.id===" +
          JSON.stringify(credentials.participantId) +
          ").media",
      );
      assert.equal(media.camMuted, false);
      assert.equal(media.livePaused, false);
    }
    assert.equal(
      await direct(),
      initialLink,
      "pause preserves channels and SDP",
    );
    // Exercise a timestamp gap on the same RTP source before replacing transport.
    const resume = native.send({ type: "liveAudio", enabled: true });
    await native.wait((s) => s.liveAudio.active, "same-link resume", resume);
    await browser.wait(
      "audioFrames.length>=" + String(paused + 30),
      "same-link PCM content resumes",
    );
    const resumedFrames = await browser.read(
      "audioFrames.slice(" + paused + ")",
    );
    await native.diagnostic("resumed", resumedFrames);
    const resumedCadence = cadence(resumedFrames);
    const secondPause = native.send({ type: "liveAudio", enabled: false });
    await native.wait(
      (s) => !s.liveAudio.active && !s.liveAudio.enabled,
      "pause before transport rebuild",
      secondPause,
    );
    await browser.act("[...s.mesh.remotes.values()][0].control.close();");
    await native.wait(
      (s) =>
        s.links.length === 1 &&
        s.links[0].linkId !== initialLink &&
        s.links[0].controlOpen &&
        s.links[0].filesOpen,
      "real RTC rebuild while paused",
    );
    const rebuilt = await direct();
    assert.notEqual(rebuilt, initialLink);
    assert.equal(native.latest.recorder.recordingId, take.id);
    assert.equal(native.latest.recorder.phase, "recording");
    assert(!native.latest.liveAudio.enabled && !native.latest.liveAudio.active);
    const finalResume = native.send({ type: "liveAudio", enabled: true });
    await native.wait(
      (s) => s.liveAudio.active,
      "new-link resume",
      finalResume,
    );
    await browser.wait(
      "audioFrames.filter(f=>f.link===" +
        JSON.stringify(rebuilt) +
        ").length>=40",
      "new-link audio decoded",
    );
    const finalStats = await getStats();
    const rebuiltFrames = await browser.read(
      "audioFrames.filter(f=>f.link===" + JSON.stringify(rebuilt) + ")",
    );
    await native.diagnostic("rebuilt", rebuiltFrames);
    assert.deepEqual(native.latestOwners, sharedOwner);
    const rebuiltCadence = cadence(rebuiltFrames);
    assert(finalStats.energy > 0 && finalStats.samples > 4800);
    const frames = await browser.act(
      "globalThis.frozenAudioFrames=audioFrames.slice();return frozenAudioFrames;",
    );
    const decoded = await decodeOpus("frozenAudioFrames");
    const checked = validate(decoded);
    await browser.act("await s.record();");
    await native.wait(
      (s) =>
        s.recorder.phase === "finished" &&
        s.recorder.status.state === "saved" &&
        s.liveAudio.active,
      "original saved with live microphone still active",
    );
    await native.diagnostic("afterRecording");
    assert.deepEqual(native.latestOwners, sharedOwner);
    await browser.wait(
      `audioFrames.length>=${frames.length + 20}`,
      "RTP advances past Stop on the same connection",
    );
    const stopCadence = cadence((await browser.read("audioFrames")).filter((f) => f.link === rebuilt));
    await delay(300);
    await browser.act("globalThis.audioFrames=[];");
    await browser.wait(
      "audioFrames.length>=35",
      "new idle audio after recording",
    );
    const afterRecording = validate(await decodeOpus(), 1, 25);
    const idleFinalCadence = cadence(await browser.read("audioFrames"));
    const localFiles = await readdir(
      join(native.directory, "archive", "local"),
      { recursive: true },
    );
    const retained = [];
    for (const p of localFiles) {
      const path = join(native.directory, "archive", "local", p),
        s = await stat(path);
      if (s.isFile() && !p.endsWith(".lock"))
        retained.push({
          path,
          bytes: s.size,
          mtime: s.mtimeMs,
          hash: digest(await readFile(path)),
        });
    }
    const finalPause = native.send({ type: "liveAudio", enabled: false });
    await native.wait(
      (s) => !s.liveAudio.active && !s.liveAudio.enabled,
      "final idle pause",
      finalPause,
    );
    await delay(300);
    const end = await browser.read("audioFrames.length");
    await delay(300);
    assert.equal(
      await browser.read("audioFrames.length"),
      end,
      "no late audio after idle pause",
    );
    await native.diagnostic("stopped", frames);
    assert.equal(native.latestOwners.active, 0);
    for (const f of retained) {
      const s = await stat(f.path);
      assert.equal(s.size, f.bytes);
      assert.equal(s.mtimeMs, f.mtime);
      assert.equal(digest(await readFile(f.path)), f.hash);
    }
    assert.equal(
      (
        await readdir(join(native.directory, "archive", "local"), {
          withFileTypes: true,
        })
      ).filter((d) => d.isDirectory()).length,
      1,
      "idle cycles created no extra recording",
    );
    await writeFile(
      join(native.directory, "received-opus.json"),
      JSON.stringify({ frames, decoded }) + "\n",
    );
    await native.close();
    const inventory = await report(take),
      original = await originals(take, inventory);
    assert(
      original.sampleFrames > checked.samples,
      "original frames kept across downsampling/pause",
    );
    cases.push({
      originalMute,
      ...(originalMute?{maskedLiveVideo}:{}),
      withCamera,
      frequency: native.frequency,
      cadence: {
        prepareAndStart: startCadence,
        stop: stopCadence,
        idleInitial: idleInitialCadence,
        idleFinal: idleFinalCadence,
        initial: initialCadence,
        resumed: resumedCadence,
        rebuilt: rebuiltCadence,
      },
      diagnostics: native.diagnostics,
      captureOwners: native.owners,
      cameraCaptureOwners:native.cameraOwners,
      beforeRecording,
      afterRecording,
      noOriginalsBeforeTake: true,
      idlePauseClosedInput: true,
      microphoneKeptOpenAcrossTake: true,
      afterTakeFilesUnchanged: true,
      sdpOfferer: offerer ? "native" : "web",
      ...checked,
      original,
      originalComplete: true,
      pausePreservedChannels: true,
      rebuildWhilePausedPreservedTake: true,
      codec: stats.codec.mimeType,
      clockRate: stats.codec.clockRate,
      browserDecoded: true,
    });
    console.log(JSON.stringify(cases.at(-1)));
    await browser.wait("s.mesh.remotes.size===0", "retired native peer");
    await browser.act("globalThis.audioFrames=[];");
  }
  await browser.act(
    "for(const a of audioAborts)a.abort();await Promise.all(audioPipelines);",
  );
  assert.deepEqual(await browser.read("audioErrors"), []);
  assert.deepEqual(browser.failures, []);
} finally {
  let error;
  try {
    await native?.close();
  } catch (e) {
    error = e;
  }
  const cleanup = await Promise.allSettled([
    browser.stop(),
    ...[...children].map(stop),
  ]);
  for (const r of cleanup) if (r.status === "rejected") throw r.reason;
  assert.equal(children.size, 0);
  console.log("Disposable synthetic profiles retained: " + root);
  if (error) throw error;
}
const result = {
  root,
  browser: browser.version,
  cases,
  unhandledOrCsp: browser.failures.length,
  remainingOwnedChildren: children.size,
  devicesOpened: false,
  scope: originalMute ? "Synthetic original-only audio silence and camera black during a take, with independent live decoding and uninterrupted microphone ownership. Exact original sample window verified in both SDP roles and audio-only/mixed layouts." :
    "Synthetic 44.1-kHz stereo PCM and 48-kHz mono Opus through real coordinator, Vue and WebRTC. A two-second peer preparation delay, continuous RTP through Prepare/Start and Stop, one microphone owner and exact original WAV sample bounds in both SDP roles and audio-only/mixed layouts.",
};
await writeFile(
  join(root, "result.json"),
  JSON.stringify(result, null, 2) + "\n",
);
console.log(JSON.stringify(result, null, 2));
