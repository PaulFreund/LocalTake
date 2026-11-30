// Controlled metadata-only SPS variants over preserved generated WebRTC VCL.
// No device, browser, capture source or encoder is opened by this replay.
import fs from 'node:fs';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {loadJson,saveJson,filePin,verifyPin,digest} from './native-folder-files.mjs';
import {nals,inspectSps} from './native-web-color-sps.mjs';

function variant(nal,kind) {
  assert.equal(kind==='original'||['signal','description','hdr','primaries'].includes(kind),true);
  if(kind==='original') return nal.slice();
  const rbsp=[];let zeros=0;
  for(let i=1;i<nal.length;i++) {const n=nal[i];if(zeros===2&&n===3){assert(i+1<nal.length&&nal[i+1]<=3);zeros=0;continue;}rbsp.push(n);zeros=n===0?zeros+1:0;}
  let bits=rbsp.map(n=>n.toString(2).padStart(8,'0')).join(''),at=24;
  const read=n=>{assert(n<=32&&at+n<=bits.length);const v=Number.parseInt(bits.slice(at,at+n)||'0',2);at+=n;return v;};
  const ue=()=>{let z=0;while(read(1)===0)assert(++z<=24);return 2**z-1+read(z);};
  ue();ue();const poc=ue();assert.equal(poc,2);ue();read(1);ue();ue();assert.equal(read(1),1);read(1);if(read(1))for(let i=0;i<4;i++)ue();assert.equal(read(1),1);
  if(read(1)) {if(read(8)===255){read(16);read(16);}}if(read(1))read(1);
  const signal=at;assert.equal(read(1),1);read(3);read(1);const description=at;assert.equal(read(1),1);const primary=at;assert.equal(read(8),1);const transfer=at;assert.equal(read(8),13);assert.equal(read(8),1);const after=at;
  const stop=bits.lastIndexOf('1');assert(stop>=after);bits=bits.slice(0,stop+1);
  if(kind==='signal')bits=bits.slice(0,signal)+'0'+bits.slice(after);
  if(kind==='description')bits=bits.slice(0,description)+'0'+bits.slice(after);
  if(kind==='hdr')bits=bits.slice(0,transfer)+(16).toString(2).padStart(8,'0')+bits.slice(transfer+8);
  if(kind==='primaries')bits=bits.slice(0,primary)+(9).toString(2).padStart(8,'0')+bits.slice(primary+8);
  bits=bits.padEnd(Math.ceil(bits.length/8)*8,'0');const out=[nal[0]];zeros=0;
  for(let i=0;i<bits.length;i+=8){const n=Number.parseInt(bits.slice(i,i+8),2);if(zeros===2&&n<=3){out.push(3);zeros=0;}out.push(n);zeros=n===0?zeros+1:0;}
  const facts=inspectSps(out);assert.equal(facts.width,320);assert.equal(facts.height,180);
  if(kind==='signal')assert.equal(facts.videoSignalPresent,false);
  if(kind==='description')assert.equal(facts.colorDescriptionPresent,false);
  if(kind==='hdr')assert.equal(facts.transfer,16);
  if(kind==='primaries')assert.equal(facts.primaries,9);
  return out;
}

