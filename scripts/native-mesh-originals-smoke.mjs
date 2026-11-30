// One actual native actor + three production Web peers, six reliable links.
// Generated role-specific media, own guarded HWND, fresh profiles, loopback only.
import assert from "node:assert/strict";
import {prepareOriginal,ownInventory,transferProof,verifyExport,decodeExport,installWire,treeFiles} from "./native-mesh-originals-web.mjs";
import fs from "node:fs";
import path from "node:path";
import net from "node:net";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHmac, randomUUID } from "node:crypto";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";
import { filePin, loadJson, saveJson as save, verifyPin } from "./native-folder-files.mjs";

assert.equal(process.platform, "win32");
const config = loadJson(process.argv[2]), base=process.cwd(), work=path.resolve("work");
const postRebuildRecordingMs=config.postRebuildRecordingMs??2300;
assert(Number.isInteger(postRebuildRecordingMs)&&postRebuildRecordingMs>=2300&&postRebuildRecordingMs<=30000,"Bounded post-rebuild recording observation");
const recordingObservations=[];
const runtime=path.resolve(config.root), caseRoot=path.join(runtime,"four-members");
assert.equal(path.dirname(runtime),work);
assert(path.basename(runtime).startsWith("mesh-originals-runtime-")&&!fs.existsSync(runtime));
for(const pin of [config.native,config.server,config.snapshot])verifyPin(pin);
const source=loadJson(config.snapshot.path);
for(const pin of [...source.sources,source.env,source.cargoLock])verifyPin(pin);
const runRoot=path.join(work,"mesh-originals-run-"+randomUUID().replaceAll("-",""));fs.mkdirSync(runRoot);
console.log(JSON.stringify({phase:"bootstrap",runRoot:path.relative(base,runRoot).replaceAll("\\","/"),runtime:config.root}));
const children=new Set(), browsers=new Map(), stages=[];
let native, coordinator, vite, error, nativeForced=false, browserCleanupErrors=[];
const started=Date.now();
const bootstrapStarted=performance.now(),bootstrap=[];
function traceBootstrap(phase,role=null,detail={}){
  const row={phase,role,atUtc:new Date().toISOString(),elapsedMs:performance.now()-bootstrapStarted,...detail};
  bootstrap.push(row);save(path.join(runRoot,"bootstrap-"+String(bootstrap.length).padStart(2,"0")+".json"),row);
}
function launch(file,args,cwd,env,name){
  const out=fs.openSync(path.join(runRoot,name+"-stdout.log"),"wx"),err=fs.openSync(path.join(runRoot,name+"-stderr.log"),"wx");
  const child=spawn(file,args,{cwd,env,windowsHide:true,stdio:["ignore",out,err]});children.add(child);
  child.done=new Promise(resolve=>{child.once("close",(code,signal)=>{children.delete(child);fs.closeSync(out);fs.closeSync(err);resolve({code,signal});});child.once("error",e=>child.failure=String(e));});return child;
}
async function stop(child){if(child&&child.exitCode===null&&child.signalCode===null)child.kill();return child?.done;}
async function port(){const server=net.createServer();server.listen(0,"127.0.0.1");await once(server,"listening");const p=server.address().port;await new Promise((yes,no)=>server.close(e=>e?no(e):yes()));return p;}
async function wait(predicate,label,ms=45000){const end=Date.now()+ms;while(Date.now()<end){if(await predicate())return;if(native?.exitCode!==null&&native?.exitCode!==undefined)throw Error(label+": native exited "+native.exitCode);await delay(75);}throw Error(label);}
async function marker(name){let result;await wait(()=>{try{result=loadJson(path.join(caseRoot,name));return true;}catch{return false;}},"Native marker: "+name,70000);return result;}
async function ready(url,child){await wait(async()=>{assert.equal(child.exitCode,null,"Owned service exited");if(child.failure)throw Error(child.failure);try{return(await fetch(url,{signal:AbortSignal.timeout(1000)})).ok;}catch{return false;}},"Own loopback service readiness");}
const backend=await port(),frontend=await port(),endpoint="http://127.0.0.1:"+backend,origin="http://127.0.0.1:"+frontend;
const secret=randomUUID()+randomUUID();
const ids={camera:"00000000-0000-4000-8000-000000000001",audio:"ffffffff-ffff-4fff-bfff-fffffffffff1",screen:"ffffffff-ffff-4fff-bfff-fffffffffff2"};
let nativeId,recordingExpected=false;
const roleFor=id=>id===nativeId?"native":Object.keys(ids).find(k=>ids[k]===id);
const expects=role=>({camera:role==="native"||role==="camera",audio:role==="native"||role==="audio",screen:role==="native"||role==="screen"});
async function credentials(invite,role){
  const response=await fetch(endpoint+"/api/rooms/join",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({name:"Own generated "+role,inviteToken:new URLSearchParams(new URL(invite.inviteLink).hash.slice(1)).get("invite")})});
  assert(response.ok);const c=await response.json();c.participantId=ids[role];
  // Only the fresh signing secret belonging to this isolated coordinator.
  const claims=JSON.parse(Buffer.from(c.token.split(".")[0],"base64url"));claims.participantId=c.participantId;
  const payload=Buffer.from(JSON.stringify(claims)).toString("base64url");c.token=payload+"."+createHmac("sha256",secret).update(payload).digest("base64url");return c;
}
async function preparePeer(role){
  traceBootstrap("browser-start",role);
  const profile=path.join(runRoot,"browser-"+role);fs.mkdirSync(profile);const browser=new TestBrowser(profile);browsers.set(role,browser);
  await browser.start();traceBootstrap("browser-started",role,{version:browser.version,pid:browser.child.pid});
  await browser.open(origin);traceBootstrap("page-opened",role);
  await browser.act(`for(const source of [...s.capture.sources])s.capture.remove(source.id);
    if(${JSON.stringify(role)}==='audio'){
      const context=await s.capture.audioContext(),osc=context.createOscillator(),gain=context.createGain(),destination=context.createMediaStreamDestination();
      osc.frequency.value=660;gain.gain.value=.05;osc.connect(gain);gain.connect(destination);osc.start();const track=destination.stream.getAudioTracks()[0];
      await s.capture.register({id:crypto.randomUUID(),label:'Own generated audio only',kind:'audio',track,stream:destination.stream,settings:track.getSettings(),synthetic:true,cleanup:()=>{osc.stop();gain.disconnect();}});
    }else{
      const kind=${JSON.stringify(role)}==='camera'?'video':'screen',canvas=document.createElement('canvas');canvas.width=320;canvas.height=180;const ctx=canvas.getContext('2d');let n=0;
      const draw=()=>{ctx.fillStyle=kind==='video'?'#bb3377':'#229944';ctx.fillRect(0,0,320,180);ctx.fillStyle=n++%2?'#ffffff':'#111111';ctx.fillRect(0,0,24,24);};draw();const timer=setInterval(draw,100),stream=canvas.captureStream(10),track=stream.getVideoTracks()[0];
      await s.capture.register({id:crypto.randomUUID(),label:'Own generated '+kind+' only',kind,stream,track,settings:track.getSettings(),synthetic:true,cleanup:()=>clearInterval(timer)});
    }
    globalThis.meshRoleVideos=new Map();`);
  traceBootstrap("synthetic-source-registered",role);
  await prepareOriginal(browser,role);await installWire(browser);
  const state=await browser.read("({connected:s.room.connected,probePassed:s.probePassed,armed:s.armed,probing:s.probing,compatible:s.mesh.compatibleScreen,sourceRoles:s.capture.sources.map(x=>x.kind)})");
  assert(!state.connected&&state.probePassed&&state.armed&&!state.probing&&state.compatible,"Original source ready before native room starts");
  assert.deepEqual(state.sourceRoles,[role==="camera"?"video":role]);
  traceBootstrap("peer-prepared",role,{state});
  return browser;
}
async function joinPeer(role,c){
  const browser=browsers.get(role);assert(browser,"Prepared peer missing");
  await browser.act(`await s.room.join(${JSON.stringify(c)},'Own generated '+${JSON.stringify(role)});`);
  traceBootstrap("peer-joined",role);
}
async function read(browser,pixels=false){
  return browser.act(`const remotes=[];for(const[id,r]of s.mesh.remotes){const stats=await r.pc.getStats(),slots=r.pc.getTransceivers().map(t=>({kind:t.receiver.track.kind,mid:t.mid,track:t.receiver.track.id,direction:t.currentDirection})),pixel={};
    const inbound=[...stats.values()].filter(x=>x.type==='inbound-rtp').map(x=>({kind:x.kind,mid:x.mid,frames:x.framesDecoded??0,width:x.frameWidth,height:x.frameHeight,samples:x.totalSamplesReceived??0,energy:x.totalAudioEnergy??0,packets:x.packetsReceived??0,codec:stats.get(x.codecId)?.mimeType}));
    if(${pixels})for(const[role,stream,index]of[['camera',r.stream,1],['screen',r.screen,2]]){
      if(!(inbound.find(x=>x.mid===slots[index]?.mid)?.frames>=5))continue;const key=id+role;let v=meshRoleVideos.get(key);if(!v){v=document.createElement('video');v.muted=true;v.playsInline=true;document.body.append(v);meshRoleVideos.set(key,v);}if(v.srcObject!==stream){v.srcObject=stream;await v.play();}
      if(v.readyState>=2){const canvas=document.createElement('canvas');canvas.width=64;canvas.height=36;const ctx=canvas.getContext('2d');ctx.drawImage(v,0,0,64,36);pixel[role]={width:v.videoWidth,height:v.videoHeight,tracks:stream.getVideoTracks().map(t=>t.id),rgba:[...ctx.getImageData(16,9,1,1).data]};}
    }
    remotes.push({id,link:r.linkId,control:r.control?.readyState,files:r.files?.readyState,slots,inbound,pixel});}
    return{participantId:s.room.credentials?.participantId,connected:s.room.connected,compatible:s.mesh.compatibleScreen,remotes,sourceRoles:s.capture.sources.map(x=>x.kind),recording:!!s.recording};`);
}
const video=(r,index)=>r.inbound.find(x=>x.mid===r.slots[index]?.mid)?.frames??0;
const audio=r=>r.inbound.find(x=>x.kind==="audio")??{samples:0,energy:0,packets:0};
function mediaReady(state,active){
  if(!state?.connected||!state.compatible||state.remotes.length!==active.length)return false;
  return active.every(id=>{const r=state.remotes.find(x=>x.id===id),e=expects(roleFor(id));return r?.link&&r.control==="open"&&r.files==="open"&&r.slots.length===3&&(!e.camera||video(r,1)>=5)&&(!e.screen||video(r,2)>=5)&&(!e.audio||(audio(r).samples>4800&&audio(r).energy>0));});
}
function assertRoles(state,role){
  assert.equal(state.recording,recordingExpected);assert.deepEqual(state.sourceRoles,[role==="camera"?"video":role]);
  for(const r of state.remotes){const sourceRole=roleFor(r.id),e=expects(sourceRole);assert(sourceRole);assert.deepEqual(r.slots.map(x=>x.kind),["audio","video","video"]);
    assert.equal(r.control,"open");assert.equal(r.files,"open");
    for(const[index,name]of[[1,"camera"],[2,"screen"]]){
      if(!e[name]){assert.equal(video(r,index),0,sourceRole+" must not send "+name);continue;}
      const row=r.inbound.find(x=>x.mid===r.slots[index].mid),p=r.pixel[name];
      assert(sourceRole==="native"?row.codec.toLowerCase()==="video/h264":["video/h264","video/vp8"].includes(row.codec.toLowerCase()),"Actual negotiated supported Web codec");
      assert(p?.tracks.includes(r.slots[index].track),sourceRole+" decoded "+name+" pixel");
      if(sourceRole==="native"&&name==="screen")assert(p.rgba[0]>170&&p.rgba[1]<90&&p.rgba[2]<90,"Own native HWND red quadrant");
      else{const expected=sourceRole==="native"?[155,155,155]:sourceRole==="camera"?[187,51,119]:[34,153,68];assert(p.rgba.slice(0,3).every((x,i)=>Math.abs(x-expected[i])<40),JSON.stringify({sourceRole,name,pixel:p.rgba}));}
    }
    if(e.audio){assert.equal(audio(r).codec.toLowerCase(),"audio/opus");assert(audio(r).energy>0);}else{assert.equal(audio(r).packets,0,sourceRole+" must not send audio");assert.equal(audio(r).energy,0);}
  }
}
async function snapshot(label,activeRoles,includeMedia=true){
  const states={};
  for(const role of activeRoles){const browser=browsers.get(role),active=[nativeId,...activeRoles.filter(x=>x!==role).map(x=>ids[x])];let last;
    const observationStarted=Date.now();let observationBucket=-1;
    await wait(async()=>{last=await read(browser);const ready=includeMedia?mediaReady(last,active):last.connected&&last.remotes.length===active.length&&last.remotes.every(r=>r.link&&r.control==="open"&&r.files==="open");
      const bucket=Math.floor((Date.now()-observationStarted)/15000);if(!ready&&bucket!==observationBucket){observationBucket=bucket;save(path.join(runRoot,label+"-"+role+"-waiting-"+bucket+".json"),{elapsedMs:Date.now()-observationStarted,state:last});}return ready;
    },label+" actual media "+role);
    await wait(async()=>{last=await read(browser,true);return !includeMedia||last.remotes.every(r=>{const e=expects(roleFor(r.id));return(!e.camera||r.pixel.camera)&&(!e.screen||r.pixel.screen);});},label+" decoded pixels "+role);
    if(includeMedia)assertRoles(last,role);else assert.equal(last.recording,recordingExpected);assert.deepEqual(browser.failures,[]);states[role]=last;
  }
  const pairs={};for(const[role,state]of Object.entries(states))for(const r of state.remotes){const key=[ids[role],r.id].sort().join("/");if(pairs[key])assert.equal(pairs[key],r.link,"Both actual endpoints use same reliable link");else pairs[key]=r.link;}
  assert.equal(Object.keys(pairs).length,activeRoles.length*(activeRoles.length+1)/2);
  const value={label,participantCount:activeRoles.length+1,reliableLinks:Object.keys(pairs).length,pairs,states};
  save(path.join(runRoot,label+".json"),value);stages.push({label,proof:filePin(path.join(runRoot,label+".json"))});return value;
}
function retained(before,after,except=[]){for(const[key,value]of Object.entries(before.pairs))if(!except.some(id=>key.split("/").includes(id))){assert.equal(after.pairs[key],value,"Unaffected peer pair survives");}}
try{
  const serverRoot=path.join(runRoot,"coordinator");fs.mkdirSync(serverRoot);fs.writeFileSync(path.join(serverRoot,".env"),"",{flag:"wx"});
  coordinator=launch(path.resolve(config.server.path),[],serverRoot,{...process.env,HOST:"127.0.0.1",PORT:String(backend),PUBLIC_ORIGIN:origin,NODE_ENV:"development",ROOM_SIGNING_SECRET:secret,TURN_ENABLED:"false",TURN_URLS:"",TURN_SHARED_SECRET:"",ICE_TRANSPORT_POLICY:"all",TELEMETRY_DIR:"",CLIENT_DIR:path.join(serverRoot,"empty"),MAX_PARTICIPANTS:"4"},"coordinator");
  await ready(endpoint+"/healthz",coordinator);
  vite=launch(process.execPath,["node_modules/vite/bin/vite.js","--config","apps/client/vite.config.ts","--host","127.0.0.1","--port",String(frontend)],base,{...process.env,PORT:String(backend),CLIENT_PORT:String(frontend),NODE_ENV:"development"},"vite");await ready(origin,vite);
  // Cold browser startup and source probes must finish before the native room's
  // unchanged 70-second Web marker deadline starts.
  for(const role of ["camera","audio","screen"])await preparePeer(role);
  traceBootstrap("all-peers-prepared");
  const args=["source_choices::screen_session_tests::interop_tests::original_tests::mesh_originals_tests::normal_four_member_originals_rebuild_partial_transfer_and_export","--exact","--ignored","--test-threads=1","--nocapture"];
  traceBootstrap("native-start");
  native=launch(path.resolve(config.native.path),args,base,{...process.env,LOCALTAKE_MESH_ORIGINALS_ROOT:runtime,LOCALTAKE_MESH_ORIGINALS_ENDPOINT:origin},"native");
  traceBootstrap("native-started",null,{pid:native.pid});
  save(path.join(runRoot,"intent.json"),{atUtc:new Date().toISOString(),native:config.native,server:config.server,sourceSnapshot:config.snapshot,runtime,endpoint,origin,args,postRebuildRecordingMs,ownProcessIds:{native:native.pid,coordinator:coordinator.pid,vite:vite.pid},noPhysicalSensorsSpeakerDesktopExternalPeers:true});
  const invite=await marker("invite.json");traceBootstrap("native-invite-received");nativeId=invite.nativeId;assert(ids.camera<nativeId&&nativeId<ids.audio&&nativeId<ids.screen);
  const c={};for(const role of ["camera","audio","screen"])c[role]=await credentials(invite,role);
  for(const role of ["camera","audio","screen"])await joinPeer(role,c[role]);
  for(const browser of browsers.values())await browser.wait("s.room.connected&&s.room.clock.snapshot().samples>=3&&s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))","Actual original source probe and clock");
  traceBootstrap("all-peer-clocks-ready");
  const four=await snapshot("four-original-recorders-ready",["camera","audio","screen"]);
  traceBootstrap("all-peer-media-ready");
  save(path.join(caseRoot,"web-ready.json"),ids);const originalReady=await marker("both-ready.json");assert.equal(originalReady.participants.length,4);assert(originalReady.participants.every(p=>p.ready&&p.archiveReady));
  save(path.join(caseRoot,"start.json"),{normalHostPrepare:true});const take=await marker("recording.json"),id=take.recordingId;recordingExpected=true;
  for(const browser of browsers.values())await browser.wait(`s.recording?.meta.recordingId===${JSON.stringify(id)}&&s.recording.status.state==='recording'`,"Four participants actually record same take");
  await delay(2200);
  for(const browser of browsers.values())assert.equal(await browser.read("wire.incoming.concat(wire.outgoing).filter(m=>m.type==='offer').length"),0,"No mutable Original offers while recording");
  const cameraPair=[nativeId,ids.camera].sort().join("/");await browsers.get("camera").act(`s.mesh.remotes.get(${JSON.stringify(nativeId)}).control.close();`);
  await wait(async()=>{const d=await read(browsers.get("camera")),r=d.remotes.find(x=>x.id===nativeId);return r?.link&&r.link!==four.pairs[cameraPair]&&r.control==='open'&&r.files==='open';},"Recording selected RTC rebuild");
  const recording=await snapshot("recording-link-rebuilt",["camera","audio","screen"]);
  for(const[key,value]of Object.entries(four.pairs))assert.equal(recording.pairs[key]===value,key!==cameraPair,"Five other links retained during recording");
  for(const browser of browsers.values())assert.equal(await browser.read("s.recording.meta.recordingId"),id);
  save(path.join(caseRoot,"rebuild-during-recording.json"),{link:recording.pairs[cameraPair]});await marker("recording-link-verified.json");
  const recordingObservationStarted=Date.now();
  if(postRebuildRecordingMs===2300)await delay(postRebuildRecordingMs);
  else{
    while(Date.now()-recordingObservationStarted<postRebuildRecordingMs){
      await delay(Math.min(5000,postRebuildRecordingMs-(Date.now()-recordingObservationStarted)));
      const current=await snapshot("recording-progress-"+(recordingObservations.length+1),["camera","audio","screen"]);
      assert.deepEqual(current.pairs,recording.pairs,"All six links retained during prolonged recording");
      const progress=[];
      for(const[role,browser]of browsers){assert.equal(await browser.read("s.recording.meta.recordingId"),id,"Prolonged recording retains same take");
        for(const remote of current.states[role].remotes){const before=recording.states[role].remotes.find(r=>r.id===remote.id),expected=expects(roleFor(remote.id));
          for(const[index,kind]of[[1,"camera"],[2,"screen"]])if(expected[kind]){const from=video(before,index),to=video(remote,index);assert(to>from,"Actual decoded video progresses during prolonged recording");progress.push({receiver:role,sender:roleFor(remote.id),kind,from,to});}
          if(expected.audio){const from=audio(before).samples,to=audio(remote).samples;assert(to>from,"Actual decoded audio progresses during prolonged recording");progress.push({receiver:role,sender:roleFor(remote.id),kind:"audio",from,to});}
        }
      }
      const observation={elapsedMs:Date.now()-recordingObservationStarted,stage:current.label,recordingId:id,allSixLinksRetained:true,progress};
      save(path.join(runRoot,current.label+"-progress.json"),observation);recordingObservations.push(observation);
    }
  }
  save(path.join(caseRoot,"stop.json"),{normalHostStop:true});await marker("native-saved.json");recordingExpected=false;
  const own={},partial=[],rawRoot=path.join(caseRoot,"native/original/local",id);
  for(const[role,browser]of browsers){await browser.wait("!s.recording&&!s.pendingStart&&!s.busy&&wire.held","One actual committed segment and next held",90000);own[role]=await ownInventory(browser,id,ids[role]);assert(own[role].inventory.complete);assert.equal(own[role].inventory.tracks.length,1);assert.equal(own[role].inventory.tracks[0].kind,role==='camera'?'video':role);
    const files=treeFiles(path.join(rawRoot,ids[role]));assert.equal(files.filter(f=>f.path.endsWith('.segment.json')).length,1);const ack=await browser.read("wire.incoming.concat(wire.outgoing).filter(m=>m.type==='complete').length");assert.equal(ack,0);partial.push({role,participantId:ids[role],files,partialCommitFiles:1,finalAck:0});}
  const nativeOriginals=treeFiles(path.join(rawRoot,nativeId));save(path.join(caseRoot,"partial-observed.json"),{participants:partial});await marker("native-partial-seen.json");
  let previous=recording;const transfers=[];
  for(const role of ["camera","audio","screen"]){const browser=browsers.get(role),pair=[nativeId,ids[role]].sort().join('/');
    await browser.act(`s.mesh.remotes.get(${JSON.stringify(nativeId)}).control.close();wire.pause=false;`);
    await wait(async()=>{const d=await read(browser),r=d.remotes.find(x=>x.id===nativeId);return r?.link&&r.link!==previous.pairs[pair]&&r.control==='open'&&r.files==='open';},"Partial transfer selected RTC rebuild "+role);
    const next=await snapshot("transfer-"+role+"-link-rebuilt",["camera","audio","screen"],false);for(const[key,value]of Object.entries(previous.pairs))assert.equal(next.pairs[key]===value,key!==pair,"Five other links retained during partial transfer");
    save(path.join(caseRoot,'transfer-'+role+'-rebuilt.json'),{link:next.pairs[pair]});await marker('native-transfer-'+role+'-verified.json');
    await browser.wait("s.sync.items.some(i=>i.state==='done')","Final durable Original ACK after partial RTC rebuild",90000);
    const t=await transferProof(browser,id,nativeId);assert.equal(t.finalAck,1);assert(t.receipt&&t.get>0&&t.reusedFiles>0);const actual=treeFiles(path.join(rawRoot,ids[role]));assert.deepEqual(actual,own[role].files);assert.deepEqual(treeFiles(path.join(rawRoot,nativeId)),nativeOriginals);
    transfers.push({...t,role,participantId:ids[role],receivedBytesMatch:true});previous=next;
    for(const waiting of ["camera","audio","screen"].slice(transfers.length)){assert.deepEqual(treeFiles(path.join(rawRoot,ids[waiting])),partial.find(p=>p.role===waiting).files,"Other partial source bytes remain stable while held");}
  }
  save(path.join(caseRoot,"transfer-finished.json"),{participants:transfers,nativeOriginalBytesExact:true});const proof=await marker("proof.json");assert(proof.actualActorMediaAndTargetJoinedBeforeProof&&proof.archiveReopenedOnlyAfterActorShutdown&&proof.nativeExportRepeatBytesUnchanged);
  const checked=verifyExport(proof.nativeExportDirectory,nativeId,ids,caseRoot),decoded=await decodeExport(browsers.get('camera'),checked.exports);assert.equal(decoded.length,6);
  save(path.join(caseRoot,"web-finished.json"),{browserVersions:Object.fromEntries([...browsers].map(([r,b])=>[r,b.version])),bootstrap,stages,postRebuildRecordingMs,recordingObservations,participants:{native:nativeId,...ids},transfers,own,exportManifest:checked.manifest,decoded,allFourRecordersActuallyPrepared:true,allSixPairsVerified:true,recordingLinkLossPreservesSameTake:true,threePartialTransfersRebuiltAndAcknowledged:true,nativeSourceBytesUnchanged:true,repeatExportByteExact:true,noForcedNativeTermination:true,unhandledOrCsp:[...browsers.values()].reduce((n,b)=>n+b.failures.length,0)});
  for(const browser of browsers.values()){assert.deepEqual(browser.failures,[]);await browser.wait(`!s.mesh.remotes.has(${JSON.stringify(nativeId)})`,"Native Original host retired");}
  assert.equal((await native.done).code,0);

}catch(e){error=String(e);if(fs.existsSync(runtime))fs.writeFileSync(path.join(runtime,"abort.txt"),error+"\n",{flag:"wx"});
  for(const[role,browser]of browsers)try{save(path.join(runRoot,"failure-"+role+".json"),await read(browser,true));}catch{}
}finally{
  for(const[role,browser]of browsers)try{await browser.stop();}catch(e){browserCleanupErrors.push({role,error:String(e)});try{await browser.stop(true);}catch(cleanupError){browserCleanupErrors.push({role,forcedCleanupError:String(cleanupError)});}}
  if(native&&native.exitCode===null&&native.signalCode===null){await Promise.race([native.done,delay(40000)]);if(native.exitCode===null&&native.signalCode===null){nativeForced=true;await stop(native);}}
  const coordinatorExit=await stop(coordinator),viteExit=await stop(vite);
  save(path.join(runRoot,"result.json"),{atUtc:new Date().toISOString(),elapsedMs:Date.now()-started,runtime:config.root,bootstrap,stages,postRebuildRecordingMs,recordingObservations,error:error??null,nativeExit:native?await native.done:null,nativeForced,coordinatorExit,viteExit,remainingOwnedChildren:children.size,browserCleanupErrors,browserProcessIds:Object.fromEntries([...browsers].map(([r,b])=>[r,{pid:b.child?.pid,exitCode:b.child?.exitCode,signalCode:b.child?.signalCode}])),allSelectedCasesPassed:!error&&stages.length===5+recordingObservations.length&&!nativeForced&&children.size===0&&browserCleanupErrors.length===0,noAttachments:true});
  console.log(JSON.stringify({runRoot:path.relative(base,runRoot).replaceAll("\\","/"),runtime:config.root,error:error??null,stages:stages.length,nativeForced,remainingOwnedChildren:children.size}));
}
if(error||nativeForced||browserCleanupErrors.length)process.exitCode=1;
