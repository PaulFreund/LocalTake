// One actual native actor + three production Web peers, six reliable links.
// Generated role-specific media, own guarded HWND, fresh profiles, loopback only.
import assert from "node:assert/strict";
import {installNativeReceiveGate,nativeReceiveTransferProof,collectWebSessionExports,repeatWebSessionExport} from "./native-mesh-web-host-files.mjs";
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
const runtime=path.resolve(config.root), caseRoot=path.join(runtime,"four-members");
assert.equal(path.dirname(runtime),work);
assert(path.basename(runtime).startsWith("mesh-web-host-runtime-")&&!fs.existsSync(runtime));
for(const pin of [config.native,config.server,config.snapshot])verifyPin(pin);
const source=loadJson(config.snapshot.path);
for(const pin of [...source.sources,source.env,source.cargoLock])verifyPin(pin);
const runRoot=path.join(work,"mesh-web-host-run-"+randomUUID().replaceAll("-",""));fs.mkdirSync(runRoot);
const children=new Set(), browsers=new Map(), stages=[];
let native, coordinator, vite, error, nativeForced=false, browserCleanupErrors=[];
const started=Date.now();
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
async function startPeer(role,c){
  const profile=path.join(runRoot,"browser-"+role);fs.mkdirSync(profile);const browser=new TestBrowser(profile);browsers.set(role,browser);
  await browser.start();await browser.open(origin);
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
  await prepareOriginal(browser,role);await installWire(browser);
  if(c)await browser.act(`await s.room.join(${JSON.stringify(c)},'Own generated '+${JSON.stringify(role)});`);else await browser.act(`wire.pause=false;await s.room.create('Own Web Original host','Synthetic Web-host four-member Originals');`);
  return browser;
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
    await wait(async()=>{last=await read(browser);return includeMedia?mediaReady(last,active):last.connected&&last.remotes.length===active.length&&last.remotes.every(r=>r.link&&r.control==="open"&&r.files==="open");},label+" actual media "+role);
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
  const args=["source_choices::screen_session_tests::interop_tests::original_tests::mesh_web_host_tests::normal_web_host_four_member_originals_rebuild_transfer_export","--exact","--ignored","--test-threads=1","--nocapture"];
  native=launch(path.resolve(config.native.path),args,base,{...process.env,LOCALTAKE_WEB_HOST_MESH_ROOT:runtime,LOCALTAKE_WEB_HOST_MESH_ENDPOINT:origin},"native");
  save(path.join(runRoot,"intent.json"),{atUtc:new Date().toISOString(),native:config.native,server:config.server,sourceSnapshot:config.snapshot,runtime,endpoint,origin,args,ownProcessIds:{native:native.pid,coordinator:coordinator.pid,vite:vite.pid},noPhysicalSensorsSpeakerDesktopExternalPeers:true});
  await marker('native-ready.json');const host=await startPeer('camera',null);await host.wait('s.room.connected','Production Web host created');ids.camera=await host.read('s.room.credentials.participantId');
  const invite={inviteLink:await host.read('s.invitation()')};save(path.join(caseRoot,'join.json'),{link:invite.inviteLink});nativeId=(await marker('native-connected.json')).participantId;
  await installNativeReceiveGate(host,nativeId);
  const c={};for(const role of ['audio','screen']){c[role]=await credentials(invite,role);await startPeer(role,c[role]);}
  for(const browser of browsers.values())await browser.wait('s.room.connected&&s.room.clock.snapshot().samples>=3&&s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))','Four actual Original probes and clocks');
  const four=await snapshot('four-web-host-recorders-ready',['camera','audio','screen']);save(path.join(caseRoot,'web-ready.json'),ids);const originalReady=await marker('both-ready.json');assert(originalReady.participants.every(p=>p.ready&&p.archiveReady));assert.equal(originalReady.webHost,ids.camera);
  save(path.join(caseRoot,'start.json'),{normalWebHostPrepare:true});await host.act('await s.record();');const take=await marker('recording.json'),id=take.recordingId;recordingExpected=true;
  for(const browser of browsers.values())await browser.wait(`s.recording?.meta.recordingId===${JSON.stringify(id)}&&s.recording.status.state==='recording'`,'Four actual recorders on common take');
  await delay(2200);for(const browser of browsers.values())assert.equal(await browser.read("wire.incoming.concat(wire.outgoing).filter(m=>m.type==='offer').length"),0,'No mutable Original offers while recording');
  const nativePair=[nativeId,ids.camera].sort().join('/');await host.act(`s.mesh.remotes.get(${JSON.stringify(nativeId)}).control.close();`);
  await wait(async()=>{const d=await read(host),r=d.remotes.find(x=>x.id===nativeId);return r?.link&&r.link!==four.pairs[nativePair]&&r.control==='open'&&r.files==='open';},'Native/Web-host recording RTC rebuild');
  const recording=await snapshot('web-host-recording-link-rebuilt',['camera','audio','screen']);for(const[key,value]of Object.entries(four.pairs))assert.equal(recording.pairs[key]===value,key!==nativePair,'Five unaffected recording links');
  for(const browser of browsers.values())assert.equal(await browser.read('s.recording.meta.recordingId'),id);save(path.join(caseRoot,'rebuild-during-recording.json'),{link:recording.pairs[nativePair]});await marker('recording-link-verified.json');await delay(2300);
  save(path.join(caseRoot,'stop.json'),{normalWebHostStop:true});await host.act('await s.record();');await marker('native-saved.json');recordingExpected=false;
  for(const browser of browsers.values())await browser.wait('!s.recording&&!s.pendingStart&&!s.busy','Actual Web recorder finalization',90000);
  const rawRoot=path.join(caseRoot,'native/original/local',id,nativeId),nativeOriginals=treeFiles(rawRoot),nativeWireFiles=nativeOriginals.filter(f=>!path.basename(f.path).startsWith('.sequence-'));
  const own={camera:await ownInventory(host,id,ids.camera)};assert(own.camera.inventory.complete&&own.camera.inventory.tracks.length===1&&own.camera.inventory.tracks[0].kind==='video');
  for(const role of ['audio','screen']){own[role]=await ownInventory(browsers.get(role),id,ids[role]);assert(own[role].inventory.complete&&own[role].inventory.tracks.length===1&&own[role].inventory.tracks[0].kind===role);}
  const partial=[],transfers=[],remaining=new Set(['native','audio','screen']);let previous=recording;
  for(let round=0;round<3;round++){
    let role,who,activeReceives;
    await wait(async()=>{
      const active=await host.read("[...s.transfer.transfers.values()].filter(t=>t.direction==='receive'&&['transferring','paused','verifying'].includes(t.state)).map(t=>({peerId:t.peerId,state:t.state}))");
      assert(active.length<=1,'Production Web receive stays serial');activeReceives=active.length;if(active.length!==1)return false;
      who=active[0].peerId;role=roleFor(who);assert(role,'Known guest source');if(!remaining.has(role))return false;
      return role==='native'?await host.read('wire.nativeHeld'):await browsers.get(role).read('wire.held');
    },'Next serial guest has one real partial commit',60000);
    const receivedPartial=await ownInventory(host,id,who);assert.equal(receivedPartial.inventory.complete,false);assert.equal(receivedPartial.files.filter(f=>f.path.endsWith('.segment.json')).length,1);
    const finalAck=await host.read(`wire.outgoing.filter(m=>m.type==='complete'&&s.transfer.transfers.get(m.id)?.peerId===${JSON.stringify(who)}).length`);assert.equal(finalAck,0);
    const part={round,role,participantId:who,files:receivedPartial.files,partialCommitFiles:1,finalAck:0,activeReceives};partial.push(part);save(path.join(caseRoot,'partial-'+round+'-observed.json'),part);await marker('native-partial-'+round+'-seen.json');
    const pair=[ids.camera,who].sort().join('/');
    if(role==='native')await host.act(`wire.nativePause=false;s.mesh.remotes.get(${JSON.stringify(nativeId)}).control.close();`);else await browsers.get(role).act(`wire.pause=false;s.mesh.remotes.get(${JSON.stringify(ids.camera)}).control.close();`);
    await wait(async()=>{const d=await read(host),r=d.remotes.find(x=>x.id===who);return r?.link&&r.link!==previous.pairs[pair]&&r.control==='open'&&r.files==='open';},'Web-host partial transfer RTC rebuild '+role);
    const next=await snapshot('web-host-transfer-'+role+'-rebuilt',['camera','audio','screen'],false);for(const[key,value]of Object.entries(previous.pairs))assert.equal(next.pairs[key]===value,key!==pair,'Five unaffected partial-transfer links');
    save(path.join(caseRoot,'transfer-'+role+'-rebuilt.json'),{link:next.pairs[pair]});await marker('native-transfer-'+role+'-verified.json');
    remaining.delete(role);previous=next;assert.deepEqual(treeFiles(rawRoot),nativeOriginals);
  }
  // An interrupted source re-enters the production serial queue behind other offers.
  // Observe and release all three first partials before waiting for final ACKs.
  for(const{role,participantId:who}of partial){
    await host.wait(`[...s.transfer.transfers.values()].some(t=>t.recording.recordingId===${JSON.stringify(id)}&&t.peerId===${JSON.stringify(who)}&&t.direction==='receive'&&t.state==='done')`,'Web host actual final durable receive ACK',90000);
    if(role!=='native')await browsers.get(role).wait(`s.sync.items.some(i=>i.inventory.recording.recordingId===${JSON.stringify(id)}&&i.state==='done')&&s.library.some(i=>i.recording.recordingId===${JSON.stringify(id)}&&i.transferredTo===${JSON.stringify(ids.camera)})`,'Actual Web guest persisted receipt and retained catalog',25000);
    const t=role==='native'?await nativeReceiveTransferProof(host,id,nativeId):await transferProof(browsers.get(role),id,ids.camera);assert.equal(t.finalAck,1);assert(t.get>0&&t.reusedFiles>0);if(role!=='native')assert(t.receipt);
    const received=await ownInventory(host,id,who),expected=role==='native'?nativeWireFiles:own[role].files;assert(received.inventory.complete);assert.deepEqual(received.files,expected);assert.deepEqual(treeFiles(rawRoot),nativeOriginals);assert.deepEqual((await ownInventory(host,id,ids.camera)).files,own.camera.files);
    transfers.push({...t,role,participantId:who,receivedBytesMatch:true});
  }
  save(path.join(caseRoot,'partial-observed.json'),{participants:partial,serialWebReceive:true});

  save(path.join(caseRoot,'transfer-finished.json'),{participants:transfers,nativeOriginalBytesExact:true});const proof=await marker('proof.json');assert(proof.actualActorMediaAndTargetJoinedBeforeProof&&proof.archiveReopenedOnlyAfterActorShutdown&&proof.nativePersistedTargetReceipt.complete&&proof.nativeOriginalBytesRetainedAfterAllAck);
  await host.wait(`!s.mesh.remotes.has(${JSON.stringify(nativeId)})`,'Native guest actual room close before Web host export');await host.act(`await s.scan();await wire.exportAll({recordingId:${JSON.stringify(id)}});`);
  const first=await collectWebSessionExports(host,id,nativeId,ids),decoded=await decodeExport(host,first.files);assert.equal(decoded.length,6);const repeat=await repeatWebSessionExport(host,id);assert.equal(repeat.mediaWriteAttempts,0);const second=await collectWebSessionExports(host,id,nativeId,ids);
  const mediaPins=value=>value.files.map(f=>({participant:f.participant,trackId:f.track.trackId,bytes:f.bytes,sha256:f.sha256})).sort((a,b)=>(a.participant+a.trackId).localeCompare(b.participant+b.trackId));assert.deepEqual(mediaPins(first),mediaPins(second));assert.deepEqual(treeFiles(rawRoot),nativeOriginals);
  save(path.join(caseRoot,'web-finished.json'),{browserVersions:Object.fromEntries([...browsers].map(([r,b])=>[r,b.version])),stages,participants:{native:nativeId,...ids},hostId:ids.camera,transfers,partials:partial,serialWebReceive:true,nativeOriginals,own,exported:{catalogs:first.catalogs,session:first.session,decoded,mediaPins:mediaPins(first),repeatMediaPins:mediaPins(second),repeatMediaWriteAttempts:repeat.mediaWriteAttempts},allFourRecordersActuallyPrepared:true,actualProductionWebHost:true,allSixPairsVerified:true,recordingLinkLossPreservesSameTake:true,threePartialTransfersRebuiltAndAcknowledged:true,nativeSourceBytesRetained:true,hostOwnSourceBytesRetainedBeforeExport:true,repeatExportByteExactWithoutMediaWrites:true,noForcedNativeTermination:true,unhandledOrCsp:[...browsers.values()].reduce((n,b)=>n+b.failures.length,0)});
  for(const browser of browsers.values())assert.deepEqual(browser.failures,[]);assert.equal((await native.done).code,0);

}catch(e){error=String(e);if(fs.existsSync(runtime))fs.writeFileSync(path.join(runtime,"abort.txt"),error+"\n",{flag:"wx"});
  for(const[role,browser]of browsers)try{save(path.join(runRoot,"failure-"+role+".json"),{state:await read(browser,true),transfers:await browser.read("[...s.transfer.transfers.values()].map(t=>({id:t.id,peerId:t.peerId,direction:t.direction,state:t.state,index:t.index,files:t.files.length,error:t.error}))")});}catch{}
}finally{
  for(const[role,browser]of browsers)try{await browser.stop();}catch(e){browserCleanupErrors.push({role,error:String(e)});}
  if(native&&native.exitCode===null&&native.signalCode===null){await Promise.race([native.done,delay(40000)]);if(native.exitCode===null&&native.signalCode===null){nativeForced=true;await stop(native);}}
  const coordinatorExit=await stop(coordinator),viteExit=await stop(vite);
  save(path.join(runRoot,"result.json"),{atUtc:new Date().toISOString(),elapsedMs:Date.now()-started,runtime:config.root,stages,error:error??null,nativeExit:native?await native.done:null,nativeForced,coordinatorExit,viteExit,remainingOwnedChildren:children.size,browserCleanupErrors,browserProcessIds:Object.fromEntries([...browsers].map(([r,b])=>[r,{pid:b.child?.pid,exitCode:b.child?.exitCode,signalCode:b.child?.signalCode}])),allSelectedCasesPassed:!error&&stages.length===5&&!nativeForced&&children.size===0&&browserCleanupErrors.length===0,noAttachments:true});
  console.log(JSON.stringify({runRoot:path.relative(base,runRoot).replaceAll("\\","/"),runtime:config.root,error:error??null,stages:stages.length,nativeForced,remainingOwnedChildren:children.size}));
}
if(error||nativeForced||browserCleanupErrors.length)process.exitCode=1;
