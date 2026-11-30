// Normal mixed Screen originals and actual durable RTC transfer, both host roles.
// Frozen native/server binaries; generated media, own HWND, profiles and loopback only.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import net from "node:net";
import { spawn, spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { once } from "node:events";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";
import { lateTransferConsent } from "./native-media-transfer-web-peer.mjs";

assert.equal(process.platform, "win32");
const config = JSON.parse(fs.readFileSync(process.argv[2], "utf8")),
  base = process.cwd(),
  work = path.resolve("work"),
  runtime = path.resolve(config.root);
const restart = config.restart === true;
const hardAbort = config.hardAbort === true;
const recordingAbort = config.recordingAbort === true;
const nativeRecordingAbort = config.nativeRecordingAbort === true;
const lateMediaTransfer = config.lateMediaTransfer === true;
assert(config.lateMediaTransfer === undefined || lateMediaTransfer);
assert(
  !lateMediaTransfer ||
    (!restart && !hardAbort && !recordingAbort && !nativeRecordingAbort),
);
assert(!hardAbort || restart);
assert(!recordingAbort || (hardAbort && restart));
assert(!nativeRecordingAbort || (hardAbort && restart && !recordingAbort));
assert.equal(path.dirname(runtime), work);
assert(
  path
    .basename(runtime)
    .startsWith(
      restart
        ? hardAbort
          ? "screen-hard-abort-runtime-"
          : "screen-process-restart-runtime-"
        : "screen-original-mixed-runtime-",
    ),
);
assert(!fs.existsSync(runtime));
const digest = (b) => createHash("sha256").update(b).digest("hex");
for (const pin of [config.native, config.server]) {
  assert.equal(fs.statSync(pin.path).size, pin.bytes);
  assert.equal(digest(fs.readFileSync(pin.path)), pin.sha256);
}
const runRoot = path.join(
  work,
  (restart
    ? hardAbort
      ? "screen-hard-abort-run-"
      : "screen-process-restart-run-"
    : "screen-original-mixed-run-") + randomUUID().replaceAll("-", ""),
);
fs.mkdirSync(runRoot);
const save = (file, value) =>
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + "\n", { flag: "wx" });
const children = new Set();
const plannedAborts = [];
let native, browser, coordinator, vite, error;
const cases = [],
  started = Date.now();
function launch(file, args, cwd, env, name) {
  const out = fs.openSync(path.join(runRoot, name + "-stdout.log"), "wx"),
    err = fs.openSync(path.join(runRoot, name + "-stderr.log"), "wx");
  const beforeSpawnMs = Date.now();
  const child = spawn(file, args, {
    cwd,
    env,
    windowsHide: true,
    stdio: ["ignore", out, err],
  });
  child.processStartWindow = { beforeSpawnMs, afterSpawnMs: Date.now() };
  children.add(child);
  child.done = new Promise((resolve) => {
    child.once("close", (code, signal) => {
      children.delete(child);
      fs.closeSync(out);
      fs.closeSync(err);
      resolve({ code, signal });
    });
    child.once("error", (e) => {
      child.failure = String(e);
    });
  });
  return child;
}
async function stop(child) {
  if (child && child.exitCode === null && child.signalCode === null)
    child.kill();
  if (child) return child.done;
}
async function port() {
  const s = net.createServer();
  s.listen(0, "127.0.0.1");
  await once(s, "listening");
  const p = s.address().port;
  await new Promise((yes, no) => s.close((e) => (e ? no(e) : yes())));
  return p;
}
async function wait(p, label, ms = 70000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await p()) return;
    if (native?.exitCode !== null && native?.exitCode !== undefined)
      throw Error(label + ": native exited " + native.exitCode);
    await delay(50);
  }
  throw Error(label);
}
async function marker(root, name) {
  let value;
  await wait(() => {
    try {
      value = JSON.parse(fs.readFileSync(path.join(root, name), "utf8"));
      return true;
    } catch {
      return false;
    }
  }, "Native marker: " + name);
  return value;
}
async function ready(url, child) {
  await wait(async () => {
    assert.equal(child.exitCode, null);
    if (child.failure) throw Error(child.failure);
    try {
      return (await fetch(url, { signal: AbortSignal.timeout(1000) })).ok;
    } catch {
      return false;
    }
  }, "Own service ready");
}
async function link(previous) {
  await browser.wait(
    `s.mesh.remotes.size===1&&[...s.mesh.remotes.values()][0].control?.readyState==='open'&&[...s.mesh.remotes.values()][0].files?.readyState==='open'${previous ? `&&[...s.mesh.remotes.values()][0].linkId!==${JSON.stringify(previous)}` : ""}`,
    "Actual mixed reliable link",
  );
  return browser.read("[...s.mesh.remotes.values()][0].linkId");
}
function nativeFiles(root, includeMetadata = false) {
  const out = [];
  function walk(p, prefix = "") {
    for (const e of fs.readdirSync(p, { withFileTypes: true })) {
      if (!includeMetadata && !prefix && e.name === "metadata") continue;
      const q = path.join(p, e.name),
        n = prefix + e.name;
      if (e.isDirectory()) walk(q, n + "/");
      else if (!e.name.endsWith(".lock")) {
        const b = fs.readFileSync(q);
        out.push({ path: n, bytes: b.length, hash: digest(b) });
      }
    }
  }
  walk(root);
  return out.sort((a, b) => a.path.localeCompare(b.path));
}
async function webInventory(id, who) {
  return browser.act(
    `const inventory=await s.store.scan(${JSON.stringify(id)},${JSON.stringify(who)}),all=(await s.store.originalFiles(inventory.recording)).sort((a,b)=>a.path.localeCompare(b.path));
    const privateRecoveryJournals=all.filter(f=>f.path.endsWith('.pending.json'));
    for(const pending of privateRecoveryJournals){const committed=all.find(f=>f.path===pending.path.replace(/\\.pending\\.json$/,'.segment.json'));if(!committed||committed.bytes!==pending.bytes||committed.hash!==pending.hash)throw Error('Recovery journal must exactly match its committed segment descriptor before excluding it from the wire comparison');}
    return{inventory,files:all.filter(f=>!f.path.endsWith('.pending.json')),privateRecoveryJournals,verifiedJournalDuplicates:true};`,
  );
}
async function installWire(restartHold = false) {
  await browser.act(`globalThis.wire={pause:true,restartHold:${restartHold},firstMediaReceipt:false,held:false,incoming:[],outgoing:[],deferredExports:0,heldGets:[]};wire.exportAll=s.exportAll.bind(s);s.exportAll=async()=>{wire.deferredExports++;};
  const blocked=()=>wire.pause&&(wire.firstMediaReceipt||wire.restartHold),allowed=s.transfer.canTransfer.bind(s.transfer);s.transfer.canTransfer=id=>allowed(id)&&!blocked();
  const attached=new WeakSet();const attach=channel=>{if(channel.label!=='localtake-control'||attached.has(channel))return;attached.add(channel);
    channel.addEventListener('message',e=>{const m=JSON.parse(e.data),t=s.transfer.transfers.get(m.id);wire.incoming.push(m);if(m.type==='stored'&&t?.files[m.index]?.path.endsWith('.segment.json'))wire.firstMediaReceipt=true;if(m.type==='get'&&blocked())wire.held=true;},{capture:true});
    const send=channel.send.bind(channel);channel.send=data=>{const m=JSON.parse(data),t=s.transfer.transfers.get(m.id);if(m.type==='get'&&blocked()){wire.held=true;if(${lateMediaTransfer}&&!wire.heldGets.some(q=>q.channel===channel&&q.id===m.id&&q.index===m.index))wire.heldGets.push({channel,data,id:m.id,index:m.index});return;}send(data);wire.outgoing.push(m);if(m.type==='stored'&&t?.files[m.index]?.path.endsWith('.segment.json'))wire.firstMediaReceipt=true;};};s.mesh.addEventListener('channel',e=>attach(e.detail.channel));
    wire.releaseHeldGets=()=>{wire.pause=false;const queued=wire.heldGets.splice(0);let currentRequestsReleased=0,retiredRequestsIgnored=0;for(const q of queued){const t=s.transfer.transfers.get(q.id),r=t&&s.mesh.remotes.get(t.peerId);if(r?.control!==q.channel||q.channel.readyState!=='open'||!t||['done','error'].includes(t.state)||t.index!==q.index){retiredRequestsIgnored++;continue;}q.channel.send(q.data);currentRequestsReleased++;}return{queued:queued.length,currentRequestsReleased,retiredRequestsIgnored,remainingHeld:wire.heldGets.length};};`);
}
async function setupWeb() {
  await browser.call(
    "Emulation.setDeviceMetricsOverride",
    { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false },
    browser.session,
  );
  await browser.wait(
    "[...document.querySelectorAll('label')].some(l=>l.textContent.includes('Bildschirm mit aufnehmen')&&l.querySelector('[role=\"switch\"]'))",
    "Desktop SetupPanel Original consent mounted",
  );
  await browser.act(
    `for(const source of [...s.capture.sources])s.capture.remove(source.id);s.setName('Own synthetic Web Screen recorder');await s.diagnosticStorage();`,
  );
  await installWire();
  await browser.act(`const add=async(kind,width,height,color)=>{const canvas=document.createElement('canvas');canvas.width=width;canvas.height=height;const ctx=canvas.getContext('2d');let n=0;const draw=()=>{ctx.fillStyle=color;ctx.fillRect(0,0,width,height);ctx.fillStyle=n++%2?'#dddddd':'#222222';ctx.fillRect(0,0,40,40);};draw();const timer=setInterval(draw,100),stream=canvas.captureStream(10),track=stream.getVideoTracks()[0];await s.capture.register({id:crypto.randomUUID(),kind,label:'Own generated '+kind,stream,track,settings:track.getSettings(),synthetic:true,cleanup:()=>clearInterval(timer)});};
  await add('video',640,360,'#bb6633');await add('screen',1920,1080,'#336699');
  const context=await s.capture.audioContext(),osc=context.createOscillator(),gain=context.createGain(),destination=context.createMediaStreamDestination();osc.frequency.value=550;gain.gain.value=.05;osc.connect(gain);gain.connect(destination);osc.start();const track=destination.stream.getAudioTracks()[0];await s.capture.register({id:crypto.randomUUID(),kind:'audio',label:'Own 550 Hz',stream:destination.stream,track,settings:track.getSettings(),synthetic:true,cleanup:()=>{osc.stop();gain.disconnect();}});
  for(const source of [...s.capture.sources])if(!source.synthetic)s.capture.remove(source.id);
  const original=[...document.querySelectorAll('label')].find(l=>l.textContent.includes('Bildschirm mit aufnehmen'))?.querySelector('[role="switch"]');if(!original)throw Error('Production Screen Original consent control');original.click();if(!s.recordScreen)throw Error('Screen Original consent not accepted');s.invalidate();`);
  await browser.wait(
    "s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))&&s.mesh.compatibleScreen",
    "Real Web synthetic source probe",
    90000,
  );
}

