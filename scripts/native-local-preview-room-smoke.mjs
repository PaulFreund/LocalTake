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
const root = await mkdtemp(resolve("work/local-preview-room-"));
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
      [directory, origin, "video-hd", "manual", ...(withLive?["live"]:[])],
      process.env,
      true,
    );
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      const m = JSON.parse(line);
      if (m.event === "preview") {this.preview=m;if(m.active&&this.previewFrames.length<1000)this.previewFrames.push(m);return;}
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
  assert.deepEqual(web.directions, ["inactive",native.withLive?"recvonly":"inactive","inactive"]);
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
  for(const withLive of [false,true]) for (const offerer of [true, false]) {
    const role=(withLive?"shared-":"local-")+(offerer?"native-offerer":"web-offerer");
    native = new Native(join(root,role),withLive);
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
    const packets=()=>browser.act("const r=[...s.mesh.remotes.values()][0],all=[...await r.pc.getStats()].map(([,v])=>v);return all.filter(x=>x.type==='inbound-rtp'&&x.kind==='video').reduce((n,x)=>n+(x.packetsReceived||0),0);");
    async function view(label,after=-1){const until=Date.now()+20000;while(Date.now()<until){if(native.preview?.active&&native.preview.atUs>after)return native.preview;await delay(20);}throw Error('local preview '+label);}
    async function owners(label,active,minLiveOpens=0){const until=Date.now()+15000;let c;do{c=await native.diagnostic(label);assert.equal(c.maximum,1);if(c.active===active&&c.liveOpens>=minLiveOpens)return c;await delay(20);}while(Date.now()<until);throw Error('camera owners '+label+': '+JSON.stringify(c));}
    function noLive(){if(!withLive){assert.equal(native.latest.liveCamera.allowed,false);assert.equal(native.latest.liveCamera.enabled,false);assert.equal(native.latest.liveCamera.active,false);assert.equal(native.latest.liveCamera.error,'');}}
    if(withLive){await native.wait(s=>s.liveCamera.active,'initial consented live');await view('associated live');}
    else {assert.equal(native.latest.liveCamera.allowed,false);await delay(200);assert.equal(native.preview?.active??false,false);}
    assert.equal(native.preview?.idleAllowed??false,false);
    assert.deepEqual((await readdir(join(native.directory,'archive'),{recursive:true})).filter(p=>!p.endsWith('.lock')),[]);
    let prior=native.preview?.atUs??-1;
    native.send({type:'idlePreview',enabled:true});
    await view('explicit local permission',prior);noLive();
    let c=await owners('localEnabled',1,withLive?2:1);assert.equal(c.originalOpens,0);
    if(!withLive)assert.equal(await packets(),0);
    if(withLive){
      prior=native.preview.atUs;const opens=c.liveOpens;
      native.send({type:'live',enabled:false});await native.wait(s=>!s.liveCamera.enabled&&!s.liveCamera.active,'only live paused');
      await view('local survives live pause',prior);c=await owners('livePaused',1);assert.equal(c.liveOpens,opens+1);
      await delay(350);const count=await packets();await delay(300);assert.equal(await packets(),count);
    }
    native.send({type:'preview',enabled:false});await delay(300);await owners('previewPaused',0);assert.equal(native.preview.active,false);noLive();
    prior=native.preview.atUs??-1;native.send({type:'preview',enabled:true});await view('local resumed',prior);await owners('previewResumed',1);
    prior=native.preview.atUs;const beforeBurst=native.latestOwners.liveOpens;
    native.send({type:'idlePreview',enabled:false});native.send({type:'idlePreview',enabled:true});
    await view('fast local revoke/grant',prior);c=await owners('localRegranted',1);assert.equal(c.liveOpens,beforeBurst+1);noLive();
    if(withLive){native.send({type:'live',enabled:true});await native.wait(s=>s.liveCamera.active,'live resumes sharing selected camera');await view('shared resumed');await owners('sharedResumed',1);}
    const beforeTake=await owners('beforeTake',1);
    assert.equal(beforeTake.originalOpens,0);
    await browser.act('await s.record();');
    const started=await native.wait(s=>s.recorder.phase==='recording'&&(!withLive||s.liveCamera.active),'original take with local preview');
    const take={id:started.recorder.recordingId,participantId:started.participantId};
    await view('original source');c=await owners('recording',1);assert.equal(c.originalOpens,1);assert.equal(c.liveOpens,c.liveEnds);noLive();
    const duringPackets=await packets();native.send({type:'preview',enabled:false});await delay(350);
    assert.equal(native.preview.active,false);c=await owners('recordingPreviewPaused',1);assert.equal(c.originalEnds,0);
    if(withLive)assert((await packets())>duringPackets,'independent live keeps sending during preview pause');else assert.equal(await packets(),0);
    native.send({type:'preview',enabled:true});await view('recording preview resumes');await delay(750);
    await browser.act('await s.record();');
    await native.wait(s=>s.recorder.phase==='finished'&&s.recorder.status.state==='saved','complete original saved');
    await delay(300);await view('local preview after take');c=await owners('afterTake',1);assert.equal(c.originalEnds,1);assert.equal(c.liveOpens,beforeTake.liveOpens+1);noLive();
    const base=join(native.directory,'archive','local',take.id,take.participantId),retained=[];
    for(const path of await readdir(base,{recursive:true})){const file=join(base,path),st=await stat(file);if(st.isFile()&&!path.endsWith('.lock'))retained.push({path,bytes:st.size,mtime:st.mtimeMs,sha256:digest(await readFile(file))});}
    await delay(400);
    for(const f of retained){const file=join(base,f.path),st=await stat(file);assert.equal(st.size,f.bytes);assert.equal(st.mtimeMs,f.mtime);assert.equal(digest(await readFile(file)),f.sha256);}
    const identity=native.latest.participantId,opens=c.liveOpens;
    native.send({type:'disconnect'});await native.wait(s=>!s.sessionOpen,'preview scope closed');await owners('disconnected',0);assert.equal(native.preview.active,false);
    native.send({type:'resume',key});await native.wait(s=>s.connected&&s.clock.synchronized,'same identity room reopened');
    await direct();await view('preview after room reopen');c=await owners('reopened',1);assert.equal(c.liveOpens,opens+1);assert.equal(native.latest.participantId,identity);noLive();
    native.send({type:'idlePreview',enabled:false});
    if(withLive){await native.wait(s=>s.liveCamera.active,'live independent of local permission');await owners('localRevokedLiveActive',1,c.liveOpens+1);await delay(200);const resumedPackets=await packets();await delay(300);assert((await packets())>resumedPackets);native.send({type:'live',enabled:false});await native.wait(s=>!s.liveCamera.active&&!s.liveCamera.enabled,'final live pause');}
    await delay(350);await owners('stopped',0);assert.equal(native.preview.active,false);
    if(!withLive)assert.equal(await packets(),0);
    assert.equal((await readdir(join(native.directory,'archive','local'))).filter(p=>/^[0-9a-f-]{36}$/.test(p)).length,1);
    for(const f of retained){const file=join(base,f.path),st=await stat(file);assert.equal(st.size,f.bytes);assert.equal(st.mtimeMs,f.mtime);assert.equal(digest(await readFile(file)),f.sha256);}
    const previews=native.previewFrames;
    assert(previews.length>=6);for(const f of previews){assert(f.width<=320&&f.height<=180);assert(f.payloadBytes<=320*180*3);assert.equal(f.monochrome,false);assert(f.pixel.every(v=>v===f.pixel[0]));assert(Array.from({length:60},(_,i)=>Math.round((32+3*i-16)*255/219)).some(y=>Math.abs(y-f.pixel[0])<=2));}
    await writeFile(join(native.directory,'preview-evidence.json'),JSON.stringify({frames:previews,owners:native.owners,noLive:!withLive})+'\n');
    await native.close();const inventory=await report(take),originalFrames=await decodeOriginal(take,inventory);assert(originalFrames>=25);
    cases.push({withLive,sdpOfferer:offerer?'native':'web',previewFrames:previews.length,captureOwners:native.owners,noLiveCapability:!withLive,noRtpInLocalOnly:!withLive,sharedSingleInput:true,pauseClosedInput:true,originalPreserved:true,roomReopenPreservedIdentity:true,noOriginalsBeforeTake:true,noExtraTake:true,originalComplete:true,originalFrames,segments:inventory.segments.length});
    console.log(JSON.stringify(cases.at(-1)));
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
  scope: "explicit local-only and shared live preview before/during/after take, both SDP roles, actual source joins, strict pixels, original bytes and room identity retained; no physical devices",
};
await writeFile(
  join(root, "result.json"),
  JSON.stringify(result, null, 2) + "\n",
);
console.log(JSON.stringify(result, null, 2));
