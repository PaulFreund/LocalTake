// Standalone production-Clock tests and optional exact local-state replay.
// node tests/android-camera2-source/admission_host.mjs --result work/result.json
// Add --input-root work/<probe-runtime> to replay saved device snapshots.
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import crypto from 'node:crypto';
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';

const root=fileURLToPath(new URL('../../',import.meta.url)),args=process.argv.slice(2);
let resultPath,inputRoot;
for(let i=0;i<args.length;i++){
    if(args[i]==='--result')resultPath=args[++i];
    else if(args[i]==='--input-root')inputRoot=args[++i];
    else throw Error('Unknown argument: '+args[i]);
}
assert(resultPath,'--result work/<new-result>.json required');
resultPath=path.resolve(root,resultPath);
const work=path.resolve(root,'work')+path.sep;
assert(resultPath.startsWith(work)&&!fs.existsSync(resultPath));
const space=fs.statfsSync(work);assert(space.bavail*space.bsize>=2147483648);
const stage=path.join(work,'android-camera-admission-host-'+crypto.randomUUID().replaceAll('-',''));
fs.mkdirSync(stage);fs.writeFileSync(resultPath.replace(/\.json$/, '-stage.json'),JSON.stringify({atUtc:new Date().toISOString(),stage},null,2)+'\n',{flag:'wx'});
const sha=b=>crypto.createHash('sha256').update(b).digest('hex'),pin=p=>{const b=fs.readFileSync(p);return{path:p.replaceAll('\\','/'),bytes:b.length,sha256:sha(b)};};
const parse=s=>JSON.parse(s,(k,v,c)=>typeof v==='number'&&Number.isInteger(v)&&!Number.isSafeInteger(v)?c.source:v);
const inputs=[];
for(const rel of ['apps/native/src/android_camera_clock.rs','apps/native/src/android_camera_clock_tests.rs','tests/android-camera2-source/admission.rs','tests/android-camera2-source/admission_host.mjs']){
    const original=path.join(root,rel),copy=path.join(stage,'inputs',rel);fs.mkdirSync(path.dirname(copy),{recursive:true});fs.copyFileSync(original,copy,fs.constants.COPYFILE_EXCL);assert.equal(pin(original).sha256,pin(copy).sha256);inputs.push({...pin(original),immutableCopy:pin(copy)});
}
const errors=new Set(['Read','Timebase','Owner','Observation','Drift','Sequence','Age','Range']);
const error=e=>{assert(errors.has(e));return 'Error::'+e;};
const integer=v=>{if(typeof v==='number')assert(Number.isSafeInteger(v));else assert(typeof v==='string'&&/^-?\d+$/.test(v));return String(v);};
const array=(v,n)=>{assert(Array.isArray(v)&&v.length===n);return '['+v.map(integer).join(',')+']';};
const state=s=>'State{'+[
    'key:'+array(s.key,5),'anchor:'+array(s.anchor,3),
    'anchor_low:'+integer(s.anchorLowNs),'anchor_high:'+integer(s.anchorHighNs),
    'fixed_offset:'+integer(s.fixedOffsetNs),'overlap_low:'+integer(s.overlapLowNs),'overlap_high:'+integer(s.overlapHighNs),
    'last_reading:'+array(s.lastReading,3),'last_sequence:'+integer(s.lastSequence),'last_sensor:'+integer(s.lastSensorNs),
    'last_us:'+(s.lastAtUs===null?'None':'Some('+integer(s.lastAtUs)+')'),
    'max_gap:'+integer(s.maxGapNs),'failed:'+(s.stickyError===null?'None':'Some('+error(s.stickyError)+')'),
    'last_attempt:'+(s.lastAttempt===null?'None':'Some('+array(s.lastAttempt,5)+')'),
].join(',')+'}';
const observations=[],replays=[],notReplayed=[];
if(inputRoot){
    const directory=path.resolve(root,inputRoot);assert(directory.startsWith(work));
    const names=fs.readdirSync(directory).filter(n=>n.endsWith('-device-result.json')).sort();assert(names.length>0&&names.length<=16);
    for(const name of names){
        const original=path.join(directory,name),bytes=fs.readFileSync(original),r=parse(bytes.toString('utf8')),f=r.nativeTrace?.clockFailureSnapshot;
        assert(bytes.length<=32768);const copy=path.join(stage,'observations',name);fs.mkdirSync(path.dirname(copy),{recursive:true});fs.writeFileSync(copy,bytes,{flag:'wx'});observations.push({...pin(original),immutableCopy:pin(copy),id:r.id,mode:r.mode,snapshotAvailable:Boolean(f)});
        if(!f)continue;
        assert(f.version===1&&f.capacity===1&&f.beforeCapturedBeforeAcquire&&f.afterCapturedAfterLeaseRelease&&f.serializedAfterOwnerJoin&&f.noAbsoluteRustJavaClockComparison);
        if(!f.newProjectAttempt){notReplayed.push({id:r.id,error:f.clockError,reason:'No new project attempt; old accepted attempt must not be reused'});continue;}
        assert.equal(f.before.stickyError,null);assert.equal(f.after.stickyError,f.clockError);
        replays.push({id:r.id,mode:r.mode,clockError:f.clockError,source:name,rust:'Failure{before:'+state(f.before)+',after:'+state(f.after)+',provided_key:'+array(f.providedKey,5)+',clock_error:'+error(f.clockError)+',new_project_attempt:true}'});
    }
}
let source='#[path="inputs/apps/native/src/android_camera_clock.rs"] mod camera_clock;\n';
if(replays.length)source+='use camera_clock::{Error,admission::{Failure,State}};\n';
for(const [i,r]of replays.entries())source+='#[test] fn saved_device_state_'+i+'(){camera_clock::admission::replay_project('+r.rust+');}\n';
const main=path.join(stage,'clock-tests.rs');fs.writeFileSync(main,source,{flag:'wx'});
const rustc=path.join(process.env.USERPROFILE,'.rustup/toolchains/1.99.1-x86_64-pc-windows-msvc/bin/rustc.exe'),exe=path.join(stage,'clock-tests.exe');
function run(file,argv,prefix){
    const out=fs.openSync(path.join(stage,prefix+'.stdout.log'),'wx'),err=fs.openSync(path.join(stage,prefix+'.stderr.log'),'wx');
    try{execFileSync(file,argv,{cwd:root,stdio:['ignore',out,err],timeout:120000});}
    finally{fs.closeSync(out);fs.closeSync(err);}
}
run(rustc,['--edition=2024','--test','--cfg','feature="android-camera2-source-probe"','-C','opt-level=2','-C','debug-assertions=yes','-C','overflow-checks=yes',main,'-o',exe],'compile');
run(exe,['--nocapture','--test-threads=1'],'tests');
const output=fs.readFileSync(path.join(stage,'tests.stdout.log'),'utf8'),summary=output.match(/test result: ok\. (\d+) passed; 0 failed;/);assert(summary);
const jsonLines=[...output.matchAll(/ADMISSION_(?:BOUND_)?JSON:\{[^\r\n]+\}/g)].map(m=>m[0]);assert.equal(jsonLines.length,3);
for(const line of jsonLines){const text=line.slice(line.indexOf(':')+1),f=parse(text);assert.equal(f.version,1);assert.equal(f.capacity,1);assert(Buffer.byteLength(text)<=4096);if(line.startsWith('ADMISSION_BOUND_JSON:'))assert.equal(f.before.key[0],'-170141183460469231731687303715884105728');}
const result={atUtc:new Date().toISOString(),stage,inputs,observations,standaloneProductionClockTestsPassed:Number(summary[1]),newDiagnosticUnitTests:6,savedDeviceStateReplaysPassed:replays.length,replays:replays.map(({rust,...r})=>r),notReplayed,jsonDocumentsValidated:3,snapshotJsonMaximumBudgetBytes:4096,immutableExecutable:pin(exe),generatedTestInput:pin(main),compiler:pin(rustc),nativeAndroidJniCameraOrSourceReplayed:false,privateStateRestorationCompiledOnlyWithCfgTest:true,applicationAdmissionRulesChanged:false,physicalOrPerformanceClaimed:false};
fs.writeFileSync(path.join(stage,'result.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});fs.writeFileSync(resultPath,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
console.log(JSON.stringify({result:resultPath,stage,tests:result.standaloneProductionClockTestsPassed,savedDeviceStateReplays:replays.length,jsonDocumentsValidated:3}));