async function roomAccessProbe(caseRoot) {
  const url = `/@fs/${path.resolve("apps/client/src/room/room-access.ts").replaceAll("\\", "/")}`;
  const result =
    await browser.act(`const {persistRoomAccess:put,readRoomAccess:get}=await import(${JSON.stringify(url)});
    const check=(ok,label)=>{if(!ok)throw Error('Room access probe: '+label);};
    const fixture=id=>({name:'Own journal fixture',credentials:{roomId:'journal-fixture-'+id,participantId:'synthetic-participant-'+id,token:'synthetic-token-'+id}});
    const a=fixture('a'),b=fixture('b');await Promise.all([put(a),put(b)]);
    localStorage.removeItem('localtake-rooms');
    check(JSON.stringify(await get(a.credentials.roomId))===JSON.stringify(a),'journal recovers without cache');
    check(JSON.stringify(await get(b.credentials.roomId))===JSON.stringify(b),'separate concurrent room retained');
    const orderedPut=IDBObjectStore.prototype.put;let releaseWrite,writeCalls=0;
    try{IDBObjectStore.prototype.put=function(value,key){const request=orderedPut.call(this,value,key);if(this.transaction.db.name==='localtake-room-access'&&key===a.credentials.roomId){writeCalls++;if(writeCalls===1){const tx=this.transaction,complete=tx.oncomplete;tx.oncomplete=e=>{releaseWrite=()=>complete.call(tx,e);};}}return request;};
      const oldWrite=put({...a,name:'Earlier pending write'});const end=performance.now()+3000;while(!releaseWrite){if(performance.now()>end)throw Error('Own ordered write timeout');await new Promise(r=>setTimeout(r,10));}
      const newWrite=put({...a,name:'Newest write'});await new Promise(r=>setTimeout(r,20));check(writeCalls===1,'newer same-room write waits for older completion');releaseWrite();await Promise.all([oldWrite,newWrite]);check((await get(a.credentials.roomId)).name==='Newest write','latest same-room journal value retained');
    }finally{IDBObjectStore.prototype.put=orderedPut;releaseWrite?.();}await put(a);
    const originalPut=IDBObjectStore.prototype.put;let aborted=false;
    try{IDBObjectStore.prototype.put=function(value,key){const request=originalPut.call(this,value,key);if(this.transaction.db.name==='localtake-room-access'&&key===a.credentials.roomId)this.transaction.abort();return request;};
      try{await put({...a,name:'Must not commit'});}catch{aborted=true;}
    }finally{IDBObjectStore.prototype.put=originalPut;}
    check(aborted&&JSON.stringify(await get(a.credentials.roomId))===JSON.stringify(a),'aborted write preserves earlier identity');
    const originalTransaction=IDBDatabase.prototype.transaction;let strictRejected=false;
    try{IDBDatabase.prototype.transaction=function(stores,mode,options){return originalTransaction.call(this,stores,mode,this.name==='localtake-room-access'&&mode==='readwrite'?undefined:options);};
      try{await put(fixture('no-strict'));}catch{strictRejected=true;}
    }finally{IDBDatabase.prototype.transaction=originalTransaction;}
    check(strictRejected&&(await get(fixture('no-strict').credentials.roomId))===undefined,'ignored strict durability fails closed');
    const originalSet=Storage.prototype.setItem;const c=fixture('cache-failure');let withoutCache;
    try{Storage.prototype.setItem=function(key,value){if(key==='localtake-rooms')throw new DOMException('Own fixture quota','QuotaExceededError');return originalSet.call(this,key,value);};await put(c);withoutCache=await get(c.credentials.roomId);}
    finally{Storage.prototype.setItem=originalSet;}
    check(JSON.stringify(withoutCache)===JSON.stringify(c),'cache failure leaves durable identity usable');
    const bad=fixture('corrupt');localStorage.setItem('localtake-rooms',JSON.stringify({[bad.credentials.roomId]:bad}));
    await new Promise((resolve,reject)=>{const open=indexedDB.open('localtake-room-access',1);open.onerror=()=>reject(open.error);open.onsuccess=()=>{const db=open.result,tx=db.transaction('rooms','readwrite',{durability:'strict'});tx.objectStore('rooms').put({broken:true},bad.credentials.roomId);tx.oncomplete=()=>{db.close();resolve();};tx.onabort=()=>{db.close();reject(tx.error);};};});
    let invalidRejected=false;try{await get(bad.credentials.roomId);}catch{invalidRejected=true;}
    check(invalidRejected,'invalid durable record cannot fall back to a cached replacement');
    const held=[],joined=[],originalGet=IDBObjectStore.prototype.get,originalJoin=s.room.join,originalHash=location.hash,originalInvite=s.invite,originalError=s.error,originalNotice=s.notice;
    const until=async(count)=>{const end=performance.now()+3000;while(held.length<count){if(performance.now()>end)throw Error('Own room restore probe timeout');await new Promise(r=>setTimeout(r,10));}};
    try{IDBObjectStore.prototype.get=function(key){const request=originalGet.call(this,key);if(this.transaction.db.name==='localtake-room-access'&&[a.credentials.roomId,b.credentials.roomId].includes(key)){const tx=this.transaction,complete=tx.oncomplete;tx.oncomplete=e=>held.push({key,release:()=>complete.call(tx,e)});}return request;};
      s.room.join=async credentials=>{joined.push(credentials.roomId);};
      history.replaceState(null,'','#room='+a.credentials.roomId);const oldA=s.restoreLinkedRoom();await until(1);
      history.replaceState(null,'','#room='+b.credentials.roomId);const oldB=s.restoreLinkedRoom();await until(2);
      history.replaceState(null,'','#room='+a.credentials.roomId);const newA=s.restoreLinkedRoom();await until(3);
      held[0].release();await oldA;held[1].release();await oldB;held[2].release();await newA;
      check(JSON.stringify(joined)===JSON.stringify([a.credentials.roomId]),'late A cannot clear newer A during A-B-A navigation');
    }finally{IDBObjectStore.prototype.get=originalGet;s.room.join=originalJoin;for(const item of held)item.release();history.replaceState(null,'',originalHash||location.pathname);s.invite=originalInvite;s.error=originalError;s.notice=originalNotice;}
    return{actualIndexedDb:true,concurrentRoomWrites:true,sameRoomWritesCommitInCallOrder:true,recoveredWithoutLocalStorage:true,abortedWritePreservesPriorIdentity:true,strictDurabilityRequired:true,cacheFailureNonfatal:true,invalidDurableRecordFailsClosed:true,obsoleteRestoreCannotClearNewerSameRoom:true,realRoomNotJoinedYet:s.room.credentials===null};`);
  assert(Object.values(result).every((v) => v === true));
  save(path.join(caseRoot, "room-access-probe.json"), result);
}

// Independent browser decode of newly exported files. No physical playback or
// color calibration claim. Exact dimensions/counts, finite PCM and fixture pixels.
async function decode(exports) {
  const moduleUrl = `/@fs/${path.resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs").replaceAll("\\", "/")}`;
  const timingUrl = `/@fs/${path.resolve("scripts/native-screen-frame-timing.mjs").replaceAll("\\", "/")}`;
  return browser.act(`const m=await import(${JSON.stringify(moduleUrl)}),{checkScreenFrameTiming}=await import(${JSON.stringify(timingUrl)}),items=${JSON.stringify(exports)},out=[];
  for(const e of items){const response=await fetch(e.url);if(!response.ok)throw Error('Own export fetch');const b=await response.arrayBuffer();if(e.bytes!==b.byteLength)throw Error('Export size '+JSON.stringify({url:e.url,expected:e.bytes,actual:b.byteLength}));
    const h=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b)),n=>n.toString(16).padStart(2,'0')).join('');if(e.sha256&&h!==e.sha256)throw Error('Export hash');
    const t=e.track;if(t.kind==='audio'){const v=new DataView(b);if(v.getUint16(20,true)!==3||v.getUint16(22,true)!==t.channels||v.getUint32(24,true)!==t.sampleRate||v.getUint32(4,true)+8!==b.byteLength)throw Error('F32 WAV format');let at=12,data;while(at+8<=b.byteLength){const n=v.getUint32(at+4,true),s=String.fromCharCode(...new Uint8Array(b,at,4));if(s==='data')data=new DataView(b,at+8,n);at+=8+n+(n%2);}if(!data||at!==b.byteLength)throw Error('WAV chunks');const samples=data.byteLength/(4*t.channels);if(e.samples!==samples)throw Error('PCM count');let peak=0;for(let i=0;i<data.byteLength;i+=4){const n=data.getFloat32(i,true);if(!Number.isFinite(n)||Math.abs(n)>1)throw Error('PCM finite range');peak=Math.max(peak,Math.abs(n));}if(peak<.01)throw Error('Silent fixture');out.push({kind:t.kind,participant:e.participant,trackId:t.trackId,bytes:b.byteLength,sha256:h,samples,peak});
    }else{const input=new m.Input({source:new m.BufferSource(new Uint8Array(b)),formats:m.ALL_FORMATS});try{const video=await input.getPrimaryVideoTrack();if(video.codec!=='avc')throw Error('AVC');const resolution=await video.getTimeResolution(),tolerance=Math.ceil(1e6/resolution)+2,canvas=new OffscreenCanvas(t.width,t.height),ctx=canvas.getContext('2d',{willReadFrequently:true});let frames=0,end=0,previousAt=-1,maxFrameEndOverlapUs=0;for await(const f of new m.VideoSampleSink(video).samples()){const at=Math.round(f.timestamp*1e6);if(f.displayWidth!==t.width||f.displayHeight!==t.height)throw Error('Original dimensions '+JSON.stringify({actual:[f.displayWidth,f.displayHeight],expected:[t.width,t.height]}));const timing=checkScreenFrameTiming({atUs:at,durationUs:Math.round(f.duration*1e6),previousAtUs:previousAt,previousEndUs:end,resolution});previousAt=at;maxFrameEndOverlapUs=Math.max(maxFrameEndOverlapUs,timing.overlapUs);f.draw(ctx,0,0);const pixel=Array.from(ctx.getImageData(Math.floor(t.width/4),Math.floor(t.height/4),1,1).data);const expected=e.native?(t.kind==='screen'?[255,0,0]:[156,156,156]):(t.kind==='screen'?[51,102,153]:[187,102,51]);if(expected.some((n,c)=>Math.abs(pixel[c]-n)>22)||pixel[3]!==255)throw Error('Synthetic export pixel '+JSON.stringify({kind:t.kind,pixel,expected}));end=timing.endUs;frames++;f.close();}if(frames!==e.frames||Math.abs(end-e.durationUs)>tolerance)throw Error('Export count/duration '+JSON.stringify({frames,expected:e.frames,end,duration:e.durationUs,tolerance}));out.push({kind:t.kind,participant:e.participant,trackId:t.trackId,bytes:b.byteLength,sha256:h,width:t.width,height:t.height,frames,durationUs:end,timeResolution:resolution,toleranceUs:tolerance,maxFrameEndOverlapUs});}finally{input.dispose();}}
  }return out;`);
}
function verifyNativeExport(
  root,
  nativeId,
  partial = false,
  participantOnly = false,
  partialParticipant = null,
) {
  const completeFor = (id) =>
    !partial ||
    (partialParticipant ? id !== partialParticipant : id === nativeId);
  const manifest = JSON.parse(
    fs.readFileSync(
      path.join(
        root,
        participantOnly ? "recording-export.json" : "session-export.json",
      ),
    ),
  );
  if (participantOnly) {
    assert(
      manifest.sourceComplete === completeFor(nativeId) &&
        !manifest.sessionMembershipVerified &&
        !manifest.retirementAllowed,
    );
    assert.equal(manifest.report.recording.participantId, nativeId);
  } else {
    assert(
      manifest.rosterVerified &&
        manifest.sourceComplete === !partial &&
        !manifest.retirementAllowed &&
        !manifest.timelineAligned,
    );
    assert.equal(manifest.participants.length, 2);
  }
  const exports = [];
  const verify = (directory, p) => {
    const b = fs.readFileSync(path.join(directory, p.file));
    assert.equal(b.length, p.bytes);
    assert.equal(digest(b), p.sha256);
    return b;
  };
  if (!participantOnly) verify(root, manifest.roster);
  for (const p of participantOnly
    ? [{ id: nativeId }]
    : manifest.participants) {
    if (partial && p.status === "missing") {
      assert.equal(p.package, null);
      assert.equal(p.mediaFiles, 0);
      continue;
    }
    if (!participantOnly)
      assert.equal(p.status, completeFor(p.id) ? "complete" : "partial");
    const child = participantOnly
        ? manifest
        : JSON.parse(verify(root, p.package)),
      directory = participantOnly
        ? root
        : path.join(root, path.dirname(p.package.file));
    assert(
      child.sourceComplete === completeFor(p.id) &&
        child.report.complete === completeFor(p.id) &&
        (!completeFor(p.id)
          ? child.report.issues.length > 0
          : child.report.coverageVerified) &&
        !child.retirementAllowed,
    );
    assert.equal(child.report.tracks.length, 3);
    for (const metadata of child.metadata) verify(directory, metadata.output);
    for (const descriptor of [child.audioTimeline, child.videoTimeline].filter(
      Boolean,
    )) {
      const timeline = JSON.parse(verify(directory, descriptor)),
        relative = path.dirname(descriptor.file);
      for (const output of timeline.outputs) {
        const file = path.join(directory, relative, output.file);
        const bytes = fs.readFileSync(file);
        assert.equal(bytes.length, output.bytes);
        assert.equal(digest(bytes), output.sha256);
        const track = child.report.tracks.find(
          (t) => t.trackId === output.trackId,
        );
        assert(track);
        exports.push({
          // Rust canonical paths use the Windows extended prefix. Vite's /@fs/
          // route expects the ordinary drive path, otherwise it serves HTML.
          url: `/@fs/${(file.startsWith("\\\\?\\") ? file.slice(4) : file).replaceAll("\\", "/")}`,
          bytes: bytes.length,
          sha256: output.sha256,
          track,
          participant: p.id,
          native: p.id === nativeId,
          samples: output.sampleCount,
          frames: output.frameCount,
          durationUs: output.durationUs,
        });
      }
    }
  }
  assert.equal(
    exports.length,
    participantOnly ||
      (partial && manifest.participants.some((p) => p.status === "missing"))
      ? 3
      : 6,
  );
  return { manifest, exports };
}

