// Actual room/RTC camera output from the separate bounded MFT live encoder to Vue.
// Synthetic sources, disposable profiles and loopback services only.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, createHmac, randomBytes, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readFile, writeFile, readdir, stat } from "node:fs/promises";
import { createServer } from "node:net";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";

assert.equal(process.platform, "win32");
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/live-room-"));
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
  constructor(directory) {
    this.directory = directory;
    this.serial = 0;
    this.started = performance.now();
    this.trace = [];
    this.diagnosticSerial=0;this.owners={};
    this.child = launch(
      resolve("target/debug/examples/recording_room_probe.exe"),
      [directory, origin, "video-hd", "manual", "live"],
      process.env,
      true,
    );
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      const m = JSON.parse(line);
      if (m.event === "preview") {this.preview=m;return;}
      if (m.event === "audioDiagnostics") {this.latestOwners=m.cameraOwners;this.diagnosticSerial++;return;}
      assert(!("inviteLink" in m));
      this.latest = m;
      this.serial++;
      const status = {
        phase: m.recorder?.phase,
        live: m.liveCamera,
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
  async diagnostic(label) {
    const serial=this.diagnosticSerial;this.send({type:"audioDiagnostics"});
    const until=Date.now()+10000;
    while(this.diagnosticSerial===serial&&Date.now()<until)await delay(20);
    assert(this.diagnosticSerial>serial,"native camera owner response");
    assert.equal(this.latestOwners.maximum,1,"camera source owners never overlap");
    this.owners[label]=this.latestOwners;return this.latestOwners;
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
  assert.equal(snapshot.links[0].cameraError, "");
  await browser.wait(
    "s.mesh.remotes.size===1&&[...s.mesh.remotes.values()].every(r=>r.connection==='connected'&&r.control?.readyState==='open'&&r.files?.readyState==='open')",
    "Vue RTC channels",
  );
  const web = await browser.read(
    "(()=>{const r=[...s.mesh.remotes.values()][0];return{id:r.linkId,directions:r.pc.getTransceivers().map(t=>t.currentDirection)}})()",
  );
  assert.equal(web.id, snapshot.links[0].linkId);
  assert.deepEqual(web.directions, ["inactive", "recvonly", "inactive"]);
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
async function decodeOriginal(take, r) {
  assert.equal(r.complete, true);
  assert.equal(r.tracks.length, 1);
  assert.equal(r.tracks[0].kind, "video");
  let frames = 0;
  for (const segment of [...r.segments].sort(
    (a, b) => a.sequence - b.sequence,
  )) {
    const t = r.tracks[0],
      bytes = await readFile(
        join(
          native.directory,
          "archive",
          "local",
          take.id,
          take.participantId,
          "tracks",
          t.trackId,
          t.epochId,
          segment.fileName,
        ),
      );
    assert.equal(bytes.length, segment.byteLength);
    assert.equal(digest(bytes), segment.sha256);
    const decoded =
      await browser.act(`const m=await import(${JSON.stringify(mediabunnyUrl)}),bytes=Uint8Array.from(atob(${JSON.stringify(bytes.toString("base64"))}),c=>c.charCodeAt(0));
      const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});try{const t=await input.getPrimaryVideoTrack(),c=new OffscreenCanvas(1280,720),ctx=c.getContext('2d',{willReadFrequently:true}),out=[];
      for await(const f of new m.VideoSampleSink(t).samples()){f.draw(ctx,0,0);out.push({at:Math.round(f.timestamp*1e6),duration:Math.round(f.duration*1e6),width:f.displayWidth,height:f.displayHeight,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});f.close();}return out;}finally{input.dispose();}`);
    assert.equal(decoded.length, segment.frameCount);
    let end = 0;
    for (const f of decoded) {
      assert.equal(f.at, end);
      assert.equal(f.width, 1280);
      assert.equal(f.height, 720);
      const luma = Math.round(((32 + 3 * (frames % 60) - 16) * 255) / 219);
      for (const value of f.pixel.slice(0, 3))
        assert(Math.abs(value - luma) <= 12);
      assert.equal(f.pixel[3], 255);
      end += f.duration;
      frames++;
    }
    assert.equal(end, segment.mediaDurationUs);
  }
  return frames;
}
function validateLive(samples,generations=2,minimum=30) {
  assert(samples.length >= minimum, "decoded live frames missing");
  const byLink = Map.groupBy(samples, (s) => s.link);
  assert.equal(byLink.size, generations, "expected transport generations decoded");
  let checked = 0;
  const firstPictures = [];
  for (const group of byLink.values()) {
    const first = group[0];
    assert.equal(typeof first.rtp, "number", "RTP timestamp metadata");
    // The source encodes its own 16-bit counter in a synthetic luma band.
    // Do not infer source identity/phase from a receiver timestamp or gray level.
    assert(Number.isInteger(first.index));
    firstPictures.push({
      sourceIndex: first.index,
      firstPresentedFrames: first.presented,
      firstPixel: first.pixel[0],
    });
    for (const f of group) {
      assert.equal(f.width, 640);
      assert.equal(f.height, 360);
      const ticks = (f.rtp - first.rtp) >>> 0;
      assert(
        Number.isInteger(f.index) && f.index >= first.index && f.index < 600,
      );
      assert(
        Math.abs(ticks - (f.index - first.index) * 3000) <= 2,
        "RTP timestamp matches independently decoded source counter",
      );
      for (let bit = 0; bit < 16; bit++) {
        const expected = f.index & (1 << bit) ? 224 : 19;
        for (const v of f.marker[bit].slice(0, 3))
          assert(Math.abs(v - expected) <= 15,`source ${f.index}, bit ${bit}, marker ${JSON.stringify(f.marker[bit])}, expected ${expected}, RTP ${f.rtp}`);
        assert.equal(f.marker[bit][3], 255);
      }
      const index = f.index,
        luma = Math.round(((32 + 3 * (index % 60) - 16) * 255) / 219);
      for (const value of f.pixel.slice(0, 3))
        assert(
          Math.abs(value - luma) <= 12,
          `live pixel ${value}, expected ${luma}, delta ${index}`,
        );
      assert.equal(f.pixel[3], 255);
      checked++;
    }
  }
  return {
    decodedLiveFrames: checked,
    generations: byLink.size,
    firstPictures,
  };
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
    `s.setName('Synthetic live receiver');await s.diagnosticStorage();await s.capture.synthetic();await s.mesh.pause(true);await s.setQuality('720');s.invalidate();`,
  );
  await browser.wait(
    "s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))",
    "Web synthetic readiness",
  );
  await browser.act(
    "s.roomName='Synthetic live camera';await s.createRoom();s.exportAll=async()=>{};",
  );
  await browser.wait("s.room.connected", "Web host");
  const webId = await browser.read("s.room.credentials.participantId"),
    link = await browser.read("s.invitation()");
  for (const offerer of [true, false]) {
    native = new Native(join(root, offerer ? "native-offerer" : "web-offerer"));
    await native.wait(
      (s) => s.archive.available && !s.busy,
      "isolated native archive",
    );
    const response = await fetch(origin + "/api/rooms/join", {
      method: "POST",
      headers: { "Content-Type": "application/json", Origin: origin },
      body: JSON.stringify({
        name: "Synthetic live camera",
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
        name: "Synthetic live camera",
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
    await browser.act(`if(globalThis.observeLive)s.mesh.removeEventListener('change',observeLive);globalThis.liveSamples=[];globalThis.livePlaceholders=[];globalThis.liveVideo=null;
      globalThis.observeLive=()=>{const r=[...s.mesh.remotes.values()].find(r=>r.id===${JSON.stringify(credentials.participantId)});if(!r||liveVideo?.srcObject===r.stream)return;
        if(liveVideo){liveVideo.pause();liveVideo.srcObject=null;liveVideo.remove();}
        const video=document.createElement('video'),link=r.linkId,canvas=new OffscreenCanvas(640,360),ctx=canvas.getContext('2d',{willReadFrequently:true});
        globalThis.liveVideo=video;video.autoplay=true;video.muted=true;video.playsInline=true;document.body.append(video);video.srcObject=r.stream;void video.play().catch(()=>{});
        const sample=(_now,m)=>{if(globalThis.liveVideo!==video)return;ctx.clearRect(0,0,640,360);ctx.drawImage(video,0,0);let index=0;const marker=[];for(let bit=0;bit<16;bit++){const pixel=Array.from(ctx.getImageData(Math.floor((bit+.5)*640/16),315,1,1).data);marker.push(pixel);if(pixel[0]>128)index|=1<<bit;}
          const value={link,rtp:m.rtpTimestamp,presented:m.presentedFrames,width:m.width,height:m.height,readyState:video.readyState,videoWidth:video.videoWidth,videoHeight:video.videoHeight,index,marker,pixel:Array.from(ctx.getImageData(4,4,1,1).data)};
          if(typeof m.rtpTimestamp==='number'){if(liveSamples.length<1500)liveSamples.push(value);}else if(livePlaceholders.length<32)livePlaceholders.push(value);
          video.requestVideoFrameCallback(sample);};
        // drawImage(video) is a no-op before HAVE_CURRENT_DATA. Register after
        // loadeddata; retain strict checks for every sampled timestamped image.
        if(video.readyState>=2)video.requestVideoFrameCallback(sample);
        else video.addEventListener('loadeddata',()=>{if(globalThis.liveVideo===video)video.requestVideoFrameCallback(sample);},{once:true});
      };s.mesh.addEventListener('change',observeLive);observeLive();`);
    assert.equal(native.latest.liveCamera.enabled, true);
    await native.wait(s=>s.liveCamera.active&&s.recorder.phase==='idle',"live camera before any take");
    await browser.wait("liveSamples.length>=15","idle camera decoded before any take");
    const beforeSamples=await browser.read('liveSamples');
    await writeFile(join(native.directory,'before-take-samples.json'),JSON.stringify(beforeSamples)+'\n');
    const beforeRecording=validateLive(beforeSamples,1,15);
    assert.deepEqual((await readdir(join(native.directory,'archive'),{recursive:true})).filter(p=>!p.endsWith('.lock')),[],"idle camera creates no originals");
    await native.diagnostic('beforeRecording');assert.equal(native.latestOwners.originalOpens,0);
    assert(native.preview.active);assert(native.preview.width<=320&&native.preview.height<=180);
    native.send({type:'live',enabled:false});
    await native.wait(s=>!s.liveCamera.enabled&&!s.liveCamera.active,"idle live pause");
    await delay(350);await native.diagnostic('idlePaused');
    assert.equal(native.latestOwners.active,0);assert.equal(native.preview.active,false);
    const idlePaused=await browser.read('liveSamples.length');await delay(250);
    assert.equal(await browser.read('liveSamples.length'),idlePaused);
    assert.equal(await direct(),initialLink);
    native.send({type:'live',enabled:true});
    await native.wait(s=>s.liveCamera.active,"idle camera resume");
    await browser.wait('liveSamples.length>='+String(idlePaused+10),'resumed idle frames');
    await native.diagnostic('idleResumed');assert.equal(native.latestOwners.liveOpens,2);
    await browser.act("await s.record();");
    const started = await native.wait(
      (s) => s.recorder.phase === "recording" && s.liveCamera.active,
      "recording with live output",
    );
    const take = {
      id: started.recorder.recordingId,
      participantId: started.participantId,
    };
    await delay(300);await browser.act('globalThis.liveSamples=[];');
    await native.diagnostic('recording');
    assert.equal(native.latestOwners.liveOpens,native.latestOwners.liveEnds);
    assert.equal(native.latestOwners.originalOpens,1);assert.equal(native.latestOwners.active,1);
    await browser.wait("liveSamples.length>=20", "actual decoded native video");
    const stats = await browser.act(
      `const r=[...s.mesh.remotes.values()][0],all=[...await r.pc.getStats()].map(([,v])=>v),inbound=all.find(x=>x.type==='inbound-rtp'&&x.kind==='video');return{codec:all.find(x=>x.id===inbound?.codecId)?.mimeType,decoded:inbound?.framesDecoded,width:inbound?.frameWidth,height:inbound?.frameHeight,fps:inbound?.framesPerSecond,audio:all.filter(x=>x.type==='inbound-rtp'&&x.kind==='audio').reduce((n,x)=>n+(x.packetsReceived||0),0)};`,
    );
    assert.equal(stats.codec, "video/H264");
    assert(stats.decoded >= 20);
    assert.equal(stats.audio, 0);
    assert.equal(stats.width, 640);
    assert.equal(stats.height, 360);
    assert(stats.fps > 0 && stats.fps <= 16);
    const pausedAt = native.send({ type: "live", enabled: false });
    await native.wait(
      (s) => !s.liveCamera.active && !s.liveCamera.enabled,
      "camera pause",
      pausedAt,
    );
    await browser.wait(
      `s.room.state.peers.find(p=>p.id===${JSON.stringify(credentials.participantId)})?.media.camMuted===true`,
      "coordinator paused media",
    );
    await delay(400);
    assert(native.preview.active,"original preview remains active during live pause");
    const previewAt=native.preview.atUs;
    await native.diagnostic('recordingPaused');assert.equal(native.latestOwners.active,1);
    const paused = await browser.read("liveSamples.length");
    await delay(400);
    assert(native.preview.atUs>previewAt,"original preview continues during live pause");
    assert.equal(
      await browser.read("liveSamples.length"),
      paused,
      "no decoded pictures while paused",
    );
    assert.equal(
      await direct(),
      initialLink,
      "pause preserves both reliable channels and SDP generation",
    );
    await browser.act("[...s.mesh.remotes.values()][0].control.close();");
    await native.wait(
      (s) =>
        s.links.length === 1 &&
        s.links[0].linkId !== initialLink &&
        s.links[0].controlOpen &&
        s.links[0].filesOpen,
      "actual RTC rebuild during original capture",
    );
    const rebuilt = await direct();
    assert.notEqual(rebuilt, initialLink);
    assert.equal(native.latest.recorder.recordingId, take.id);
    assert.equal(native.latest.recorder.phase, "recording");
    assert.equal(
      native.latest.liveCamera.enabled,
      false,
      "rebuild preserves the explicit pause",
    );
    assert.equal(native.latest.liveCamera.active, false);
    const resumedAt = native.send({ type: "live", enabled: true });
    await native.wait((s) => s.liveCamera.active, "next-IDR resume", resumedAt);
    await browser.wait(
      `liveSamples.filter(f=>f.link===${JSON.stringify(rebuilt)}).length>=15`,
      "new link waits for independently decodable IDR",
    );
    const samples = await browser.read("liveSamples");
    const checked = validateLive(samples);
    await browser.act("await s.record();");
    await native.wait(
      (s) =>
        s.recorder.phase === "finished" &&
        s.recorder.status.state === "saved",
      "originals joined after stop",
    );
    const base=join(native.directory,'archive','local',take.id,take.participantId),retained=[];
    for(const path of await readdir(base,{recursive:true})) {const file=join(base,path),s=await stat(file);if(s.isFile()&&!path.endsWith('.lock'))retained.push({path,sha256:digest(await readFile(file)),mtime:s.mtimeMs,bytes:s.size});}
    await native.wait(s=>s.liveCamera.active,"idle camera reopens after completed original");
    await delay(300);await browser.act('globalThis.liveSamples=[];');
    await browser.wait('liveSamples.length>=15','camera decoded after take');
    const afterSamples=await browser.read('liveSamples'),afterRecording=validateLive(afterSamples,1,15);
    await native.diagnostic('afterRecording');
    assert.equal(native.latestOwners.originalOpens,native.latestOwners.originalEnds);
    assert.equal(native.latestOwners.liveOpens,3);assert(native.preview.active);
    for(const f of retained){const p=join(base,f.path),s=await stat(p);assert.equal(s.size,f.bytes);assert.equal(s.mtimeMs,f.mtime);assert.equal(digest(await readFile(p)),f.sha256);}
    assert.equal((await readdir(join(native.directory,'archive','local'))).filter(p=>/^[0-9a-f-]{36}$/.test(p)).length,1);
    native.send({type:'live',enabled:false});
    await native.wait(s=>!s.liveCamera.enabled&&!s.liveCamera.active,'final idle pause');
    await delay(300);await native.diagnostic('stopped');
    assert.equal(native.latestOwners.active,0);assert.equal(native.preview.active,false);
    const placeholders = await browser.read("livePlaceholders");
    // Chromium can present a black replacement after a track is muted/ended.
    // These have no RTP timestamp. Keep separate evidence; never discard a
    // timestamped black picture or weaken its source-content checks.
    for (const frame of placeholders)
      assert.deepEqual(frame.pixel, [0, 0, 0, 255]);
    await writeFile(
      join(
        root,
        offerer ? "native-offerer-samples.json" : "web-offerer-samples.json",
      ),
      JSON.stringify({ beforeSamples,samples,afterSamples,placeholders }) + "\n",
    );
    await native.close();
    const r = await report(take),
      originalFrames = await decodeOriginal(take, r);
    assert(
      originalFrames > checked.decodedLiveFrames,
      "live pause/rebuild did not remove original pictures",
    );
    cases.push({
      sdpOfferer: offerer ? "native" : "web",
      ...checked,
      beforeRecording,afterRecording,captureOwners:native.owners,
      noOriginalsBeforeTake:true,idlePauseClosedInputAndPreview:true,cutoverJoinedBeforeOriginalOpen:true,afterTakeFilesUnchanged:true,
      originalFrames,
      segments: r.segments.length,
      pausePreservedChannels: true,
      rtcRebuildPreservedTake: true,
      rtcRebuildWhilePaused: true,
      originalComplete: true,
      codec: stats.codec,
      liveSize: [stats.width, stats.height],
      liveFps: stats.fps,
      originalSize: [1280, 720],
      originalRate: 30,
      browserPlaceholders: placeholders.length,
    });
    console.log(JSON.stringify(cases.at(-1)));
    await browser.act(
      "liveVideo.pause();liveVideo.srcObject=null;liveVideo.remove();s.mesh.removeEventListener('change',observeLive);",
    );
    await browser.wait("s.mesh.remotes.size===0", "retired native peer");
  }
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
  scope:
    "explicit idle camera before/after take at native 720p30, bounded live 640x360/15fps/750kbps and preview 320x180/5fps; actual source-owner joins at cutover, live pause retains independent original and preview during take, original 720p30 unchanged; synthetic counter watermark, real coordinator/RTC/Vue decode, both SDP roles, no physical device or full parity proof",
};
await writeFile(
  join(root, "result.json"),
  JSON.stringify(result, null, 2) + "\n",
);
console.log(JSON.stringify(result, null, 2));
