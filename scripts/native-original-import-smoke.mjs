// Complete raw-original import using synthetic media, actual Web LocalStore and
// native file APIs. Disposable profiles/loopback only; no sensors or deletion.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, randomUUID, randomBytes } from "node:crypto";
import { mkdir, mkdtemp, readFile, readdir, stat, writeFile, symlink } from "node:fs/promises";
import { createServer } from "node:net";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";
import { allWebFiles } from "./native-web-catalog-cases.mjs";
import { partialImportCases } from "./native-partial-import-cases.mjs";

const root = await mkdtemp(resolve("work/original-import-"));
const extension = process.platform === "win32" ? ".exe" : "";
const children = new Set(), cases = [], browser = new TestBrowser(join(root, "browser"));
const uiEnabled = process.argv.includes("--slint-import-ui");
const partialUiEnabled = process.argv.includes("--slint-partial-import-ui");
const partialEnabled = process.argv.includes("--partial-import") || partialUiEnabled;
const digest = b => createHash("sha256").update(b).digest("hex");
function launch(file, args = [], env = process.env) {
  const child = spawn(file, args, { env, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
  child.errors = ""; children.add(child);
  child.on("error", e => { child.errors += String(e); });
  child.stderr.on("data", b => { child.errors = (child.errors + b).slice(-4000); });
  child.stdin.on("error", () => {});
  child.once("close", () => children.delete(child));
  return child;
}
async function stop(child) {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const closed = once(child, "close"); child.kill(); await closed;
}
async function cli(name, args, success = true) {
  const child = launch(resolve(`target/debug/examples/${name}${extension}`), args);
  let output = ""; child.stdout.on("data", b => { output += b; assert(output.length < 1024 * 1024); });
  const closed = once(child, "close"); child.stdin.end();
  const timeout = setTimeout(() => child.kill(), 60000);
  let code; try { [code] = await closed; } finally { clearTimeout(timeout); }
  if (!success) { assert.notEqual(code, 0); assert.equal(output.trim(), ""); return child.errors; }
  assert.equal(code, 0, name + ': ' + args[1] + ': ' + child.errors); return JSON.parse(output);
}
class Probe {
  constructor(directory) {
    this.child = launch(resolve(`target/debug/examples/archive_probe${extension}`), [directory]); this.events = [];
    createInterface({ input: this.child.stdout }).on("line", s => this.events.push(JSON.parse(s)));
  }
  async wait(event, after = 0) {
    for (let i = 0; i < 2250; i++) {
      const value = this.events.slice(after).find(v => v.event === event); if (value) return value;
      assert.equal(this.child.exitCode, null, this.child.errors); await delay(20);
    }
    throw Error("archive probe deadline: " + event);
  }
  async request(command, event) { const after = this.events.length; this.child.stdin.write(JSON.stringify(command) + "\n"); return this.wait(event, after); }
  async close() { const closed = once(this.child, "close"); await this.request({ type: "close" }, "closed"); assert.equal((await closed)[0], 0); }
}
async function port() {
  const s = createServer(); await new Promise(r => s.listen(0, "127.0.0.1", r)); const p = s.address().port;
  await new Promise(r => s.close(r)); return p;
}
async function ready(url, child) {
  for (let i = 0; i < 150; i++) {
    assert.equal(child.exitCode, null, child.errors);
    try { if ((await fetch(url, { signal: AbortSignal.timeout(1000) })).ok) return; } catch {}
    await delay(200);
  }
  throw Error("owned server readiness deadline");
}
async function materialize(directory, files) {
  await mkdir(directory, { recursive: true });
  for (const [path, data] of files) {
    const parts = path.split("/"); assert(parts.every(p => p && p !== "." && p !== ".." && !/[\\:]/.test(p)));
    await mkdir(join(directory, ...parts.slice(0, -1)), { recursive: true });
    await writeFile(join(directory, ...parts), Buffer.from(data, "base64"));
  }
}
const receipt = (r, tracks, segments) => ({ formatVersion: 1, recordingId: r.recordingId, participantId: r.participantId,
  finishedAt: new Date().toISOString(), issues: [], timing: { startMs: 0, stopMs: 1000 },
  sources: tracks.map(t => ({ trackId: t.trackId, kind: t.kind, label: t.label, state: "saved", savedSeconds: 1, capturedSeconds: 1,
    bytes: segments.filter(s => s.trackId === t.trackId).reduce((n,s) => n+s.byteLength,0), segments: segments.filter(s => s.trackId === t.trackId).length })) });
let result;
try {
  await mkdir(browser.profile);
  const sp = await port(), vp = await port(), origin = `http://127.0.0.1:${vp}`;
  const env = { ...process.env, HOST: "127.0.0.1", PORT: String(sp), PUBLIC_ORIGIN: origin, NODE_ENV: "development",
    ROOM_SIGNING_SECRET: randomBytes(32).toString("hex"), TURN_ENABLED: "false", TURN_URLS: "", TURN_SHARED_SECRET: "", TELEMETRY_DIR: "", CLIENT_DIR: resolve("dist/client") };
  const server = launch(resolve(`target/debug/localtake-server${extension}`), [], env);
  await ready(`http://127.0.0.1:${sp}/healthz`, server);
  const vite = launch(process.execPath, ["node_modules/vite/bin/vite.js", "--config", "apps/client/vite.config.ts", "--host", "127.0.0.1", "--port", String(vp), "--strictPort"], env);
  await ready(origin, vite); await browser.start(); await browser.open(origin);
  const encoded = await browser.act(`
    const packets=[],canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d');let description,error;
    const b64=b=>{let s='';for(let i=0;i<b.length;i+=8192)s+=String.fromCharCode(...b.subarray(i,i+8192));return btoa(s)};
    const encoder=new VideoEncoder({output(c,m){const b=new Uint8Array(c.byteLength);c.copyTo(b);packets.push({timestampUs:c.timestamp,data:b64(b),key:c.type==='key'});if(m.decoderConfig?.description)description=b64(new Uint8Array(m.decoderConfig.description));},error:e=>error=String(e)});
    try{encoder.configure({codec:'avc1.42001f',width:320,height:180,bitrate:1000000,framerate:30,latencyMode:'realtime',avc:{format:'avc'}});
      for(let i=0;i<30;i++){ctx.fillStyle=i%2?'rgb(25,160,220)':'rgb(220,40,20)';ctx.fillRect(0,0,320,180);const f=new VideoFrame(canvas,{timestamp:i*33333,duration:i===29?33343:33333});encoder.encode(f,{keyFrame:i===0});f.close();}await encoder.flush();if(error)throw Error(error);
    }finally{encoder.close();}if(packets.length!==30||!description)throw Error('synthetic H264 incomplete');return {packets,description};
  `);
  const aid = randomUUID(), vid = randomUUID(), time = new Date().toISOString();
  const recording = { formatVersion: 1, recordingId: randomUUID(), participantId: randomUUID(), participantName: "Import ÄΩ 😀", createdAt: time,
    appVersion: "original-import-test", trackIds: [aid,vid], roomId: randomUUID(), sessionName: "Original import", sessionStartedAt: time, purpose: "recording" };
  const track = (id,kind) => ({ formatVersion: 1, trackId: id, epochId: randomUUID(), label: `Synthetic ${kind}`, kind, codec: kind==='audio'?'pcm-f32':'avc',
    ...(kind==='audio'?{sampleRate:48000,channels:2}:{width:320,height:180,frameRate:30,bitrate:1000000}), localStartMs:0,
    clock:{id:randomUUID(),epoch:'original-import-clock',localMs:0,offsetMs:0,drift:1,uncertaintyMs:0.1,samples:8},settings:{synthetic:true} });
  const tracks = [track(aid,"audio"),track(vid,"video")], source = join(root,"native-source");
  const probe = new Probe(source); await probe.wait("ready");
  await probe.request({type:"init",recording,tracks},"initialized");
  const samples = Buffer.alloc(48000*2*4);
  for(let i=0;i<48000;i++){samples.writeFloatLE(((i%257)-128)/256,i*8);samples.writeFloatLE(-((i%257)-128)/512,i*8+4);}
  const segments=[];
  for(let sequence=0;sequence<2;sequence++){
    await probe.request({type:"audio.begin",trackId:aid,sequence,sampleStart:sequence*24000},"audio.begin");
    const part=samples.subarray(sequence*24000*8,(sequence+1)*24000*8);
    for(let at=0;at<part.length;at+=32768)await probe.request({type:"audio.data",data:part.subarray(at,at+32768).toString("base64")},"audio.data");
    segments.push((await probe.request({type:"audio.finish"},"committed")).segment);
  }
  await probe.request({type:"video.begin",trackId:vid,sequence:0,mediaStartUs:0,description:encoded.description},"video.begin");
  for(const [i,p]of encoded.packets.entries())await probe.request({type:"video.packet",...p,durationUs:i===29?33343:33333},"video.packet");
  segments.push((await probe.request({type:"video.finish"},"committed")).segment);
  assert.equal((await probe.request({type:"finish",completion:receipt(recording,tracks,segments)},"finished")).report.complete,true);
  await probe.close();
  const nativeFiles=await allWebFiles(source), video=segments.find(s=>s.trackId===vid);
  const videoBytes=await readFile(join(source,"local",recording.recordingId,recording.participantId,"tracks",vid,tracks[1].epochId,video.fileName));
  const web = await browser.act(`
    const {LocalStore}=await import('/src/storage/store.ts'),{encodeWav}=await import('/src/recorder/wav.ts');
    const r=${JSON.stringify({...recording,recordingId:randomUUID(),participantId:randomUUID(),appVersion:"web-original-import-test"})},tracks=${JSON.stringify(tracks)};
    const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('original-import-'+crypto.randomUUID(),{create:true}),store=new LocalStore(root),segments=[];
    await store.initialize(r);for(const t of tracks)await store.initializeTrack(r,t);
    for(let sequence=0;sequence<2;sequence++){const values=new Float32Array(24000*2);for(let i=0;i<24000;i++){values[i*2]=(((i+sequence*24000)%257)-128)/256;values[i*2+1]=-(((i+sequence*24000)%257)-128)/512;}
      segments.push(await store.commit(r,tracks[0],{sequence,fileName:String(sequence).padStart(6,'0')+'_'+String(sequence*500000).padStart(12,'0')+'us.wav',mediaStartUs:sequence*500000,mediaDurationUs:500000,sampleStart:sequence*24000,sampleCount:24000},encodeWav(values,48000,2)));}
    const b=Uint8Array.from(atob(${JSON.stringify(videoBytes.toString("base64"))}),c=>c.charCodeAt(0));
    segments.push(await store.commit(r,tracks[1],{sequence:0,fileName:'000000_000000000000us.mp4',mediaStartUs:0,mediaDurationUs:1000000,frameCount:30,firstFrameIsKey:true},b.buffer));
    await store.finish(r,{formatVersion:1,recordingId:r.recordingId,participantId:r.participantId,finishedAt:new Date().toISOString(),issues:[],timing:{startMs:0,stopMs:1000},sources:tracks.map(t=>({trackId:t.trackId,label:t.label,kind:t.kind,state:'saved',savedSeconds:1,capturedSeconds:1,bytes:segments.filter(s=>s.trackId===t.trackId).reduce((n,s)=>n+s.byteLength,0),segments:segments.filter(s=>s.trackId===t.trackId).length}))});
    const inventory=await store.scan(r.recordingId,r.participantId);if(!inventory.complete)throw Error(JSON.stringify(inventory.issues));
    const files=[];async function walk(parent,prefix){for await(const e of parent.values()){const p=prefix?prefix+'/'+e.name:e.name;if(e.kind==='directory')await walk(e,p);else{const b=new Uint8Array(await(await e.getFile()).arrayBuffer());let s='';for(let i=0;i<b.length;i+=8192)s+=String.fromCharCode(...b.subarray(i,i+8192));files.push([p,btoa(s)]);}}}await walk(root,'');return {recording:r,files,inventory};
  `);
  const webSource=join(root,"web-source");await materialize(webSource,web.files);
  for(const [label,directory,r] of [["native-mixed",source,recording],["web-store-mixed",webSource,web.recording]]){
    const before=await allWebFiles(directory), destination=join(root,label+"-imported");await mkdir(destination);
    const args=[directory,destination,r.recordingId,r.participantId];
    const imported=await cli("originals_import",args);
    assert(imported.sourceComplete&&imported.destinationComplete&&imported.originalFileHashesVerified);
    assert.equal(imported.retirementAllowed,false);assert.equal(imported.networkDeliveryVerified,false);
    const known=before.filter(([p])=>!/(^|\/)\.sequence-\d+\.json$/.test(p));
    assert.equal(known.length,imported.originalFiles);
    for(const [path,b]of known)assert.deepEqual(await readFile(join(destination,path)),Buffer.from(b,"base64"));
    let after=await allWebFiles(destination);
    assert.equal(after.length,known.length+1);
    const stored=JSON.parse(await readFile(imported.receipt,"utf8"));assert.equal(stored.manifestSha256,imported.manifestSha256);
    assert.equal(digest(await readFile(imported.receipt)),imported.receiptSha256);
    const repeated=await cli("originals_import",args);assert.equal(repeated.copiedFiles,0);assert.equal(repeated.reusedFiles,imported.originalFiles);
    assert.deepEqual(await allWebFiles(destination),after);assert.deepEqual(await allWebFiles(directory),before);
    const reopened=new Probe(destination);await reopened.wait("ready");
    const report=(await reopened.request({type:"report",recordingId:r.recordingId,participantId:r.participantId},"report")).report;
    assert(report.complete&&report.coverageVerified);assert.equal(report.segments.length,3);await reopened.close();
    const decoder=await browser.act(`
      const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('import-reopen-'+crypto.randomUUID(),{create:true});
      for(const[p,b]of ${JSON.stringify(after.map(([p,b])=>[p,b]))}){const parts=p.split('/');let parent=root;for(const s of parts.slice(0,-1))parent=await parent.getDirectoryHandle(s,{create:true});const w=await(await parent.getFileHandle(parts.at(-1),{create:true})).createWritable();await w.write(Uint8Array.from(atob(b),c=>c.charCodeAt(0)));await w.close();}
      const {LocalStore}=await import('/src/storage/store.ts'),store=new LocalStore(root),inventory=await store.scan(${JSON.stringify(r.recordingId)},${JSON.stringify(r.participantId)});
      if(!inventory.complete)throw Error(JSON.stringify(inventory.issues));return {complete:inventory.complete,segments:inventory.segments.length};
    `);
    const exports=join(root,label+"-exports");await mkdir(exports);
    const audio=await cli("audio_export",[destination,exports,r.recordingId,r.participantId]);
    const wav=await readFile(join(audio.directory,audio.timeline.outputs[0].file));assert.deepEqual(wav.subarray(56),samples);
    const videoExport=await cli("video_export",[destination,exports,r.recordingId,r.participantId]);
    const mp4=await readFile(join(videoExport.directory,videoExport.timeline.outputs[0].file));
    const decoded=await browser.act(`
      const m=await import('/@fs/'+${JSON.stringify(resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs").replaceAll("\\","/"))});
      const bytes=Uint8Array.from(atob(${JSON.stringify(mp4.toString("base64"))}),c=>c.charCodeAt(0));const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});
      try{const t=await input.getPrimaryVideoTrack();let frames=0;for await(const f of new m.VideoSampleSink(t).samples()){frames++;f.close();}return {frames};}finally{input.dispose();}
    `);assert.equal(decoded.frames,30);assert.deepEqual(await allWebFiles(destination),after);
    const pins=after.map(([path,b,mtimeMs])=>({path,bytes:Buffer.from(b,"base64").length,sha256:digest(Buffer.from(b,"base64")),mtimeMs}));
    const ui = uiEnabled ? await cli("original_import_ui_smoke", [root, directory]) : undefined;
    if (uiEnabled) for (const key of ["passed","fullIdentityAndScopeRendered","repeatPreservedBytesAndMtime","sourceBytesAndMtimePreserved","targetConflictPreserved","previousResultCleared","recoveredAfterConflict","partialRejectedAndPreserved","synchronousUiBusyGuards","defaultSelectionBlank","sourceChangeClearedSelection","actualActorJoined","allArchiveAndProfileOwnersReleased"]) assert.equal(ui[key],true,key);
    cases.push({case:label,source:directory,destination,recording:r,imported,repeated,nativeReopenedComplete:report.complete,webReopened:decoder,ui,
      pcmSampleFrames:48000,pcmPayloadSha256:digest(samples),decodedVideoFrames:decoded.frames,files:pins,sourceUnchanged:true,repeatPreservesBytesAndMtime:true});
  }
  const knownNative=nativeFiles.filter(([p])=>!/(^|\/)\.sequence-\d+\.json$/.test(p));
  if (partialEnabled) for (const [label,directory,r] of [["native-mixed",source,recording],["web-store-mixed",webSource,web.recording]]) {
    cases.push(await partialImportCases({root,label,directory,recording:r,cli,Probe,browser,materialize,samples,partialUiEnabled}));
  }
  const incomplete=join(root,"incomplete-source"),incompleteTarget=join(root,"incomplete-target");
  await materialize(incomplete,knownNative.filter(([p])=>!p.endsWith('/completion.json')));await mkdir(incompleteTarget);
  const incompleteBefore=await allWebFiles(incomplete);await cli("originals_import",[incomplete,incompleteTarget,recording.recordingId,recording.participantId],false);
  assert.deepEqual(await allWebFiles(incomplete),incompleteBefore);assert.deepEqual(await allWebFiles(incompleteTarget),[]);cases.push({case:"partial source refused",sourcePreserved:true});
  const conflict=join(root,"conflict-target"),first=knownNative.find(([p])=>p.endsWith('.wav'));
  const bad=Buffer.from(first[1],"base64");bad[bad.length-1]^=1;await materialize(conflict,[[first[0],bad.toString('base64')]]);
  const conflictBefore=await allWebFiles(conflict);await cli("originals_import",[source,conflict,recording.recordingId,recording.participantId],false);
  assert.deepEqual(await allWebFiles(conflict),conflictBefore);cases.push({case:"existing target conflict preserved before other copies"});
  const outside=join(root,"outside-canary"),redirect=join(root,"redirect-target");await mkdir(outside);await mkdir(redirect);await writeFile(join(outside,"canary"),"unchanged");
  await symlink(outside,join(redirect,"local"),process.platform==='win32'?'junction':'dir');
  await cli("originals_import",[source,redirect,recording.recordingId,recording.participantId],false);
  assert.equal(await readFile(join(outside,"canary"),'utf8'),"unchanged");assert.deepEqual(await readdir(outside),["canary"]);cases.push({case:"redirected target refused",canaryPreserved:true});
  assert.deepEqual(await allWebFiles(source),nativeFiles);assert.deepEqual(browser.failures,[]);
  result={root,browser:browser.version,cases,unhandledOrCsp:browser.failures.length,devicesOpened:false,uiEnabled,partialEnabled,partialUiEnabled,
    scope:"complete raw participant originals and known metadata; Web LocalStore audio plus native-muxed H264 fixture; " + (uiEnabled ? "real Slint callbacks/actor/shared owned file worker; " : "no native Slint import control; ") + (partialEnabled ? "explicit confirmed partial subsets via core/CLI; " : "no partial import; ") + "no network ACK, retirement or OS/device proof"};
} finally {
  const stopped=await Promise.allSettled([browser.stop(),...[...children].map(stop)]);
  for(const s of stopped)if(s.status==='rejected')throw s.reason;
  assert.equal(children.size,0);if(result){result.ownedProcessesRemaining=0;result.browserStopped=true;await writeFile(join(root,"result.json"),JSON.stringify(result,null,2)+'\n');console.log(JSON.stringify(result));}
  else console.log("Failed synthetic import fixtures retained: "+root);
}
