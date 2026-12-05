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
const duringTake = process.argv[2] === "active";
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/source-switch-room-"));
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
  constructor(directory,withLive) {
    this.withLive=withLive;this.previewFrames=[];
    this.directory = directory;
    this.serial = 0;
    this.started = performance.now();
    this.trace = [];
    this.diagnosticSerial=0;this.owners={};
    this.child = launch(
      resolve("target/debug/examples/recording_room_probe.exe"),
      [directory, origin, withLive?"mixed":"video", "manual", ...(withLive?["live-av","660"]:[])],
      process.env,
      true,
    );
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      const m = JSON.parse(line);
      if (m.event === "preview") {this.preview=m;if(m.active&&this.previewFrames.length<1000)this.previewFrames.push(m);return;}
      if (m.event === "audioDiagnostics") {this.latestOwners=m.cameraOwners;this.latestAudioOwners=m.captureOwners;this.selectedVariant=m.selectedVariant;this.diagnosticSerial++;return;}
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
    assert(this.diagnosticSerial>serial,"native capture owner response");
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
  assert.deepEqual(web.directions, [native.withLive?"recvonly":"inactive",native.withLive?"recvonly":"inactive","inactive"]);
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
}function fit(values, hz) {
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
async function verifyOriginal(take,variant){
 const r=await report(take);assert(r.complete);assert.equal(r.tracks.length,native.withLive?3:1);
 let samples=0,pictures=0;const checked=[];
 for(const track of r.tracks){
  const segments=r.segments.filter(s=>s.trackId===track.trackId).sort((a,b)=>a.sequence-b.sequence);let offset=0;
  for(const segment of segments){
   const path=join(native.directory,'archive','local',take.id,take.participantId,'tracks',track.trackId,track.epochId,segment.fileName),bytes=await readFile(path);
   assert.equal(bytes.length,segment.byteLength);assert.equal(digest(bytes),segment.sha256);checked.push({path,bytes:bytes.length,sha256:digest(bytes)});
   if(track.kind==='audio'){
    const stereo=track.label.endsWith('1'),rate=stereo?44100:48000,channels=stereo?2:1;
    assert.equal(track.sampleRate,rate);assert.equal(track.channels,channels);const pcm=wav(bytes,rate,channels);assert.equal(pcm.length,segment.sampleCount*channels*4);
    for(let n=0;n<segment.sampleCount;n++){
      const p=offset+n,expected=stereo?Math.fround(Math.fround(Math.sin(2*Math.PI*(variant?990:660)*(segment.sampleStart+n)/44100))*Math.fround(.3)):(p%257)/256-.5;
     const v=pcm.readFloatLE(n*channels*4);assert(Math.abs(v-expected)<1e-7);if(stereo)assert.equal(pcm.readFloatLE((n*2+1)*4),-v*.5);
    }
    offset+=segment.sampleCount;samples+=segment.sampleCount;
   }else{
    assert.equal(track.kind,'video');assert.equal(track.width,320);assert.equal(track.height,180);
    const frames=await browser.act(`const m=await import(${JSON.stringify(mediabunnyUrl)}),bytes=Uint8Array.from(atob(${JSON.stringify(bytes.toString('base64'))}),c=>c.charCodeAt(0)),input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});try{const t=await input.getPrimaryVideoTrack(),canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d',{willReadFrequently:true}),out=[];for await(const f of new m.VideoSampleSink(t).samples()){ctx.clearRect(0,0,320,180);f.draw(ctx,0,0);out.push({at:Math.round(f.timestamp*1e6),duration:Math.round(f.duration*1e6),width:f.displayWidth,height:f.displayHeight,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});f.close();}return out;}finally{input.dispose();}`);
    assert.equal(frames.length,segment.frameCount);let end=0;
    for(const f of frames){assert.equal(f.at,end);assert.equal(f.width,320);assert.equal(f.height,180);assert.equal(f.pixel[3],255);const y=variant?255:Math.round((32+3*(offset%60)-16)*255/219);for(const v of f.pixel.slice(0,3))assert(Math.abs(v-y)<=12);end+=f.duration;offset++;pictures++;}
    assert.equal(end,segment.mediaDurationUs);
   }
  }
  assert(offset>=(track.kind==='video'?45:track.sampleRate*1.5),'original retained old selected source through active take');
 }
 return {recordingId:take.id,participantId:take.participantId,variant,sampleFrames:samples,videoFrames:pictures,segments:r.segments.length,files:checked};
}
async function liveAudio(hz){
 await browser.act('globalThis.switchAudio=[];');await browser.wait('switchAudio.length>=40','new live source audio');
 const evidence=await browser.act(`const fit=(${String(fit)}),frames=switchAudio.slice(5,35),out=[];let error;const decoder=new AudioDecoder({error:e=>error=e.name,output:d=>{try{const pcm=new Float32Array(d.numberOfFrames);d.copyTo(pcm,{planeIndex:0,format:'f32-planar'});out.push({index:Math.round(d.timestamp/20000),sampleRate:d.sampleRate,channels:d.numberOfChannels,count:pcm.length,...fit(pcm,${hz})});}finally{d.close();}}});try{decoder.configure({codec:'opus',sampleRate:48000,numberOfChannels:1});for(const [n,f]of frames.entries())decoder.decode(new EncodedAudioChunk({type:'key',timestamp:n*20000,data:Uint8Array.from(f.data)}));await decoder.flush();if(error)throw Error(error);return{frames,decoded:out};}finally{decoder.close();}`);
 assert.equal(evidence.frames.length,30);assert.equal(evidence.decoded.length,30);
 for(const f of evidence.decoded){assert.equal(f.sampleRate,48000);assert.equal(f.channels,1);assert.equal(f.count,960);assert(f.finite);if(f.index>=5){assert(f.amplitude>.06&&f.amplitude<.09);assert(f.rms<.004);}}
 return evidence;
}
async function liveVideo(variant){
 const samples=await browser.act(`const r=[...s.mesh.remotes.values()][0],video=document.createElement('video');video.muted=true;video.autoplay=true;video.playsInline=true;video.srcObject=new MediaStream(r.stream.getVideoTracks());document.body.append(video);try{await video.play();if(video.readyState<2)await new Promise((resolve,reject)=>{const t=setTimeout(()=>reject(Error('switch video readiness')),10000);video.addEventListener('loadeddata',()=>{clearTimeout(t);resolve();},{once:true});});const c=new OffscreenCanvas(640,360),ctx=c.getContext('2d',{willReadFrequently:true}),out=[];return await new Promise((resolve,reject)=>{const t=setTimeout(()=>reject(Error('switch video frames')),10000);const frame=(_now,m)=>{ctx.clearRect(0,0,640,360);ctx.drawImage(video,0,0,640,360);out.push({rtp:m.rtpTimestamp,width:m.width,height:m.height,readyState:video.readyState,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});if(out.length>=8){clearTimeout(t);resolve(out);}else video.requestVideoFrameCallback(frame);};video.requestVideoFrameCallback(frame);});}finally{video.pause();video.srcObject=null;video.remove();}`);
 for(const f of samples){assert(f.readyState>=2);assert(f.width<=640&&f.height<=360);assert.equal(f.pixel[3],255);assert.equal(typeof f.rtp,'number');for(const v of f.pixel.slice(0,3))if(variant)assert(v>=245);else assert(v>=7&&v<=237);}
 return samples;
}
async function retained(take){
 const base=join(native.directory,'archive','local',take.id,take.participantId),out=[];
 for(const p of await readdir(base,{recursive:true})){const path=join(base,p),s=await stat(path);if(s.isFile()&&!p.endsWith('.lock'))out.push({path,bytes:s.size,mtime:s.mtimeMs,sha256:digest(await readFile(path))});}return out;
}
async function unchanged(files){for(const f of files){const s=await stat(f.path);assert.equal(s.size,f.bytes);assert.equal(s.mtimeMs,f.mtime);assert.equal(digest(await readFile(f.path)),f.sha256);}}
try{
 const backend=await port(),env={...process.env,HOST:'127.0.0.1',PORT:String(backend),NODE_ENV:'development',PUBLIC_ORIGIN:origin,ROOM_SIGNING_SECRET:randomBytes(32).toString('hex'),TURN_ENABLED:'false',TURN_URLS:'',TURN_SHARED_SECRET:'',TELEMETRY_DIR:'',CLIENT_DIR:resolve('dist/client')};
 const server=launch(resolve('target/debug/localtake-server.exe'),[],env);await ready(`http://127.0.0.1:${backend}/healthz`,server);
 const vite=launch(process.execPath,['node_modules/vite/bin/vite.js','--config','apps/client/vite.config.ts','--host','127.0.0.1','--port',new URL(origin).port,'--strictPort'],env);await ready(origin,vite);
 await browser.start();await browser.open(origin);
 await browser.act(`globalThis.switchAudio=[];globalThis.switchAborts=[];globalThis.switchPipelines=[];globalThis.switchErrors=[];const Original=globalThis.RTCPeerConnection;globalThis.RTCPeerConnection=class extends Original{constructor(config){super({...config,encodedInsertableStreams:true});this.addEventListener('track',event=>{const streams=event.receiver.createEncodedStreams(),abort=new AbortController();switchAborts.push(abort);switchPipelines.push(streams.readable.pipeThrough(new TransformStream({transform(frame,c){if(event.track.kind==='audio'&&switchAudio.length<2000)switchAudio.push({rtp:frame.timestamp,data:Array.from(new Uint8Array(frame.data))});c.enqueue(frame);}})).pipeTo(streams.writable,{signal:abort.signal}).catch(e=>{if(e.name!=='AbortError')switchErrors.push(e.name);}));});}};s.setName('Synthetic source switch');await s.diagnosticStorage();await s.capture.synthetic();await s.mesh.pause(true);await s.setQuality('720');s.invalidate();`);
 await browser.wait('s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))','web synthetic readiness');await browser.act("s.roomName='Synthetic source switch';await s.createRoom();s.exportAll=async()=>{};");await browser.wait('s.room.connected','web host');
 const webId=await browser.read('s.room.credentials.participantId'),link=await browser.read('s.invitation()');
 for(const withLive of duringTake ? [true] : [false,true])for(const offerer of [true,false]){
  native=new Native(join(root,(withLive?'av-':'local-')+(offerer?'native-offerer':'web-offerer')),withLive);
  await native.wait(s=>s.archive.available&&!s.busy,'fresh archive');
  const response=await fetch(origin+'/api/rooms/join',{method:'POST',headers:{'Content-Type':'application/json',Origin:origin},body:JSON.stringify({name:'Synthetic source switch',inviteToken:new URLSearchParams(new URL(link).hash.slice(1)).get('invite')})});assert(response.ok);const credentials=await response.json();credentials.participantId=offerer?'00000000-0000-4000-8000-000000000001':'ffffffff-ffff-4fff-bfff-ffffffffffff';assert.equal(credentials.participantId<webId,offerer);
  const claims=JSON.parse(Buffer.from(credentials.token.split('.')[0],'base64url'));claims.participantId=credentials.participantId;const payload=Buffer.from(JSON.stringify(claims)).toString('base64url');credentials.token=payload+'.'+createHmac('sha256',env.ROOM_SIGNING_SECRET).update(payload).digest('base64url');const endpoint=new URL(origin).href,key=digest(endpoint)+'-'+credentials.roomId;
  await mkdir(join(native.directory,'profile','rooms'),{recursive:true});await writeFile(join(native.directory,'profile','rooms',key+'.json'),JSON.stringify({version:1,endpoint,name:'Synthetic source switch',credentials}),{flag:'wx'});native.send({type:'resume',key});await native.wait(s=>s.connected&&s.clock.synchronized&&s.participants.filter(p=>p.connected).every(p=>p.ready),'room and clock');const initialLink=await direct();
  const evidence=[],ownership=[];let lastPreview=-1;
   async function owners(label,variant,originalOpens,minLive=0,active=1){const until=Date.now()+15000;do{const c=await native.diagnostic(label),a=native.latestAudioOwners;assert.equal(c.maximum,1);assert.equal(a.maximum,withLive?1:0);if(c.active===active&&c.originalOpens===originalOpens&&c.liveOpens>=minLive&&(active===0||c.variant===variant)&&(!withLive||a.active===active&&(active===0||a.variant===variant)&&a.originalOpens===0)){const value={label,selected:native.selectedVariant,camera:c,audio:a};ownership.push(value);return value;}await delay(20);}while(Date.now()<until);throw Error('source owners '+label);}
  async function view(label,variant){const until=Date.now()+15000;do{const p=native.preview;if(p?.active&&p.atUs>lastPreview&&p.pixel.slice(0,3).every(v=>variant?v>=245:v>=7&&v<=237)){lastPreview=p.atUs;return p;}await delay(20);}while(Date.now()<until);throw Error('preview source '+label+': '+JSON.stringify({lastPreview,active:native.preview?.active,atUs:native.preview?.atUs,pixel:native.preview?.pixel}));}
  async function snapshot(label,variant){const preview=await view(label,variant),value={label,variant,preview};if(withLive){await native.wait(s=>s.liveCamera.active&&s.liveAudio.active,'new live encoders');value.audio=await liveAudio(variant?990:660);value.video=await liveVideo(variant);}else{const n=await browser.act("const r=[...s.mesh.remotes.values()][0],all=[...await r.pc.getStats()].map(([,v])=>v);return all.filter(x=>x.type==='inbound-rtp'&&(x.kind==='audio'||x.kind==='video')).reduce((n,x)=>n+(x.packetsReceived||0),0);");assert.equal(n,0);assert.equal(native.latest.liveCamera.allowed,false);assert.equal(native.latest.liveAudio.allowed,false);}evidence.push(value);await writeFile(join(native.directory,'source-evidence-progress.json'),JSON.stringify({evidence,ownership})+'\n');return value;}
  if (duringTake) {
    native.send({type: "idlePreview", enabled: true});
    await browser.wait('!s.startBlocked&&!s.groupActive&&!s.recording', 'host and guest ready');
    await browser.act('await s.record();');
    const initial = await native.wait(
      (s) => s.recorder.phase === "recording" && s.recorder.status?.sources.length === 3 &&
        s.recorder.status.sources.every((track) => track.segments > 0),
      "initial native tracks have saved media",
    );
    const take = {id: initial.recorder.recordingId, participantId: initial.participantId};
    const [oldCamera, oldAudio, retainedAudio] = initial.recorder.status.sources;
    const held = native.send({type: "replaceSource", index: 0, variant: true, preparation: "hold"});
    await native.wait(
      (s) => s.recorder.reason.includes(`${oldCamera.label} wird vorbereitet`) &&
        s.recorder.status?.sources[0]?.trackId === oldCamera.trackId,
      "replacement camera is preparing while the old one records",
      held,
    );
    await snapshot("liveDuringPreparation", false);

    native.send({type: "replaceSource", index: 0, variant: true});
    const switchAudio = native.send({type: "replaceSource", index: 1, variant: true});
    await native.wait(
      (s) => {
        const tracks = s.recorder.status?.sources ?? [];
        const state = (id) => tracks.find((track) => track.trackId === id)?.state;
        return s.recorder.phase === "recording" && s.recorder.recordingId === take.id &&
          tracks.length === 5 && state(oldCamera.trackId) === "saved" &&
          state(oldAudio.trackId) === "saved" && state(retainedAudio.trackId) === "recording";
      },
      "the original camera and microphone retire after their replacements record",
      switchAudio,
    );
    await snapshot("liveAfterHandoff", true);
    assert.equal(await direct(), initialLink);
    await native.diagnostic("beforeGroupStop");
    const beforeStopOwners = native.latestAudioOwners;
    assert.equal(beforeStopOwners.active, 1);
    assert.equal(beforeStopOwners.variant, true);
    const stopIndex = await browser.act('const index=switchAudio.length;await s.record();return index;');
    await native.wait(
      (s) => s.recorder.phase === "finished" && s.recorder.status?.state === "saved",
      "the active switch completes one original take",
    );
    const finishedIndex = await browser.read("switchAudio.length");
    await browser.wait(`switchAudio.length>=${finishedIndex + 25}`, "Opus continues after group stop");
    const timestamps = await browser.act(
      `return switchAudio.slice(${stopIndex - 15},${finishedIndex + 25}).map(frame=>frame.rtp);`,
    );
    assert.equal(timestamps.length, finishedIndex - stopIndex + 40);
    let missingPackets = 0;
    for (let index = 1; index < timestamps.length; index++) {
      const step = (timestamps[index] - timestamps[index - 1]) >>> 0;
      assert(step >= 960 && step % 960 === 0, `Opus cadence across Stop: ${step} samples`);
      missingPackets += step / 960 - 1;
    }
    assert(missingPackets <= 2, `Opus gaps across Stop: ${missingPackets} packets`);
    await native.diagnostic("afterGroupStop");
    assert.deepEqual(native.latestAudioOwners, beforeStopOwners, "same microphone owner across Stop");
    await liveAudio(990);
    assert.equal(await direct(), initialLink);
    await native.close();
    const inventory = await report(take);
    assert.equal(inventory.complete, true, JSON.stringify(inventory.issues));
    assert.equal(inventory.coverageVerified, true);
    assert.equal(inventory.tracks.length, 5);
    assert.equal(inventory.recording.trackWindows.length, 4);
    const replacement = inventory.tracks.find(track => track.kind === "audio" &&
      track.trackId !== oldAudio.trackId && track.trackId !== retainedAudio.trackId);
    const window = inventory.recording.trackWindows.find(window => window.trackId === replacement.trackId);
    const completion = JSON.parse(await readFile(join(native.directory, "archive", "local",
      take.id, take.participantId, "completion.json"), "utf8"));
    assert.equal(window.stopMs, completion.timing.stopMs);
    const microphoneSegments = inventory.segments.filter(segment => segment.trackId === replacement.trackId);
    const firstSample = Math.min(...microphoneSegments.map(segment => segment.sampleStart));
    const endSample = Math.max(...microphoneSegments.map(segment => segment.sampleStart + segment.sampleCount));
    assert.equal(firstSample, Math.ceil(window.startMs * replacement.sampleRate / 1000));
    assert.equal(endSample, Math.ceil(window.stopMs * replacement.sampleRate / 1000));
    cases.push({
      sdpOfferer: offerer ? "native" : "web",
      take,
      tracks: inventory.tracks.length,
      segments: inventory.segments.length,
      phases: evidence.map((item) => item.label),
      liveVideoFrames: evidence.reduce((count, item) => count + item.video.length, 0),
      opusPackets: evidence.reduce((count, item) => count + item.audio.frames.length, 0),
      groupStop: { observedPackets: timestamps.length, missingPackets, beforeStopOwners,
        afterStopOwners: native.latestAudioOwners, firstSample, endSample },
      sameLink: true,
    });
    console.log(JSON.stringify(cases.at(-1)));
    await browser.wait('s.mesh.remotes.size===0', 'native peer retired');
    continue;
  }
  native.send({type:'idlePreview',enabled:true});let current=await owners('initialA',false,0);await snapshot('idleA',false);
  assert.deepEqual((await readdir(join(native.directory,'archive'),{recursive:true})).filter(p=>!p.endsWith('.lock')),[]);
  native.send({type:'sourceVariant',variant:true});current=await owners('idleB',true,0,current.camera.liveOpens+1);await snapshot('idleB',true);assert.equal(await direct(),initialLink);
  native.send({type:'sourceVariant',variant:false});current=await owners('idleAAgain',false,0,current.camera.liveOpens+1);await snapshot('idleAAgain',false);
  const takes=[],retainedFiles=[];
  for(const variant of [false,true]){
    const pinnedMicrophone=current.audio;
   await browser.wait('!s.startBlocked&&!s.groupActive&&!s.recording','host and guest ready for next take');
   await browser.act('await s.record();');const s=await native.wait(s=>s.recorder.phase==='recording','native recording');const take={id:s.recorder.recordingId,participantId:s.participantId};takes.push(take);assert.equal(new Set(takes.map(t=>t.id)).size,takes.length);
   current=await owners('original'+Number(variant),variant,takes.length);await delay(350);
   native.send({type:'sourceVariant',variant:!variant});await native.diagnostic('staged');assert.equal(native.selectedVariant,!variant);await snapshot('stagedDuringTake'+Number(variant),variant);
    await delay(1700);const held=await owners('pinnedOriginal'+Number(variant),variant,takes.length);assert.equal(held.camera.originalEnds,takes.length-1);assert.deepEqual(held.audio,pinnedMicrophone);assert.equal(native.latest.recorder.recordingId,take.id);assert.equal(await direct(),initialLink);
   await browser.act('await s.record();');await native.wait(s=>s.recorder.phase==='finished'&&s.recorder.status.state==='saved','complete take saved');current=await owners('afterTake'+Number(variant),!variant,takes.length,held.camera.liveOpens+1);await snapshot('afterTake'+Number(variant),!variant);
    assert.equal(current.camera.originalEnds,takes.length);if(withLive){assert.equal(current.audio.liveEnds,pinnedMicrophone.liveEnds+1);assert.equal(current.audio.liveOpens,pinnedMicrophone.liveOpens+1);}retainedFiles.push(...await retained(take));await unchanged(retainedFiles);
  }
  // Replacement while paused changes intent without opening a source or granting RTC.
  native.send({type:'idlePreview',enabled:false});if(withLive){native.send({type:'live',enabled:false});native.send({type:'liveAudio',enabled:false});}await delay(250);current=await owners('paused',false,2,0,0);const cameraOpens=current.camera.liveOpens,audioOpens=current.audio.liveOpens;
  native.send({type:'sourceUnavailable'});await native.wait(s=>!s.recorder.sourceReady,'synthetic source readiness withdrawn');
  await browser.wait('s.room.state.peers.find(p=>p.id==='+JSON.stringify(credentials.participantId)+')?.ready===false','coordinator sees unavailable source');
  const priorStatus=JSON.stringify(native.latest.recorder.status),priorId=native.latest.recorder.recordingId;
  native.send({type:'sourceVariant',variant:false});await native.wait(s=>s.recorder.sourceReady,'explicit same-source confirmation rearms preparation');
  await browser.wait('s.room.state.peers.find(p=>p.id==='+JSON.stringify(credentials.participantId)+')?.ready===true','coordinator sees confirmed source');
  assert.equal(native.latest.recorder.recordingId,priorId);assert.equal(JSON.stringify(native.latest.recorder.status),priorStatus);assert.equal(native.latest.recorder.reason,'Synthetic source readiness failure');
  const readinessRecovery={syntheticWithdrawal:true,before:false,after:native.latest.recorder.sourceReady,recordingId:priorId,preservedStatus:JSON.stringify(native.latest.recorder.status)===priorStatus,reason:native.latest.recorder.reason,coordinatorReadinessChecked:true};
  current=await owners('confirmedWhilePaused',false,2,0,0);assert.equal(current.camera.liveOpens,cameraOpens);assert.equal(current.audio.liveOpens,audioOpens);
  native.send({type:'sourceVariant',variant:true});await delay(250);current=await owners('replacementWhilePaused',true,2,0,0);assert.equal(current.camera.liveOpens,cameraOpens);assert.equal(current.audio.liveOpens,audioOpens);
  native.send({type:'idlePreview',enabled:true});if(withLive){native.send({type:'live',enabled:true});native.send({type:'liveAudio',enabled:true});}current=await owners('resumedB',true,2,cameraOpens+1);await snapshot('resumedB',true);assert.equal(await direct(),initialLink);
  const participant=native.latest.participantId,previousScopePreviewUs=lastPreview;native.send({type:'disconnect'});await native.wait(s=>!s.sessionOpen,'room source close');await owners('disconnected',true,2,0,0);
  const clearedUntil=Date.now()+10000;while(native.preview?.active&&Date.now()<clearedUntil)await delay(20);assert.equal(native.preview?.active??false,false);lastPreview=-1;
  native.send({type:'resume',key});await native.wait(s=>s.connected&&s.clock.synchronized,'same participant resume');await direct();assert.equal(native.latest.participantId,participant);await owners('reopenedB',true,2,current.camera.liveOpens+1);const reopenedView=await snapshot('reopenedB',true),previewClocks={previousScopeLastUs:previousScopePreviewUs,reopenedScopeFirstUs:reopenedView.preview.atUs};
  await unchanged(retainedFiles);assert.equal((await readdir(join(native.directory,'archive','local'))).filter(p=>/^[0-9a-f-]{36}$/.test(p)).length,2);
  await writeFile(join(native.directory,'source-evidence.json'),JSON.stringify({evidence,ownership,readinessRecovery})+'\n');await native.close();assert.equal(native.latest.liveAudio.active,false);
  const originals=[];for(const [i,take]of takes.entries())originals.push(await verifyOriginal(take,i===1));await unchanged(retainedFiles);
  cases.push({withLive,sdpOfferer:offerer?'native':'web',directory:native.directory,takes,originals,ownership,previewClocks,readinessRecovery,phases:evidence.map(e=>e.label),liveVideoFrames:evidence.reduce((n,e)=>n+(e.video?.length??0),0),opusPackets:evidence.reduce((n,e)=>n+(e.audio?.frames.length??0),0),noLiveCapability:!withLive,noExtraTake:true,sameTransportDuringSwitch:true,pinnedActiveTakes:true,originalsPreserved:true,reopenedSameIdentity:true});console.log(JSON.stringify(cases.at(-1)));
  await browser.wait('s.mesh.remotes.size===0','native peer retired');
 }
 await browser.act('for(const a of switchAborts)a.abort();await Promise.all(switchPipelines);');assert.deepEqual(await browser.read('switchErrors'),[]);assert.deepEqual(browser.failures,[]);
}finally{let failure;try{await native?.close();}catch(e){failure=e;}const done=await Promise.allSettled([browser.stop(),...[...children].map(stop)]);for(const r of done)if(r.status==='rejected')throw r.reason;assert.equal(children.size,0);console.log('Disposable synthetic profiles retained: '+root);if(failure)throw failure;}
const result={root,browser:browser.version,cases,unhandledOrCsp:browser.failures.length,remainingOwnedChildren:children.size,devicesOpened:false,scope:duringTake ? 'Synthetic Windows camera and microphone replacement within a recording. Decoded live video and Opus before and after the writer handoff, same RTC link, verified originals and both SDP roles.' : 'Explicit same-kind source replacement between takes, two pinned original takes, local-only/mixed AV and both SDP roles. Independent original PCM/video content; actual decoded live source changes, preview, true joins/one endpoint owner, pause/new room/reopen identity and file retention. No physical endpoints or seamless in-take switch claim.'};await writeFile(join(root,'result.json'),JSON.stringify(result,null,2)+'\n');console.log(JSON.stringify(result,null,2));