const config=loadJson(process.argv[2]);for(const pin of [config.native,config.snapshot,config.webInput])verifyPin(pin);
const snapshot=loadJson(config.snapshot.path);for(const pin of [...snapshot.sources,snapshot.env,snapshot.cargoLock])verifyPin(pin);
assert(/^work\/web-color-transitions-runtime-[a-f0-9]{32}$/.test(config.root));fs.mkdirSync(config.root);
const source=loadJson(config.webInput.path);assert.equal(source.cases.length,2);
const sequence=[['camera','original'],['screen','signal'],['camera','original'],['screen','description'],['camera','original'],['screen','hdr'],['camera','original'],['screen','primaries'],['screen','original']];
const phases=sequence.map(([label,kind],phase)=>{
  const current=source.cases.find(c=>c.label===label);assert(current);assert.equal(current.units.length,16);let sps;
  const units=current.units.map((unit,index)=>{
    const before=nals(unit.data);const after=before.map(n=>{if((n[0]&31)!==7)return n;assert.equal(index,0);assert(!sps);sps=variant(n,kind);return sps;});
    assert.deepEqual(after.filter(n=>(n[0]&31)!==7),before.filter(n=>(n[0]&31)!==7));
    return{data:after.flatMap(n=>[0,0,0,1,...n]),timestamp:1000000+phase*1000000+index*9000,key:unit.key};
  });assert(sps);return{name:`${phase}-${label}-${kind}`,label,variant:kind,diagnostic:kind!=='original',sourceColor:kind==='original'?'Bt709Full(Srgb)':'Unknown',rgb:current.rgb,sps:{bytes:sps,sha256:digest(Buffer.from(sps)),facts:inspectSps(sps)},units};
});
saveJson(config.root+'/input.json',{source:config.webInput,controlledMetadataOnly:true,allNonSpsNalPayloadsExact:true,phases});
const start=Date.now(),result=spawnSync(config.native.path,['--exact','video_display::windows::color_evidence::transition_tests::actual_sps_changes_delayed_and_skipped_outputs','--ignored','--test-threads=1','--nocapture'],{env:{...process.env,LOCALTAKE_WEB_COLOR_TRANSITIONS_ROOT:config.root},encoding:'utf8',windowsHide:true,timeout:30000,maxBuffer:8*1024*1024});
fs.writeFileSync(config.root+'/stdout.log',result.stdout??'',{flag:'wx'});fs.writeFileSync(config.root+'/stderr.log',result.stderr??'',{flag:'wx'});saveJson(config.root+'/exit.json',{atUtc:new Date().toISOString(),elapsedMs:Date.now()-start,exitCode:result.status,signal:result.signal,error:result.error?String(result.error):null});assert.equal(result.status,0);
const proof=loadJson(config.root+'/proof.json');assert.equal(proof.normal.phases.length,9);assert.equal(proof.normal.displayFalseCalls,36);assert.equal(proof.normal.acceptedUnits,144);assert.equal(proof.delayed.acceptedUnits,144);assert.equal(proof.delayed.maxAcceptedBatch,5);assert(proof.delayed.outputsWithDifferentCurrentInputColor>0);assert.equal(proof.delayed.displayedFrames+proof.delayed.normalDrainSkippedOutputs,144);for(const phase of proof.normal.phases){assert.deepEqual(phase.sps,phases.find(p=>p.name===phase.name).sps);assert.equal(phase.frames.length,12);}for(const frame of [...proof.normal.phases,...proof.delayed.batches].flatMap(p=>p.frames))assert.equal(frame.monochrome,phases.find(p=>p.name===frame.sourcePhase).diagnostic);
for(const pin of [...snapshot.sources,snapshot.env,snapshot.cargoLock,config.webInput,config.native])verifyPin(pin);
saveJson(config.root+'/verified.json',{atUtc:new Date().toISOString(),config:filePin(process.argv[2]),input:filePin(config.root+'/input.json'),proof:filePin(config.root+'/proof.json'),exit:filePin(config.root+'/exit.json'),phasesPerDecoder:9,actualDecoderInstances:2,allVclAndPpsUnchanged:true,actualBackpressureTransitions:proof.delayed.actualBackpressureTransitions,normalDisplayFalseCalls:proof.normal.displayFalseCalls,normalDrainSkippedOutputs:proof.delayed.normalDrainSkippedOutputs,normalDrainSkipCalls:proof.delayed.normalDrainSkipCalls,outputsWithDifferentCurrentInputColor:proof.delayed.outputsWithDifferentCurrentInputColor,displayedFrames:[{mode:'normal',count:proof.normal.phases.flatMap(p=>p.frames).length},{mode:'delayed',count:proof.delayed.displayedFrames}]});
console.log(JSON.stringify({root:config.root,verified:filePin(config.root+'/verified.json')}));