const backend = await port(),
  frontend = await port(),
  endpoint = "http://127.0.0.1:" + backend,
  origin = "http://127.0.0.1:" + frontend;
function launchStage(phase, nativeHost) {
  if (recordingAbort) phase = "capture";
  if (nativeRecordingAbort)
    phase = {
      prepare: "native-capture",
      resume: "native-recover",
      export: "native-export",
    }[phase];
  const args = [
    nativeRecordingAbort
      ? "source_choices::screen_session_tests::interop_tests::original_tests::native_abort_tests::normal_native_recording_abort_process_stage"
      : "source_choices::screen_session_tests::interop_tests::original_tests::restart_tests::normal_mixed_screen_originals_process_stage",
    "--exact",
    "--ignored",
    "--test-threads=1",
    "--nocapture",
  ];
  const actor = launch(
    path.resolve(config.native.path),
    args,
    base,
    {
      ...process.env,
      LOCALTAKE_SCREEN_ORIGINAL_MIXED_ROOT: runtime,
      LOCALTAKE_SCREEN_ORIGINAL_MIXED_ENDPOINT: origin,
      LOCALTAKE_SCREEN_RESTART_HOST: nativeHost ? "native" : "web",
      LOCALTAKE_SCREEN_RESTART_PHASE: phase,
      LOCALTAKE_SCREEN_RESTART_ABORT: hardAbort ? "true" : "false",
      LOCALTAKE_SCREEN_RECORDING_ABORT: recordingAbort ? "true" : "false",
      LOCALTAKE_NATIVE_RECORDING_ABORT: nativeRecordingAbort ? "true" : "false",
    },
    `native-${nativeHost ? "native" : "web"}-${phase}`,
  );
  save(
    path.join(
      runRoot,
      `native-${nativeHost ? "native" : "web"}-${phase}-intent.json`,
    ),
    {
      phase,
      nativeHost,
      args,
      pid: actor.pid,
      binary: config.native,
      snapshot: config.snapshot,
    },
  );
  return actor;
}
async function nativeExited(actor, phase, caseRoot) {
  const result = await actor.done;
  save(path.join(caseRoot, `process-${phase}-exit.json`), {
    pid: actor.pid,
    ...result,
  });
  assert.equal(result.code, 0, `Native ${phase} process exit`);
  return { pid: actor.pid, ...result };
}
async function browserExited(label) {
  assert.deepEqual(browser.failures, []);
  const pid = browser.child.pid;
  await browser.stop();
  assert.deepEqual(browser.failures, []);
  assert.equal(browser.child.exitCode, 0);
  return {
    label,
    pid,
    exitCode: browser.child.exitCode,
    signal: browser.child.signalCode,
  };
}
function observedProcess(child, watch = [], profile = "") {
  assert(Number.isSafeInteger(child.pid) && child.pid > 0);
  const args = [
    "-NoProfile",
    "-NonInteractive",
    "-File",
    "scripts/native-owned-process-proof.ps1",
    "-TaskProcessId",
    String(child.pid),
  ];
  if (watch.length)
    args.push("-TaskWatchProcessIds", watch.map((p) => p.processId).join(","));
  if (profile) args.push("-TaskExpectedProfilePath", profile);
  const r = spawnSync(
    "C:/Users/Agent/.ivy/tools/powershell-7.6.5/pwsh.exe",
    args,
    {
      cwd: base,
      windowsHide: true,
      encoding: "utf8",
      timeout: 15000,
      maxBuffer: 4 * 1024 * 1024,
    },
  );
  assert.equal(r.status, 0, "Read-only owned-process observation: " + r.stderr);
  return JSON.parse(r.stdout.replace(/^\uFEFF/, ""));
}
const sameLifetime = (a, b) =>
  a.processId === b.processId &&
  a.creationUtc === b.creationUtc &&
  a.executablePath?.toLowerCase() === b.executablePath?.toLowerCase();
