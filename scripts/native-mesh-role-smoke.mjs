// One actual native actor + three production Web peers, six reliable links.
// Generated role-specific media, own guarded HWND, fresh profiles, loopback only.
import assert from "node:assert/strict";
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
assert(path.basename(runtime).startsWith("mesh-roles-runtime-")&&!fs.existsSync(runtime));
for(const pin of [config.native,config.server,config.snapshot])verifyPin(pin);
const source=loadJson(config.snapshot.path);
for(const pin of [...source.sources,source.env,source.cargoLock])verifyPin(pin);
const runRoot=path.join(work,"mesh-roles-run-"+randomUUID().replaceAll("-",""));fs.mkdirSync(runRoot);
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
let nativeId;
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
    globalThis.meshRoleVideos=new Map();await s.room.join(${JSON.stringify(c)},'Own generated '+${JSON.stringify(role)});`);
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
  assert.equal(state.recording,false);assert.deepEqual(state.sourceRoles,[role==="camera"?"video":role]);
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
async function snapshot(label,activeRoles){
  const states={};
  for(const role of activeRoles){const browser=browsers.get(role),active=[nativeId,...activeRoles.filter(x=>x!==role).map(x=>ids[x])];let last;
    await wait(async()=>{last=await read(browser);return mediaReady(last,active);},label+" actual media "+role);
    await wait(async()=>{last=await read(browser,true);return last.remotes.every(r=>{const e=expects(roleFor(r.id));return(!e.camera||r.pixel.camera)&&(!e.screen||r.pixel.screen);});},label+" decoded pixels "+role);
    assertRoles(last,role);assert.deepEqual(browser.failures,[]);states[role]=last;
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
  const args=["source_choices::screen_session_tests::interop_tests::mesh_roles_tests::normal_native_and_three_web_peers_isolate_roles_rebuild_and_rejoin","--exact","--ignored","--test-threads=1","--nocapture"];
  native=launch(path.resolve(config.native.path),args,base,{...process.env,LOCALTAKE_MESH_ROLES_ROOT:runtime,LOCALTAKE_MESH_ROLES_ENDPOINT:origin},"native");
  save(path.join(runRoot,"intent.json"),{atUtc:new Date().toISOString(),native:config.native,server:config.server,sourceSnapshot:config.snapshot,runtime,endpoint,origin,args,ownProcessIds:{native:native.pid,coordinator:coordinator.pid,vite:vite.pid},noPhysicalSensorsSpeakerDesktopExternalPeers:true});
  const invite=await marker("invite.json");nativeId=invite.nativeId;assert(ids.camera<nativeId&&nativeId<ids.audio&&nativeId<ids.screen);
  const c={};for(const role of ["camera","audio","screen"])c[role]=await credentials(invite,role);
  for(const role of ["camera","audio"])await startPeer(role,c[role]);
  const three=await snapshot("three-participants",["camera","audio"]);save(path.join(caseRoot,"web-three-ready.json"),ids);await marker("native-three.json");
  await startPeer("screen",c.screen);const four=await snapshot("four-participants",["camera","audio","screen"]);retained(three,four);
  save(path.join(caseRoot,"web-four-ready.json"),{pairs:four.pairs});await marker("native-four.json");
  const failedPair=[nativeId,ids.screen].sort().join("/"),oldLink=four.pairs[failedPair];
  await browsers.get("screen").act(`s.mesh.remotes.get(${JSON.stringify(nativeId)}).control.close();`);
  await wait(async()=>{const s=await read(browsers.get("screen"));const r=s.remotes.find(x=>x.id===nativeId);return r?.link&&r.link!==oldLink&&r.control==="open"&&r.files==="open";},"Actual selected native-screen RTC rebuild");
  const rebuilt=await snapshot("selected-link-rebuilt",["camera","audio","screen"]);assert.notEqual(rebuilt.pairs[failedPair],oldLink);
  for(const[key,value]of Object.entries(four.pairs))if(key!==failedPair)assert.equal(rebuilt.pairs[key],value,"Five unaffected reliable links retained");
  save(path.join(caseRoot,"web-rebuilt.json"),{failedPair,before:oldLink,after:rebuilt.pairs[failedPair],fiveUnaffectedLinksRetained:true});await marker("native-rebuilt.json");
  await browsers.get("camera").act("await s.leave();");await browsers.get("camera").wait("!s.room.connected&&s.mesh.remotes.size===0","Camera actually leaves its room");
  const left=await snapshot("camera-participant-left",["audio","screen"]);retained(rebuilt,left,[ids.camera]);
  save(path.join(caseRoot,"web-camera-left.json"),{pairs:left.pairs});await marker("native-camera-left.json");
  await browsers.get("camera").act(`await s.room.join(${JSON.stringify(c.camera)},'Own generated camera rejoined');`);
  const rejoined=await snapshot("same-camera-identity-rejoined",["camera","audio","screen"]);retained(left,rejoined);
  for(const[key,value]of Object.entries(rebuilt.pairs))if(key.split("/").includes(ids.camera))assert.notEqual(rejoined.pairs[key],value,"Three camera links recreated");
  save(path.join(caseRoot,"web-camera-rejoined.json"),{pairs:rejoined.pairs,sameParticipantId:ids.camera});await marker("native-rejoined.json");
  const final={browserVersions:Object.fromEntries([...browsers].map(([r,b])=>[r,b.version])),stages,participantIds:{native:nativeId,...ids},threeAndFourParticipants:true,allSixPairsVerified:true,roleSpecificActualH264OpusAndPixels:true,nativeBothSdpRoles:true,selectedRebuildPreservesFiveOtherLinks:true,sameCameraIdentityRejoinsOnThreeFreshLinks:true,retainedIdentityAndNoOriginalRecording:true,unhandledOrCsp:0};
  save(path.join(caseRoot,"web-finished.json"),final);const proof=await marker("proof.json");assert(proof.actualSessionAndMediaOwnersEndedBeforeSelectionRelease&&proof.ownTargetAndCreationQueueThreadJoined);
  for(const browser of browsers.values())await browser.wait(`!s.mesh.remotes.has(${JSON.stringify(nativeId)})`,"Native participant actually retired");
  const exited=await native.done;assert.equal(exited.code,0);
}catch(e){error=String(e);if(fs.existsSync(runtime))fs.writeFileSync(path.join(runtime,"abort.txt"),error+"\n",{flag:"wx"});
  for(const[role,browser]of browsers)try{save(path.join(runRoot,"failure-"+role+".json"),await read(browser,true));}catch{}
}finally{
  for(const[role,browser]of browsers)try{await browser.stop();}catch(e){browserCleanupErrors.push({role,error:String(e)});}
  if(native&&native.exitCode===null&&native.signalCode===null){await Promise.race([native.done,delay(40000)]);if(native.exitCode===null&&native.signalCode===null){nativeForced=true;await stop(native);}}
  const coordinatorExit=await stop(coordinator),viteExit=await stop(vite);
  save(path.join(runRoot,"result.json"),{atUtc:new Date().toISOString(),elapsedMs:Date.now()-started,runtime:config.root,stages,error:error??null,nativeExit:native?await native.done:null,nativeForced,coordinatorExit,viteExit,remainingOwnedChildren:children.size,browserCleanupErrors,browserProcessIds:Object.fromEntries([...browsers].map(([r,b])=>[r,{pid:b.child?.pid,exitCode:b.child?.exitCode,signalCode:b.child?.signalCode}])),allSelectedCasesPassed:!error&&stages.length===5&&!nativeForced&&children.size===0&&browserCleanupErrors.length===0,noAttachments:true});
  console.log(JSON.stringify({runRoot:path.relative(base,runRoot).replaceAll("\\","/"),runtime:config.root,error:error??null,stages:stages.length,nativeForced,remainingOwnedChildren:children.size}));
}
if(error||nativeForced||browserCleanupErrors.length)process.exitCode=1;