function abortGate(child, expected, window, profile = "") {
  assert.equal(child.exitCode, null);
  assert.equal(child.signalCode, null);
  assert(window && window.beforeSpawnMs <= window.afterSpawnMs);
  const proof = observedProcess(child, [], profile),
    root = proof.root;
  assert(
    root &&
      root.processId === child.pid &&
      root.parentProcessId === process.pid,
  );
  assert.equal(
    path.resolve(root.executablePath).toLowerCase(),
    path.resolve(expected.path).toLowerCase(),
  );
  const born = Date.parse(root.creationUtc);
  assert(
    Number.isFinite(born) &&
      born >= window.beforeSpawnMs - 2000 &&
      born <= window.afterSpawnMs + 2000,
    "Exact owned process creation window",
  );
  assert.equal(fs.statSync(expected.path).size, expected.bytes);
  assert.equal(digest(fs.readFileSync(expected.path)), expected.sha256);
  if (profile) {
    assert.equal(path.dirname(path.resolve(profile)), runRoot);
    assert(root.expectedProfileArgumentObserved);
    assert(child.spawnargs.includes("--user-data-dir=" + profile));
  } else
    assert(
      path
        .resolve(expected.path)
        .startsWith(path.join(work, "screen-hard-abort-native-binary-")),
    );
  return {
    observation: proof,
    expectedBinary: expected,
    startWindow: window,
    ownParentVerified: true,
    creationWindowVerified: true,
    executableHashVerified: true,
    profileArgumentVerified: !!profile,
  };
}
async function priorProcessesGone(child, gate, profile = "") {
  const old = gate.observation.observed;
  let after;
  const end = Date.now() + 15000;
  do {
    after = observedProcess(child, old, profile);
    if (!old.some((p) => after.observed.some((q) => sameLifetime(p, q))))
      return after;
    await delay(250);
  } while (Date.now() < end);
  throw Error("Owned pre-abort process lifetime still observed");
}
async function abortNative(actor, caseRoot, nativeHost, recordingId = null) {
  const gate = abortGate(actor, config.native, actor.processStartWindow),
    event = {
      kind: "native",
      nativeHost,
      pid: actor.pid,
      method: "ChildProcess.kill(SIGKILL)",
      gate,
      intentional: true,
      normalOwnerShutdownObserved: false,
    };
  if (recordingId) {
    save(path.join(caseRoot, "native-abort-observe.json"), { recordingId });
    const active = await marker(caseRoot, "native-active-before-abort.json");
    assert.equal(active.nativeProcessId, actor.pid);
    assert.equal(active.recordingId, recordingId);
    assert.equal(active.recorder.phase, "recording");
    assert.equal(active.recorder.recordingId, recordingId);
    assert.equal(active.recorder.status.state, "recording");
    assert.equal(active.recorder.status.sources.length, 3);
    assert(active.recorder.status.sources.every((s) => s.segments >= 2));
    assert(
      active.sessionOpen &&
        active.archiveAvailable &&
        !active.normalOwnerShutdownBeforeAbort,
    );
    const web = await browser.read(
      "({id:s.recording?.meta.recordingId,state:s.recording?.status.state,tracks:s.recording?.meta.trackIds.length,take:s.room.state?.take?.id})",
    );
    assert.equal(web.id, recordingId);
    assert.equal(web.take, recordingId);
    assert.equal(web.state, "recording");
    assert.equal(web.tracks, 3);
    assert.equal(browser.child.exitCode, null);
    event.activeRecordingImmediatelyBeforeAbort = {
      atUtc: new Date().toISOString(),
      native: active,
      web,
      webCompanionAlive: true,
    };
  }
  save(path.join(caseRoot, "native-abort-intent.json"), event);
  plannedAborts.push(event);
  assert(actor.kill("SIGKILL"), "Intentional owned native abort requested");
  const result = await actor.done;
  assert(
    result.signal === "SIGKILL" ||
      (Number.isInteger(result.code) && result.code !== 0),
    "Actual abnormal native exit",
  );
  const after = await priorProcessesGone(actor, gate);
  Object.assign(event, {
    exit: result,
    after,
    allPreviouslyObservedOwnedLifetimesGone: true,
  });
  save(
    path.join(
      caseRoot,
      recordingId
        ? "process-native-capture-exit.json"
        : "process-prepare-exit.json",
    ),
    {
      pid: actor.pid,
      ...result,
      intentionalHardAbort: true,
    },
  );
  save(path.join(caseRoot, "native-abort-result.json"), event);
  return { pid: actor.pid, ...result, intentionalHardAbort: true };
}
async function abortBrowser(caseRoot, nativeHost, recordingId = null) {
  assert.deepEqual(browser.failures, []);
  const child = browser.child,
    gate = abortGate(
      child,
      browser.binaryAtLaunch,
      browser.processStartWindow,
      browser.profile,
    ),
    event = {
      kind: "browser",
      nativeHost,
      pid: child.pid,
      method: "TestBrowser.stop(true): owned ChildProcess handle only",
      gate,
      intentional: true,
    };
  if (recordingId) {
    const active = await browser.read(
      "({id:s.recording?.meta.recordingId,state:s.recording?.status.state,tracks:s.recording?.meta.trackIds.length,take:s.room.state?.take?.id,phase:s.room.state?.take?.phase})",
    );
    assert.equal(active.id, recordingId);
    assert.equal(active.state, "recording");
    assert.equal(active.tracks, 3);
    assert.equal(active.take, recordingId);
    assert.equal(active.phase, "recording");
    assert.equal(native.exitCode, null);
    event.activeRecordingImmediatelyBeforeAbort = {
      atUtc: new Date().toISOString(),
      ...active,
      nativeCompanionAlive: true,
    };
  }
  save(path.join(caseRoot, "browser-abort-intent.json"), event);
  plannedAborts.push(event);
  await browser.stop(true);
  assert(child.exitCode !== null || child.signalCode !== null);
  assert(
    child.exitCode !== 0 || child.signalCode !== null,
    "Actual abnormal browser root exit",
  );
  const after = await priorProcessesGone(child, gate, browser.profile);
  Object.assign(event, {
    exit: { code: child.exitCode, signal: child.signalCode },
    after,
    allPreviouslyObservedOwnedLifetimesGone: true,
    errorsObservedBeforeAbort: 0,
  });
  save(path.join(caseRoot, "browser-abort-result.json"), event);
  return {
    label: "partial-transfer",
    pid: child.pid,
    exitCode: child.exitCode,
    signal: child.signalCode,
    intentionalHardAbort: true,
  };
}
async function restoreWeb(profile, url, webId, storeName) {
  browser = new TestBrowser(profile);
  const beforeSpawnMs = Date.now();
  await browser.start();
  browser.processStartWindow = { beforeSpawnMs, afterSpawnMs: Date.now() };
  await browser.open(url);
  await installWire(true);
  await browser.wait(
    "s.store&&!s.storageRestoring&&s.room.connected",
    "Persisted diagnostic storage and linked room restored",
  );
  assert.equal(await browser.read("s.room.credentials.participantId"), webId);
  assert.equal(await browser.read("s.store.root.name"), storeName);
}
async function collectWebExports(id, nativeId) {
  return browser.act(`const catalogs=(await s.store.catalogs(true)).filter(c=>c.type==='archive'&&c.inventory.recording.recordingId===${JSON.stringify(id)}),out=[];
    for(const c of catalogs){const prefix=c.path.at(-1);for(const f of c.files){const item=s.exported.find(e=>e.name===prefix+'/'+f.name);if(!item)throw Error('Normal exported file list');const b=await(await fetch(item.url)).arrayBuffer(),chunks=[];for(let at=0;at<b.byteLength;at+=16*1024*1024)chunks.push(Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b.slice(at,at+16*1024*1024))),n=>n.toString(16).padStart(2,'0')).join(''));if(JSON.stringify(chunks)!==JSON.stringify(f.chunks))throw Error('Catalog export chunks');const timeline=s.exported.find(e=>e.name===prefix+'/metadata/'+c.inventory.recording.participantId+'.timeline.json'),parsed=await(await fetch(timeline.url)).json(),o=parsed.outputs.find(o=>o.file===f.name),t=c.inventory.tracks.find(t=>t.trackId===o.trackId),segments=c.inventory.segments.filter(s=>s.trackId===t.trackId&&s.epochId===t.epochId);out.push({url:item.url,bytes:item.size,sha256:Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b)),n=>n.toString(16).padStart(2,'0')).join(''),track:t,participant:c.inventory.recording.participantId,native:c.inventory.recording.participantId===${JSON.stringify(nativeId)},samples:segments.reduce((n,s)=>n+(s.sampleCount||0),0),frames:segments.reduce((n,s)=>n+(s.frameCount||0),0),durationUs:o.durationUs});}}
    const sessionFile=s.exported.find(e=>e.name.endsWith('/metadata/session.json'));if(!sessionFile)throw Error('Session export metadata');const session=await(await fetch(sessionFile.url)).json();return{catalogs:catalogs.map(c=>({participant:c.inventory.recording.participantId,complete:c.inventory.complete,issues:c.inventory.issues,files:c.files})),files:out,session};`);
}
async function repeatPartialExport(id) {
  return browser.act(
    `const create=FileSystemFileHandle.prototype.createWritable;let mediaWriteAttempts=0;try{FileSystemFileHandle.prototype.createWritable=function(options){if(this.name.endsWith('.mp4')||this.name.endsWith('.wav')){mediaWriteAttempts++;throw Error('Unchanged partial export must reuse verified media');}return create.call(this,options);};await wire.exportAll({recordingId:${JSON.stringify(id)}});return{mediaWriteAttempts};}finally{FileSystemFileHandle.prototype.createWritable=create;}`,
  );
}
async function recordingBrowserAbort({
  caseRoot,
  profile,
  id,
  nativeId,
  webId,
  nativeHost,
  initialLink,
  recordingLink,
}) {
  let committed;
  await wait(async () => {
    const value = await browser.act(
      `const i=await s.store.scan(${JSON.stringify(id)},${JSON.stringify(webId)});return{inventory:i,active:s.recording?.meta.recordingId===${JSON.stringify(id)}&&s.recording.status.state==='recording'};`,
    );
    assert(value.active);
    assert(!value.inventory.complete);
    assert.equal(value.inventory.tracks.length, 3);
    if (
      value.inventory.tracks.every(
        (t) =>
          value.inventory.segments.filter((s) => s.trackId === t.trackId)
            .length >= 2,
      )
    ) {
      committed = value;
      return true;
    }
    return false;
  }, "Two committed segments per Web source before recording abort");
  save(path.join(caseRoot, "web-committed-before-abort.json"), committed);
  assert.equal(
    await browser.read(
      "wire.incoming.concat(wire.outgoing).filter(m=>m.type==='offer'||m.type==='complete').length",
    ),
    0,
  );
  const storeName = await browser.read("s.store.root.name"),
    resumeUrl = await browser.read(
      "location.origin+location.pathname+'#room='+encodeURIComponent(s.room.credentials.roomId)",
    );
  const browserProcesses = [await abortBrowser(caseRoot, nativeHost, id)];
  save(path.join(caseRoot, "web-aborted.json"), {
    recordingId: id,
    onlyOwnedBrowserAborted: true,
  });
  const companion = await marker(caseRoot, "native-after-browser-abort.json");
  assert(companion.sameTake);
  await restoreWeb(profile, resumeUrl, webId, storeName);
  await browser.wait(
    "!s.busy&&!s.recording&&!s.pendingStart",
    "Web restores interrupted take without restarting recorder",
  );
  const notice = await browser.read(
    "({notice:s.notice,visible:document.body.textContent.includes('unterbrochen'),recording:s.recording===null})",
  );
  assert(notice.notice.includes("unterbrochen") && notice.recording);
  await browser.act("await s.scan();");
  const recovered = await webInventory(id, webId);
  assert(
    !recovered.inventory.complete && recovered.inventory.issues.length > 0,
  );
  assert.equal(recovered.inventory.tracks.length, 3);
  for (const segment of committed.inventory.segments) {
    const current = recovered.inventory.segments.find(
      (s) =>
        s.trackId === segment.trackId &&
        s.epochId === segment.epochId &&
        s.sequence === segment.sequence,
    );
    assert.deepEqual(
      current,
      segment,
      "Committed segment survives browser abort",
    );
  }
  const transferLink = await link(recordingLink);
  save(path.join(caseRoot, "stop.json"), {
    normalHostStopAfterBrowserRecovery: true,
  });
  if (!nativeHost) {
    assert(await browser.read("s.groupActive"));
    await browser.act("await s.record();");
  }
  await marker(caseRoot, "native-saved.json");
  await browser.wait(
    "!s.groupRecording&&!s.recording&&!s.pendingStart&&!s.busy",
    "Companion normally finalized and interrupted Web status settled",
  );
  await browser.act("await s.scan();wire.restartHold=false;wire.pause=false;");
  await browser.wait(
    `[...s.transfer.transfers.values()].some(t=>t.recording.recordingId===${JSON.stringify(id)}&&t.state==='done')`,
    "Actual partial/full Original transfer after recording abort",
    90000,
  );
  const transfer = await browser.act(
    `const t=[...s.transfer.transfers.values()].filter(t=>t.recording.recordingId===${JSON.stringify(id)}&&t.state==='done').at(-1),messages=t.direction==='send'?wire.incoming:wire.outgoing;return{id:t.id,direction:t.direction,files:t.files.length,finalAck:messages.filter(m=>m.id===t.id&&m.type==='complete').length,recordingId:t.recording.recordingId};`,
  );
  assert.equal(transfer.finalAck, 1);
  assert.deepEqual(
    (await webInventory(id, webId)).files,
    recovered.files,
    "Partial source raw remains after transfer",
  );
  save(path.join(caseRoot, "web-recovery-verified.json"), {
    recordingId: id,
    participantId: webId,
    committedSegments: committed.inventory.segments.length,
    recoveredSegments: recovered.inventory.segments.length,
    incomplete: true,
    rawRetainedAfterTransportReceipt: true,
    transfer,
    interruptionNotice: notice,
  });
  const proof = await marker(caseRoot, "proof.json"),
    nativeProcess = await nativeExited(native, "capture", caseRoot);
  const checked = verifyNativeExport(
      proof.nativeExportDirectory,
      nativeId,
      true,
      !nativeHost,
    ),
    nativeDecoded = await decode(checked.exports);
  await browser.wait(
    "s.mesh.remotes.size===0",
    "Native normal disconnect before partial Web export",
  );
  await browser.act(
    `await s.scan();await wire.exportAll({recordingId:${JSON.stringify(id)}});`,
  );
  const first = await collectWebExports(id, nativeId),
    ownCatalog = first.catalogs.find((c) => c.participant === webId);
  save(path.join(caseRoot, "web-export-observed.json"), {
    catalogs: first.catalogs,
    session: first.session,
    media: first.files.map(({ url, ...f }) => f),
  });
  assert(ownCatalog && !ownCatalog.complete && ownCatalog.issues.length > 0);
  const ownSessionEntry = first.session.recordings.find(
    (r) => r.recording.participantId === webId,
  );
  assert(
    ownSessionEntry &&
      !ownSessionEntry.complete &&
      ownSessionEntry.issues.length > 0,
  );
  // The destination keeps the complete host roster. A guest's local export can
  // have no roster; its own explicit partial recording must still be preserved.
  if (!nativeHost)
    assert(first.session.pendingParticipants.some((p) => p.id === webId));
  assert.equal(first.files.length, nativeHost ? 3 : 6);
  const webDecoded = await decode(first.files);
  const repeatWriteGuard = await repeatPartialExport(id);
  assert.equal(repeatWriteGuard.mediaWriteAttempts, 0);
  const repeat = await collectWebExports(id, nativeId);
  assert.deepEqual(
    repeat.files.map((f) => f.sha256),
    first.files.map((f) => f.sha256),
  );
  assert.deepEqual(
    (await webInventory(id, webId)).files,
    recovered.files,
    "Partial source raw remains after normal export",
  );
  await browser.act(
    `const tab=[...document.querySelectorAll('[role="tab"]')].find(b=>b.textContent.includes('Aufnahmen'));if(!tab)throw Error('Production recordings tab');tab.click();`,
  );
  await browser.wait(
    "document.body.textContent.includes('Teilbestand')",
    "Visible production partial recording badge",
  );
  browserProcesses.push(await browserExited("after-partial-export"));
  await restoreWeb(profile, resumeUrl, webId, storeName);
  await browser.wait(
    "!s.busy&&!s.recording&&!s.pendingStart",
    "Third browser does not restart interrupted take",
  );
  await browser.act("await s.scan();");
  const thirdWriteGuard = await repeatPartialExport(id);
  assert.equal(thirdWriteGuard.mediaWriteAttempts, 0);
  const third = await collectWebExports(id, nativeId);
  assert.deepEqual(
    third.files.map((f) => f.sha256),
    first.files.map((f) => f.sha256),
  );
  assert(!third.catalogs.find((c) => c.participant === webId).complete);
  assert.deepEqual(
    (await webInventory(id, webId)).files,
    recovered.files,
    "Partial source raw remains after third process/export",
  );
  browserProcesses.push(await browserExited("after-partial-reopen-export"));
  const result = {
    nativeHost,
    recordingId: id,
    initialLink,
    recordingLink,
    transferLink,
    browserOnlyHardAbortDuringRecording: true,
    committedBeforeAbort: committed.inventory.segments.length,
    recoveredSegments: recovered.inventory.segments.length,
    recoveredInventory: recovered.inventory,
    recoveredOriginalFiles: recovered.files,
    notice,
    transfer,
    nativeProcess,
    browserProcesses,
    nativeExportManifest: checked.manifest,
    nativeExportIsSession: nativeHost,
    nativeDecoded,
    webDecoded,
    webExportSession: first.session,
    webExportCatalogs: first.catalogs,
    partialRawUnchangedAfterTransferAndExports: true,
    repeatAndThirdProcessExportBytesUnchanged: true,
    partialBadgeVisible: true,
    recordingNotAutomaticallyRestarted: true,
    repeatMediaWriteGuard: repeatWriteGuard,
    thirdProcessMediaWriteGuard: thirdWriteGuard,
  };
  save(path.join(caseRoot, "recording-abort-result.json"), result);
  console.log(
    JSON.stringify({
      nativeHost,
      recordingId: id,
      committedSegments: result.committedBeforeAbort,
      recoveredSegments: result.recoveredSegments,
      nativeMedia: nativeDecoded.length,
      webMedia: webDecoded.length,
    }),
  );
  return result;
}
function nativeCommitted(root, id, who) {
  const recording = JSON.parse(
    fs.readFileSync(path.join(root, "recording.json")),
  );
  assert.equal(recording.recordingId, id);
  assert.equal(recording.participantId, who);
  assert.equal(recording.trackIds.length, 3);
  const segments = [],
    files = [],
    tracks = [];
  for (const trackId of recording.trackIds) {
    const parent = path.join(root, "tracks", trackId);
    for (const e of fs.readdirSync(parent, { withFileTypes: true })) {
      assert(!e.isSymbolicLink());
      if (!e.isDirectory()) continue;
      const directory = path.join(parent, e.name),
        track = JSON.parse(fs.readFileSync(path.join(directory, "epoch.json")));
      assert.equal(track.trackId, trackId);
      assert.equal(track.epochId, e.name);
      tracks.push(track);
      for (const name of fs
        .readdirSync(directory)
        .filter((n) => n.endsWith(".segment.json"))
        .sort()) {
        const segment = JSON.parse(fs.readFileSync(path.join(directory, name)));
        assert.equal(segment.recordingId, id);
        assert.equal(segment.participantId, who);
        assert.equal(segment.trackId, trackId);
        assert.equal(segment.epochId, e.name);
        assert.equal(path.basename(segment.fileName), segment.fileName);
        assert(
          segment.byteLength > 0 && segment.byteLength <= 16 * 1024 * 1024,
        );
        const file = path.join(directory, segment.fileName),
          data = fs.readFileSync(file);
        assert.equal(data.length, segment.byteLength);
        assert.equal(digest(data), segment.sha256);
        segments.push(segment);
        files.push({
          path: path.relative(root, file).replaceAll("\\", "/"),
          bytes: data.length,
          hash: digest(data),
        });
      }
    }
  }
  return { recording, tracks, segments, files };
}
async function recordingNativeAbort({
  caseRoot,
  profile,
  id,
  nativeId,
  webId,
  nativeHost,
  initialLink,
  recordingLink,
}) {
  const prepared = await marker(caseRoot, "prepare-proof.json");
  assert.equal(prepared.nativeProcessId, native.pid);
  assert(
    prepared.intentionalHardAbortHold &&
      !prepared.normalOwnerShutdownBeforeAbort,
  );
  const nativeBase = path.join(caseRoot, "native/original/local", id, nativeId);
  let committed;
  await wait(() => {
    committed = nativeCommitted(nativeBase, id, nativeId);
    return committed.recording.trackIds.every(
      (t) => committed.segments.filter((s) => s.trackId === t).length >= 2,
    );
  }, "Two verified native segments per source before active crash");
  save(path.join(caseRoot, "native-committed-before-abort.json"), committed);
  assert.equal(
    await browser.read(
      "wire.incoming.concat(wire.outgoing).filter(m=>m.type==='complete').length",
    ),
    0,
  );
  const storeName = await browser.read("s.store.root.name"),
    resumeUrl = await browser.read(
      "location.origin+location.pathname+'#room='+encodeURIComponent(s.room.credentials.roomId)",
    );
  const nativeProcesses = [await abortNative(native, caseRoot, nativeHost, id)],
    rawAfterAbort = nativeFiles(nativeBase);
  save(path.join(caseRoot, "native-raw-after-abort.json"), rawAfterAbort);
  assert(
    await browser.read(
      `s.recording?.meta.recordingId===${JSON.stringify(id)}&&s.recording.status.state==='recording'`,
    ),
  );
  native = launchStage("resume", nativeHost);
  const recovered = await marker(caseRoot, "native-recovered.json"),
    resumed = await marker(caseRoot, "resumed.json");
  assert(!recovered.complete && recovered.issues.length > 0);
  assert.equal(recovered.tracks.length, 3);
  assert(
    resumed.recordingNotAutomaticallyRestarted &&
      resumed.archiveRestoredWithoutFolderReselection,
  );
  assert.equal(resumed.participantId, nativeId);
  for (const segment of committed.segments)
    assert.deepEqual(
      recovered.segments.find(
        (s) =>
          s.trackId === segment.trackId &&
          s.epochId === segment.epochId &&
          s.sequence === segment.sequence,
      ),
      segment,
    );
  assert.deepEqual(nativeFiles(nativeBase), rawAfterAbort);
  const transferLink = await link(recordingLink);
  assert(
    await browser.read(
      `s.recording?.meta.recordingId===${JSON.stringify(id)}&&s.recording.status.state==='recording'`,
    ),
  );
  const roomAfterNativeResume = await browser.read(
    `({phase:s.room.state?.take?.phase,native:s.room.state?.peers.find(p=>p.id===${JSON.stringify(nativeId)})?.recording,web:s.room.state?.peers.find(p=>p.id===${JSON.stringify(webId)})?.recording})`,
  );
  save(
    path.join(caseRoot, "room-after-native-resume.json"),
    roomAfterNativeResume,
  );
  await browser.wait(
    `s.room.state?.peers.find(p=>p.id===${JSON.stringify(nativeId)})?.recording?.state==='partial'`,
    "Recovered native honestly reports interruption to coordinator",
  );
  assert.equal(resumed.recorder.status?.state, "partial");
  assert(resumed.recorder.reason.includes("unterbrochen"));
  save(path.join(caseRoot, "stop.json"), {
    normalHostStopAfterNativeRecovery: true,
  });
  if (!nativeHost) await browser.act("await s.record();");
  await browser.wait(
    "!s.recording&&!s.pendingStart&&!s.busy&&!s.groupRecording",
    "Web companion normally finishes original take",
    90000,
  );
  await browser.act("await s.scan();");
  const webSaved = await webInventory(id, webId);
  assert(webSaved.inventory.complete);
  assert.equal(webSaved.inventory.tracks.length, 3);
  await browser.wait(
    "s.room.state?.take?.phase==='done'&&!s.groupActive",
    "Normal stop settles both participants after native recovery",
  );
  const roomAfterWebStop = await browser.read(
    `({phase:s.room.state?.take?.phase,groupActive:s.groupActive,native:s.room.state?.peers.find(p=>p.id===${JSON.stringify(nativeId)})?.recording,web:s.room.state?.peers.find(p=>p.id===${JSON.stringify(webId)})?.recording})`,
  );
  save(path.join(caseRoot, "room-after-web-stop.json"), roomAfterWebStop);
  // A complete Web guest may retire raw media after its receipt. Export through
  // the normal production path first; its verified export/catalog stay usable.
  if (nativeHost)
    await browser.act(
      `await wire.exportAll({recordingId:${JSON.stringify(id)}});`,
    );
  save(path.join(caseRoot, "web-saved-after-native-abort.json"), {
    recordingId: id,
    participantId: webId,
    complete: true,
    segments: webSaved.inventory.segments.length,
  });
  await browser.act("wire.restartHold=false;wire.pause=false;");
  await browser.wait(
    `[...s.transfer.transfers.values()].some(t=>t.recording.recordingId===${JSON.stringify(id)}&&t.state==='done')`,
    "Actual transfer after native recording crash",
    90000,
  );
  const transfer = await browser.act(
    `const t=[...s.transfer.transfers.values()].filter(t=>t.recording.recordingId===${JSON.stringify(id)}&&t.state==='done').at(-1),messages=t.direction==='send'?wire.incoming:wire.outgoing;return{id:t.id,direction:t.direction,files:t.files.length,finalAck:messages.filter(m=>m.id===t.id&&m.type==='complete').length,recordingId:t.recording.recordingId};`,
  );
  assert.equal(transfer.finalAck, 1);
  let receivedNative = null;
  if (!nativeHost) {
    receivedNative = await webInventory(id, nativeId);
    assert(
      !receivedNative.inventory.complete &&
        receivedNative.inventory.issues.length > 0,
    );
    assert.equal(
      receivedNative.inventory.segments.length,
      recovered.segments.length,
    );
    for (const segment of recovered.segments)
      assert.deepEqual(
        receivedNative.inventory.segments.find(
          (s) =>
            s.trackId === segment.trackId &&
            s.epochId === segment.epochId &&
            s.sequence === segment.sequence,
        ),
        segment,
      );
  }
  assert.deepEqual(nativeFiles(nativeBase), rawAfterAbort);
  save(path.join(caseRoot, "transfer-finished.json"), transfer);
  const proof = await marker(caseRoot, "proof.json");
  nativeProcesses.push(await nativeExited(native, "native-recover", caseRoot));
  assert(
    !proof.nativeReport.complete &&
      proof.nativeReport.issues.length > 0 &&
      proof.recordingNotAutomaticallyRestarted,
  );
  const checked = verifyNativeExport(
      proof.nativeExportDirectory,
      nativeId,
      true,
      !nativeHost,
      nativeId,
    ),
    nativeDecoded = await decode(checked.exports),
    nativeExportBefore = nativeFiles(proof.nativeExportDirectory, true);
  await browser.wait(
    "s.mesh.remotes.size===0",
    "Recovered native normally disconnected",
  );
  await browser.act(
    `await s.scan();await wire.exportAll({recordingId:${JSON.stringify(id)}});`,
  );
  const first = await collectWebExports(id, nativeId);
  assert.equal(first.files.length, nativeHost ? 3 : 6);
  const own = first.catalogs.find((c) => c.participant === webId);
  assert(own?.complete);
  if (!nativeHost) {
    const partial = first.catalogs.find((c) => c.participant === nativeId),
      entry = first.session.recordings.find(
        (r) => r.recording.participantId === nativeId,
      );
    assert(
      partial &&
        !partial.complete &&
        partial.issues.length > 0 &&
        entry &&
        !entry.complete &&
        entry.issues.length > 0,
    );
    assert(first.session.pendingParticipants.some((p) => p.id === nativeId));
  }
  const webDecoded = await decode(first.files),
    repeatWriteGuard = await repeatPartialExport(id);
  assert.equal(repeatWriteGuard.mediaWriteAttempts, 0);
  const repeat = await collectWebExports(id, nativeId);
  assert.deepEqual(
    repeat.files.map((f) => f.sha256),
    first.files.map((f) => f.sha256),
  );
  if (!nativeHost) {
    await browser.act(
      `const tab=[...document.querySelectorAll('[role="tab"]')].find(b=>b.textContent.includes('Aufnahmen'));if(!tab)throw Error('Production recordings tab');tab.click();`,
    );
    await browser.wait(
      "document.body.textContent.includes('Teilbestand')",
      "Native partial visible at Web host",
    );
  }
  const browserProcesses = [
    await browserExited("after-native-crash-recovery-export"),
  ];
  native = launchStage("export", nativeHost);
  const reopened = await marker(caseRoot, "export-reopened-proof.json");
  nativeProcesses.push(await nativeExited(native, "native-export", caseRoot));
  assert(reopened.nativeProcessReopenedExport);
  assert.deepEqual(
    nativeFiles(proof.nativeExportDirectory, true),
    nativeExportBefore,
  );
  assert.deepEqual(nativeFiles(nativeBase), rawAfterAbort);
  await restoreWeb(profile, resumeUrl, webId, storeName);
  await browser.wait(
    "!s.busy&&!s.recording&&!s.pendingStart",
    "Reopened Web does not create another take",
  );
  await browser.act("await s.scan();");
  const thirdWriteGuard = await repeatPartialExport(id);
  assert.equal(thirdWriteGuard.mediaWriteAttempts, 0);
  const third = await collectWebExports(id, nativeId);
  assert.deepEqual(
    third.files.map((f) => f.sha256),
    first.files.map((f) => f.sha256),
  );
  if (!nativeHost)
    assert(!third.catalogs.find((c) => c.participant === nativeId).complete);
  browserProcesses.push(
    await browserExited("after-native-third-process-export"),
  );
  assert.deepEqual(nativeFiles(nativeBase), rawAfterAbort);
  const result = {
    nativeHost,
    recordingId: id,
    nativeId,
    webId,
    initialLink,
    recordingLink,
    transferLink,
    nativeOnlyHardAbortDuringRecording: true,
    roomAfterNativeResume,
    roomAfterWebStop,
    webCompanionSameTakeKeptRecording: true,
    committedBeforeAbort: committed.segments.length,
    recoveredSegments: recovered.segments.length,
    recoveredInventory: recovered,
    nativeRawFiles: rawAfterAbort,
    receivedNative,
    webCompleteSegments: webSaved.inventory.segments.length,
    transfer,
    nativeProcesses,
    browserProcesses,
    nativeExportManifest: checked.manifest,
    nativeExportIsSession: nativeHost,
    nativeDecoded,
    webDecoded,
    webExportSession: first.session,
    webExportCatalogs: first.catalogs,
    repeatMediaWriteGuard: repeatWriteGuard,
    thirdProcessMediaWriteGuard: thirdWriteGuard,
    repeatAndThirdProcessExportBytesUnchanged: true,
    partialRawUnchangedAfterTransferAndExports: true,
    recordingNotAutomaticallyRestarted: true,
    nativePartialVisibleInWebHost: !nativeHost,
  };
  save(path.join(caseRoot, "native-recording-abort-result.json"), result);
  console.log(
    JSON.stringify({
      nativeHost,
      committedSegments: result.committedBeforeAbort,
      recoveredSegments: result.recoveredSegments,
      nativeMedia: nativeDecoded.length,
      webMedia: webDecoded.length,
    }),
  );
  return result;
}
try {
  const serverRoot = path.join(runRoot, "coordinator");
  fs.mkdirSync(serverRoot);
  fs.writeFileSync(path.join(serverRoot, ".env"), "", { flag: "wx" });
  coordinator = launch(
    path.resolve(config.server.path),
    [],
    serverRoot,
    {
      ...process.env,
      HOST: "127.0.0.1",
      PORT: String(backend),
      PUBLIC_ORIGIN: origin,
      NODE_ENV: "development",
      ROOM_SIGNING_SECRET: randomUUID() + randomUUID(),
      TURN_ENABLED: "false",
      TURN_URLS: "",
      TURN_SHARED_SECRET: "",
      ICE_TRANSPORT_POLICY: "all",
      TELEMETRY_DIR: "",
      CLIENT_DIR: path.join(serverRoot, "empty"),
      MAX_PARTICIPANTS: "4",
    },
    "coordinator",
  );
  await ready(endpoint + "/healthz", coordinator);
  vite = launch(
    process.execPath,
    [
      "node_modules/vite/bin/vite.js",
      "--config",
      "apps/client/vite.config.ts",
      "--host",
      "127.0.0.1",
      "--port",
      String(frontend),
      "--strictPort",
    ],
    base,
    {
      ...process.env,
      PORT: String(backend),
      CLIENT_PORT: String(frontend),
      NODE_ENV: "development",
    },
    "vite",
  );
  await ready(origin, vite);
  const args = [
    lateMediaTransfer
      ? "source_choices::screen_session_tests::interop_tests::original_tests::late_transfer_tests::normal_original_transfer_survives_late_media_consent_both_hosts"
      : "source_choices::screen_session_tests::interop_tests::original_tests::normal_mixed_screen_originals_rebuild_transfer_and_export_both_hosts",
    "--exact",
    "--ignored",
    "--test-threads=1",
    "--nocapture",
  ];
  if (!restart)
    native = launch(
      path.resolve(config.native.path),
      args,
      base,
      {
        ...process.env,
        LOCALTAKE_SCREEN_ORIGINAL_MIXED_ROOT: runtime,
        LOCALTAKE_SCREEN_ORIGINAL_MIXED_ENDPOINT: origin,
      },
      "native",
    );
  else fs.mkdirSync(runtime);
  save(path.join(runRoot, "intent.json"), {
    atUtc: new Date().toISOString(),
    native: config.native,
    server: config.server,
    snapshot: config.snapshot,
    runtime,
    endpoint,
    origin,
    args: restart ? null : args,
    processRestartStages: nativeRecordingAbort
      ? ["native-capture", "native-recover", "native-export"]
      : recordingAbort
        ? ["capture"]
        : restart
          ? ["prepare", "resume", "export"]
          : null,
    recordingAbort,
    nativeRecordingAbort,
    ownedPids: {
      native: native?.pid ?? null,
      coordinator: coordinator.pid,
      vite: vite.pid,
    },
    realDevicesDesktopSpeakerExternalPeers: false,
  });
  for (const nativeHost of [true, false]) {
    const caseRoot = path.join(
      runtime,
      nativeHost ? "native-host" : "web-host",
    );
    if (restart) native = launchStage("prepare", nativeHost);
    const nativeReady = await marker(caseRoot, "ready.json");
    assert.equal(nativeReady.lateMediaTransfer === true, lateMediaTransfer);
    const profile = path.join(
      runRoot,
      nativeHost ? "browser-native-host" : "browser-web-host",
    );
    fs.mkdirSync(profile);
    browser = new TestBrowser(profile);
    if (hardAbort) {
      const file = path.resolve(
        process.env.LOCALTAKE_CHROMIUM ||
          "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
      );
      browser.binaryAtLaunch = {
        path: file,
        bytes: fs.statSync(file).size,
        sha256: digest(fs.readFileSync(file)),
      };
    }
    const beforeSpawnMs = Date.now();
    await browser.start();
    browser.processStartWindow = { beforeSpawnMs, afterSpawnMs: Date.now() };
    await browser.open(origin);
    await setupWeb();
    if (nativeRecordingAbort) await browser.act("wire.restartHold=true;");
    if (config.roomAccessProbe) await roomAccessProbe(caseRoot);
    if (nativeHost) {
      const invite = await marker(caseRoot, "invite.json");
      const token = new URLSearchParams(
        new URL(invite.inviteLink).hash.slice(1),
      ).get("invite");
      await browser.act(
        `s.invite=${JSON.stringify(token)};await s.joinRoom();`,
      );
    } else {
      await browser.act(
        "s.roomName='Own Web Screen host';await s.createRoom();",
      );
      await browser.wait("s.room.connected", "Web host");
      save(path.join(caseRoot, "join.json"), {
        link: await browser.read("s.invitation()"),
      });
    }
    const connected = await marker(caseRoot, "native-connected.json"),
      nativeId = connected.participantId;
    await browser.wait(
      "s.room.connected&&s.room.clock.snapshot().samples>=3&&s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))",
      "Web room ready",
    );
    const webId = await browser.read("s.room.credentials.participantId");
    save(path.join(caseRoot, "web-ready.json"), { participantId: webId });
    await marker(caseRoot, "both-ready.json");
    const initialLink = await link();
    save(path.join(caseRoot, "start.json"), { normalHostPrepare: true });
    if (!nativeHost) await browser.act("await s.record();");
    const recording = await marker(caseRoot, "recording.json"),
      id = recording.recordingId;
    await browser.wait(
      `s.recording?.meta.recordingId===${JSON.stringify(id)}`,
      "Web records same take",
    );
    await delay(2200);
    assert.equal(
      await browser.read(
        "wire.incoming.concat(wire.outgoing).filter(m=>m.type==='offer').length",
      ),
      0,
      "No mutable original offer during recording",
    );
    await browser.act("[...s.mesh.remotes.values()][0].control.close();");
    const recordingLink = await link(initialLink);
    save(path.join(caseRoot, "rebuild-during-recording.json"), {
      link: recordingLink,
    });
    await marker(caseRoot, "recording-link-verified.json");
    assert.equal(await browser.read("s.recording.meta.recordingId"), id);
    if (nativeRecordingAbort) {
      cases.push(
        await recordingNativeAbort({
          caseRoot,
          profile,
          id,
          nativeId,
          webId,
          nativeHost,
          initialLink,
          recordingLink,
        }),
      );
      continue;
    }
    if (recordingAbort) {
      cases.push(
        await recordingBrowserAbort({
          caseRoot,
          profile,
          id,
          nativeId,
          webId,
          nativeHost,
          initialLink,
          recordingLink,
        }),
      );
      continue;
    }
    await delay(2300);
    save(path.join(caseRoot, "stop.json"), { normalHostStop: true });
    if (!nativeHost) await browser.act("await s.record();");
    await marker(caseRoot, "native-saved.json");
    await browser.wait(
      "!s.recording&&!s.pendingStart&&!s.busy&&wire.held",
      "Durable first media ACK and held next file",
      90000,
    );
    const ownWeb = await webInventory(id, webId);
    assert(ownWeb.inventory.complete);
    assert.equal(ownWeb.inventory.tracks.length, 3);
    const webScreen = ownWeb.inventory.tracks.find((t) => t.kind === "screen");
    assert.deepEqual([webScreen.width, webScreen.height], [1920, 1080]);
    const nativeBase = path.join(
        caseRoot,
        "native/original/local",
        id,
        nativeId,
      ),
      sourceBefore = nativeFiles(nativeBase);
    const partial = nativeHost
      ? {
          files: nativeFiles(
            path.join(caseRoot, "native/original/local", id, webId),
          ),
        }
      : await webInventory(id, nativeId);
    const commits = partial.files.filter((f) =>
      f.path.endsWith(".segment.json"),
    );
    assert.equal(commits.length, 1);
    if (!nativeHost) assert.equal(partial.inventory.complete, false);
    assert.equal(
      await browser.read(
        "wire.incoming.concat(wire.outgoing).filter(m=>m.type==='complete').length",
      ),
      0,
    );
    const receiptRoot = path.join(
      caseRoot,
      "native/original/local",
      id,
      nativeHost ? webId : nativeId,
      "metadata",
      nativeHost ? "received" : "transfers",
    );
    if (fs.existsSync(receiptRoot))
      assert.equal(
        fs.readdirSync(receiptRoot).filter((n) => n.endsWith(".json")).length,
        0,
      );
    save(path.join(caseRoot, "partial-observed.json"), {
      partialCommitFiles: commits.length,
      partialFiles: partial.files.length,
      finalReceiptBeforeRebuild: false,
      sourceSegments: ownWeb.inventory.segments.length,
    });
    await marker(caseRoot, "native-partial-seen.json");
    let restartState = null,
      mediaCapability = null,
      releasedMediaRequests = null;
    if (restart) {
      const prepared = await marker(caseRoot, "prepare-proof.json");
      assert.equal(prepared.nativeProcessId, native.pid);
      const storeName = await browser.read("s.store.root.name"),
        resumeUrl = await browser.read(
          "location.origin+location.pathname+'#room='+encodeURIComponent(s.room.credentials.roomId)",
        );
      if (config.roomAccessProbe) {
        const accessUrl = `/@fs/${path.resolve("apps/client/src/room/room-access.ts").replaceAll("\\", "/")}`;
        const access = await browser.act(
          `const {readRoomAccess}=await import(${JSON.stringify(accessUrl)}),saved=await readRoomAccess(s.room.credentials.roomId),cached=JSON.parse(localStorage.getItem('localtake-rooms')||'{}')[s.room.credentials.roomId];return{journalMatches:saved?.credentials.participantId===s.room.credentials.participantId&&saved?.credentials.token===s.room.credentials.token,cacheMatches:cached?.credentials.participantId===s.room.credentials.participantId&&cached?.credentials.token===s.room.credentials.token};`,
        );
        assert(access.journalMatches && access.cacheMatches);
        save(path.join(caseRoot, "room-access-before-restart.json"), access);
      }
      if (hardAbort)
        assert(
          prepared.intentionalHardAbortHold &&
            prepared.sessionOpenBeforeAbort &&
            prepared.archiveAvailableBeforeAbort &&
            prepared.nativeOriginalsFullyFinalizedBeforeAbort &&
            !prepared.nativeShutdownWasRunBeforeAbort &&
            !prepared.actualActorMediaAndTargetJoinedBeforeProof,
        );
      const nativeProcesses = [
          hardAbort
            ? await abortNative(native, caseRoot, nativeHost)
            : await nativeExited(native, "prepare", caseRoot),
        ],
        browserProcesses = [
          hardAbort
            ? await abortBrowser(caseRoot, nativeHost)
            : await browserExited("partial-transfer"),
        ];
      await restoreWeb(profile, resumeUrl, webId, storeName);
      assert.deepEqual((await webInventory(id, webId)).files, ownWeb.files);
      native = launchStage("resume", nativeHost);
      const resumed = await marker(caseRoot, "resumed.json");
      assert.equal(resumed.participantId, nativeId);
      restartState = {
        storeName,
        resumeUrl,
        nativeProcesses,
        browserProcesses,
        partialFiles: partial.files,
        originalNativeFiles: sourceBefore,
        intentionalHardAbort: hardAbort,
      };
      await browser.act("wire.restartHold=false;wire.pause=false;");
    } else if (lateMediaTransfer) {
      mediaCapability = await lateTransferConsent({
        browser,
        caseRoot,
        marker,
        save,
        wait,
        previousLink: recordingLink,
        nativeId,
        webId,
        recordingId: id,
        partialBefore: partial.files,
        readPartial: async () =>
          nativeHost
            ? nativeFiles(
                path.join(caseRoot, "native/original/local", id, webId),
              )
            : (await webInventory(id, nativeId)).files,
      });
      releasedMediaRequests = await browser.act(
        "return wire.releaseHeldGets();",
      );
      assert.equal(releasedMediaRequests.remainingHeld, 0);
      if (!nativeHost)
        assert.equal(releasedMediaRequests.currentRequestsReleased, 1);
      save(
        path.join(caseRoot, "media-capability-released-requests.json"),
        releasedMediaRequests,
      );
    } else
      await browser.act(
        "[...s.mesh.remotes.values()][0].control.close();wire.pause=false;",
      );
    const transferLink = await link(recordingLink);
    save(path.join(caseRoot, "transfer-rebuilt.json"), { link: transferLink });
    await browser.wait(
      nativeHost
        ? "s.sync.items.some(i=>i.state==='done')"
        : "[...s.transfer.transfers.values()].some(t=>t.direction==='receive'&&t.state==='done')",
      "Final durable original ACK after RTC rebuild",
      90000,
    );
    const transfers = await browser.act(
      `const t=[...s.transfer.transfers.values()].filter(t=>t.recording.recordingId===${JSON.stringify(id)}&&t.state==='done').at(-1);if(!t)throw Error('Completed transfer');const incoming=wire.incoming.filter(m=>m.id===t.id),outgoing=wire.outgoing.filter(m=>m.id===t.id);const messages=t.direction==='send'?incoming:outgoing;return{id:t.id,direction:t.direction,files:t.files,get:messages.filter(m=>m.type==='get').length,stored:messages.filter(m=>m.type==='stored').length,complete:messages.filter(m=>m.type==='complete').length,receipt:t.direction==='send'?!!await s.store.transferReceipt(s.sync.items.find(i=>i.transferId===t.id).inventory,${JSON.stringify(nativeId)},s.sync.items.find(i=>i.transferId===t.id).fingerprint):null};`,
    );
    assert(transfers.get > 0 && transfers.get < transfers.files.length);
    assert.equal(transfers.stored, transfers.files.length);
    assert.equal(transfers.complete, 1);
    if (nativeHost) {
      assert(transfers.receipt);
      const actual = nativeFiles(
        path.join(caseRoot, "native/original/local", id, webId),
      );
      assert.deepEqual(actual, ownWeb.files);
      const retirement = await browser.act(
        `let remaining=0;try{remaining=(await s.store.scan(${JSON.stringify(id)},${JSON.stringify(webId)})).segments.length;}catch(e){if(e.name!=='NotFoundError')throw e;}return{remaining,catalogRetained:s.library.some(i=>i.recording.recordingId===${JSON.stringify(id)}&&i.recording.participantId===${JSON.stringify(webId)}&&i.transferredTo===${JSON.stringify(nativeId)})};`,
      );
      assert.equal(retirement.remaining, 0);
      assert(retirement.catalogRetained);
      transfers.webRawRetiredAfterReceipt = true;
      transfers.webTransferCatalogRetained = true;
    } else {
      const received = await webInventory(id, nativeId);
      assert(received.inventory.complete);
      // Native sequence reservations are private crash-recovery metadata.
      // The wire carries each committed public segment descriptor once.
      const expected = sourceBefore.filter(
        (f) => !path.basename(f.path).startsWith(".sequence-"),
      );
      assert.deepEqual(received.files, expected);
      assert.deepEqual(
        [...transfers.files].sort((a, b) => a.path.localeCompare(b.path)),
        expected,
      );
      transfers.nativePrivateReservationsRetainedOutsideWire = true;
    }
    assert.deepEqual(nativeFiles(nativeBase), sourceBefore);
    save(path.join(caseRoot, "transfer-finished.json"), {
      ...transfers,
      webOriginals: ownWeb,
      sourceNativeFiles: sourceBefore,
      receivedBytesMatch: true,
      reusedFiles: transfers.files.length - transfers.get,
      releasedMediaRequests,
    });
    const proof = await marker(caseRoot, "proof.json");
    if (restart)
      restartState.nativeProcesses.push(
        await nativeExited(native, "resume", caseRoot),
      );
    let exported;
    if (nativeHost) {
      const x = verifyNativeExport(proof.nativeExportDirectory, nativeId);
      exported = {
        scope: "native normal actor session export",
        manifest: x.manifest,
        decoded: await decode(x.exports),
      };
      assert(proof.nativeExportRepeatBytesUnchanged);
    } else {
      await browser.wait(
        "s.mesh.remotes.size===0",
        "Native disconnect before host export",
      );
      await browser.act(
        `await s.scan();await wire.exportAll({recordingId:${JSON.stringify(id)}});`,
      );
      const prepare = async () =>
        browser.act(
          `const catalogs=(await s.store.catalogs(true)).filter(c=>c.type==='archive'&&c.inventory.recording.recordingId===${JSON.stringify(id)}),out=[];for(const c of catalogs){const prefix=c.path.at(-1);for(const f of c.files){const item=s.exported.find(e=>e.name===prefix+'/'+f.name);if(!item)throw Error('Normal exported file list');const b=await(await fetch(item.url)).arrayBuffer();const chunks=[];for(let at=0;at<b.byteLength;at+=16*1024*1024)chunks.push(Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b.slice(at,at+16*1024*1024))),n=>n.toString(16).padStart(2,'0')).join(''));if(JSON.stringify(chunks)!==JSON.stringify(f.chunks))throw Error('Catalog export chunks');const timeline=s.exported.find(e=>e.name===prefix+'/metadata/'+c.inventory.recording.participantId+'.timeline.json');const parsed=await(await fetch(timeline.url)).json();const o=parsed.outputs.find(o=>o.file===f.name),t=c.inventory.tracks.find(t=>t.trackId===o.trackId);const segments=c.inventory.segments.filter(s=>s.trackId===t.trackId&&s.epochId===t.epochId);out.push({url:item.url,bytes:item.size,sha256:Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b)),n=>n.toString(16).padStart(2,'0')).join(''),track:t,participant:c.inventory.recording.participantId,native:c.inventory.recording.participantId===${JSON.stringify(nativeId)},samples:segments.reduce((n,s)=>n+(s.sampleCount||0),0),frames:segments.reduce((n,s)=>n+(s.frameCount||0),0),durationUs:o.durationUs});}}return{catalogs:catalogs.map(c=>({participant:c.inventory.recording.participantId,complete:c.inventory.complete,files:c.files})),files:out};`,
        );
      const first = await prepare();
      assert.equal(first.catalogs.length, 2);
      assert(first.catalogs.every((c) => c.complete));
      assert.equal(first.files.length, 6);
      const decoded = await decode(first.files);
      await browser.act(
        `await wire.exportAll({recordingId:${JSON.stringify(id)}});`,
      );
      const repeat = await prepare();
      assert.deepEqual(
        repeat.files.map((f) => f.sha256),
        first.files.map((f) => f.sha256),
      );
      exported = {
        scope: "normal Web runtime session export",
        catalogs: first.catalogs,
        decoded,
        repeatMediaHashesUnchanged: true,
      };
    }
    assert.equal(exported.decoded.filter((e) => e.kind === "screen").length, 2);
    assert.equal(exported.decoded.filter((e) => e.kind === "video").length, 2);
    assert.equal(exported.decoded.filter((e) => e.kind === "audio").length, 2);
    if (restart) {
      const nativeExportBefore = nativeHost
        ? nativeFiles(proof.nativeExportDirectory, true)
        : null;
      restartState.browserProcesses.push(
        await browserExited("after-transfer-export"),
      );
      native = launchStage("export", nativeHost);
      const reopened = await marker(caseRoot, "export-reopened-proof.json");
      restartState.nativeProcesses.push(
        await nativeExited(native, "export", caseRoot),
      );
      assert.deepEqual(nativeFiles(nativeBase), sourceBefore);
      if (nativeHost) {
        assert(reopened.nativeProcessReopenedExport);
        assert.deepEqual(
          nativeFiles(proof.nativeExportDirectory, true),
          nativeExportBefore,
        );
      }
      await restoreWeb(
        profile,
        restartState.resumeUrl,
        webId,
        restartState.storeName,
      );
      if (!nativeHost) {
        await browser.act(
          `await s.scan();await wire.exportAll({recordingId:${JSON.stringify(id)}});`,
        );
        const hashes = await browser.act(
          `const out=[];for(const e of s.exported.filter(e=>e.name.endsWith('.mp4')||e.name.endsWith('.wav'))){const b=await(await fetch(e.url)).arrayBuffer();out.push(Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b)),n=>n.toString(16).padStart(2,'0')).join(''));}return out.sort();`,
        );
        assert.deepEqual(hashes, exported.decoded.map((e) => e.sha256).sort());
      } else {
        await browser.wait(
          `s.library.some(i=>i.recording.recordingId===${JSON.stringify(id)}&&i.transferredTo===${JSON.stringify(nativeId)})`,
          "Durable transferred catalog after second browser restart",
        );
      }
      restartState.browserProcesses.push(
        await browserExited("after-export-reopen"),
      );
      restartState.sameParticipantAndStorageRestoredTwice = true;
      restartState.repeatExportAfterThirdProcessBytesUnchanged = true;
      delete restartState.resumeUrl;
      save(path.join(caseRoot, "process-restart-proof.json"), restartState);
    }
    assert.deepEqual(browser.failures, []);
    const result = {
      nativeHost,
      browser: browser.version,
      recordingId: id,
      nativeId,
      webId,
      initialLink,
      recordingLink,
      transferLink,
      transfer: {
        requested: transfers.get,
        files: transfers.files.length,
        reused: transfers.files.length - transfers.get,
        finalAck: transfers.complete,
      },
      nativeSourceSegments: proof.nativeReport.segments.length,
      webSourceSegments: ownWeb.inventory.segments.length,
      sourceScreenDimensions: { native: [640, 360], web: [1920, 1080] },
      exported,
      processRestart: restartState,
      mediaCapabilityDuringTransfer: mediaCapability,
      releasedMediaRequests,
      normalOwnerProof: path
        .relative(base, path.join(caseRoot, "proof.json"))
        .replaceAll("\\", "/"),
      noUnhandledOrCsp: true,
      automaticWebExportDeferredOnlyUntilExplicitNormalExport: true,
    };
    save(path.join(caseRoot, "result.json"), result);
    cases.push(result);
    await browser.stop();
    browser = null;
    console.log(
      JSON.stringify({
        nativeHost,
        recordingId: id,
        exportedMedia: exported.decoded.length,
        reusedFiles: transfers.files.length - transfers.get,
      }),
    );
  }
  const end = await native.done;
  assert.equal(end.code, 0);
} catch (e) {
  error = String(e);
  if (fs.existsSync(runtime))
    fs.writeFileSync(path.join(runtime, "abort.txt"), error + "\n", {
      flag: "wx",
    });
  if (lateMediaTransfer && browser) {
    try {
      const diagnostic = await browser.act(
        `return {paused:wire.pause,held:wire.held,heldGets:wire.heldGets.map(q=>({id:q.id,index:q.index,ready:q.channel.readyState})),transfers:[...s.transfer.transfers.values()].slice(-8).map(t=>({id:t.id,direction:t.direction,state:t.state,index:t.index,files:t.files.length,bytes:t.bytes,total:t.total,error:t.error})),incoming:wire.incoming.slice(-16).map(m=>({type:m.type,id:m.id,index:m.index})),outgoing:wire.outgoing.slice(-16).map(m=>({type:m.type,id:m.id,index:m.index})),links:[...s.mesh.remotes.values()].map(r=>({link:r.linkId,control:r.control?.readyState,files:r.files?.readyState}))};`,
      );
      save(path.join(runRoot, "late-transfer-failure-state.json"), diagnostic);
    } catch (diagnosticError) {
      save(path.join(runRoot, "late-transfer-failure-state-error.json"), {
        error: String(diagnosticError),
      });
    }
  }
} finally {
  await browser?.stop();
  let nativeForced = false;
  if (native && native.exitCode === null && native.signalCode === null) {
    await Promise.race([native.done, delay(90000, undefined, { ref: false })]);
    if (native.exitCode === null && native.signalCode === null) {
      nativeForced = true;
      await stop(native);
    }
  }
  const coordinatorExit = await stop(coordinator),
    viteExit = await stop(vite);
  save(path.join(runRoot, "result.json"), {
    atUtc: new Date().toISOString(),
    elapsedMs: Date.now() - started,
    runtime: path.relative(base, runtime).replaceAll("\\", "/"),
    cases,
    error: error ?? null,
    nativeExit: native ? await native.done : null,
    nativeForced,
    intentionalAborts: plannedAborts,
    intentionalNativeAborts: plannedAborts.filter((a) => a.kind === "native")
      .length,
    intentionalBrowserAborts: plannedAborts.filter((a) => a.kind === "browser")
      .length,
    coordinatorExit,
    viteExit,
    remainingOwnedChildren: children.size,
    allSelectedCasesPassed: !error && cases.length === 2,
    noAttachments: true,
  });
  console.log(
    JSON.stringify({
      runRoot: path.relative(base, runRoot).replaceAll("\\", "/"),
      runtime: config.root,
      error: error ?? null,
      cases: cases.length,
      nativeForced,
      intentionalNativeAborts: plannedAborts.filter((a) => a.kind === "native")
        .length,
      intentionalBrowserAborts: plannedAborts.filter(
        (a) => a.kind === "browser",
      ).length,
      remainingOwnedChildren: children.size,
    }),
  );
}
if (error) throw Error(error);
