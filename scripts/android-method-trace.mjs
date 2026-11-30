// Bounded reader for the ART legacy v3 dual-clock format. Sampling reconstructs
// stack residence; these intervals are estimates, not exact native call timings.
import assert from 'node:assert/strict';
import {open,writeFile} from 'node:fs/promises';
import {pathToFileURL} from 'node:url';

export function readCameraTrace(bytes,expectedPid,{inspectCpuOnly=false}={}) {
  assert(Buffer.isBuffer(bytes)&&bytes.length>32&&bytes.length<=6*1024*1024,'Trace size');
  const end=bytes.indexOf(Buffer.from('*end\n'));assert(end>0&&end<2*1024*1024,'Trace dictionary terminator');
  const prefix=bytes.subarray(0,end).toString('utf8').replaceAll('\r',''),lines=prefix.split('\n');
  assert.equal(lines.shift(),'*version');assert.equal(lines.shift(),'3','Only ART v3 is supported');
  const meta={},threads=new Map(),methods=new Map();let section='meta';
  for(const line of lines){if(!line)continue;if(line==='*threads'||line==='*methods'){section=line;continue;}assert(!line.startsWith('*'),'Unsupported section');
    if(section==='meta'){const at=line.indexOf('=');assert(at>0);const key=line.slice(0,at);assert(!(key in meta),'Duplicate metadata');meta[key]=line.slice(at+1);}
    else if(section==='*threads'){const at=line.indexOf('\t'),id=Number(line.slice(0,at));assert(at>0&&Number.isInteger(id)&&id>0&&id<65536&&!threads.has(id),'Thread dictionary');threads.set(id,line.slice(at+1));}
    else {const fields=line.split('\t'),id=Number(fields[0]);assert(/^(0|0x[0-9a-f]+)$/i.test(fields[0])&&id>=0&&id<=0xfffffffc&&id%4===0&&!methods.has(id)&&fields.length>=4,'Method dictionary');methods.set(id,fields.slice(1).join('\t'));}}
  assert.equal(meta.clock,'dual','CPU/wall interpretation requires explicit dual clocks');assert.equal(meta.vm,'art');assert.equal(meta['data-file-overflow'],'false','Overflowed trace cannot qualify timings');assert.equal(Number(meta.pid),expectedPid,'Original process mismatch');assert(Number.isSafeInteger(expectedPid)&&expectedPid>0);assert(threads.size>0&&methods.size>0&&methods.size<=65536);
  const data=bytes.subarray(end+5);assert(data.length>=32);assert.equal(data.readUInt32LE(0),0x574f4c53,'Trace magic');assert.equal(data.readUInt16LE(4),3);const offset=data.readUInt16LE(6),size=data.readUInt16LE(16);assert(offset>=18&&offset<=32&&offset<=data.length);assert.equal(size,14);assert.equal((data.length-offset)%size,0,'Truncated record');
  const records=(data.length-offset)/size;assert.equal(Number(meta['num-method-calls']),records,'Record count');assert(records>0&&records<=450000);const states=new Map(),stats=new Map(),intervals=[],clocks=new Map(),wallClockAnomalies=[];const elapsed=Number(meta['elapsed-time-usec']);assert(Number.isSafeInteger(elapsed)&&elapsed>0,'Trace elapsed time');
  for(let at=offset;at<data.length;at+=size){const tid=data.readUInt16LE(at),cpu=data.readUInt32LE(at+6),wall=data.readUInt32LE(at+10),previous=clocks.get(tid);assert(!previous||cpu>=previous.cpu,'Regressing CPU clock');if(wall>elapsed||previous&&wall<previous.wall){assert(wallClockAnomalies.length<1024,'Clock anomaly budget');wallClockAnomalies.push({record:(at-offset)/size,threadId:tid,thread:threads.get(tid),wallMicros:wall,previousWallMicros:previous?.wall??null,outsideTraceElapsed:wall>elapsed,regression:!!previous&&wall<previous.wall});}clocks.set(tid,{cpu,wall});}
  const wallQualified=wallClockAnomalies.length===0;assert(wallQualified||inspectCpuOnly,'Invalid wall clock; strict analysis refused. Explicit CPU-only inspection retains anomalies and omits every wall-duration estimate.');
  for(let at=offset;at<data.length;at+=size){const tid=data.readUInt16LE(at),tag=data.readUInt32LE(at+2),id=(tag&0xfffffffc)>>>0,action=tag&3,cpu=data.readUInt32LE(at+6),wall=wallQualified?data.readUInt32LE(at+10):0;assert(threads.has(tid)&&methods.has(id)&&action<3,'Unknown record identity/action');let state=states.get(tid);if(!state){state={stack:[],firstCpu:cpu,lastCpu:cpu,lastWall:wall,records:0,completed:0};states.set(tid,state);}assert(cpu>=state.lastCpu&&wall>=state.lastWall,'Regressing clock');state.lastCpu=cpu;state.lastWall=wall;state.records++;
    if(action===0){assert(state.stack.length<2048,'Stack budget');state.stack.push({id,cpu,wall,childCpu:0,childWall:0});continue;}
    const frame=state.stack.pop();assert(frame&&frame.id===id,'Unbalanced trace exit');const inclusiveCpu=cpu-frame.cpu,inclusiveWall=wall-frame.wall,exclusiveCpu=inclusiveCpu-frame.childCpu,exclusiveWall=inclusiveWall-frame.childWall;assert(exclusiveCpu>=0&&exclusiveWall>=0,'Invalid nested interval');const parent=state.stack.at(-1);if(parent){parent.childCpu+=inclusiveCpu;parent.childWall+=inclusiveWall;}
    const key=tid+':'+id;let s=stats.get(key);if(!s){s={threadId:tid,thread:threads.get(tid),method:methods.get(id),sampledIntervals:0,unwinds:0,inclusiveCpuMicros:0,inclusiveWallMicros:wallQualified?0:null,exclusiveCpuMicros:0,exclusiveWallMicros:wallQualified?0:null,maxInclusiveWallMicros:wallQualified?0:null};stats.set(key,s);}s.sampledIntervals++;s.unwinds+=action===2?1:0;s.inclusiveCpuMicros+=inclusiveCpu;s.exclusiveCpuMicros+=exclusiveCpu;if(wallQualified){s.inclusiveWallMicros+=inclusiveWall;s.exclusiveWallMicros+=exclusiveWall;s.maxInclusiveWallMicros=Math.max(s.maxInclusiveWallMicros,inclusiveWall);}state.completed++;
    if(threads.get(tid)==='localtake-camera-events'&&/org[/.]localtake[/.]studio[/.](CameraFrame|NativeCameraCopy|CameraCapture|CameraMailbox)\b/.test(s.method)&&intervals.length<4096)intervals.push({method:s.method,enterCpuMicros:frame.cpu,exitCpuMicros:cpu,enterWallMicros:wallQualified?frame.wall:null,exitWallMicros:wallQualified?wall:null,inclusiveCpuMicros:inclusiveCpu,inclusiveWallMicros:wallQualified?inclusiveWall:null});
  }
  const summaries=[...stats.values()],camera=summaries.filter(s=>s.thread==='localtake-camera-events'),consumer=summaries.filter(s=>s.thread==='localtake-camera-source-probe');assert(camera.length>0,'No production camera thread sampled');
  const descending=(rows,field)=>rows.toSorted((a,b)=>b[field]-a[field]).slice(0,24),focus=camera.filter(s=>/org[/.]localtake[/.]studio|android[/.]media[/.](Image|ImageReader)|java[/.]nio/.test(s.method));
  return {format:'ART legacy v3 dual',metadata:meta,records,threadCount:threads.size,methodCount:methods.size,completeSampledIntervals:[...states.values()].reduce((n,s)=>n+s.completed,0),openEntriesAtStop:[...states.values()].reduce((n,s)=>n+s.stack.length,0),threadRecords:[...states.entries()].map(([id,s])=>({id,name:threads.get(id),records:s.records,completeSampledIntervals:s.completed,openEntriesAtStop:s.stack.length,cpuSpanMicros:s.lastCpu-s.firstCpu})),cameraFocus:focus,cameraTopExclusiveWall:wallQualified?descending(camera,'exclusiveWallMicros'):[],cameraTopExclusiveCpu:descending(camera,'exclusiveCpuMicros'),consumerTopExclusiveWall:wallQualified?descending(consumer,'exclusiveWallMicros'):[],cameraIntervals:intervals,samplingIntervalMustComeFromOriginalRequest:true,wallQualified,wallClockAnomalies,partialInspection:!wallQualified,threadCpuMonotonic:true,clocksNotClampedOrRewritten:true,sampledResidenceOnly:true,exactNativeCallCostClaimed:false,physicalPerformanceClaimed:false};
}

export async function readCameraTraceFile(input,expectedPid,options) {
  const file=await open(input,'r');
  try {
    const before=await file.stat();assert(before.isFile()&&before.size>32&&before.size<=6*1024*1024,'Trace file size');
    // One bounded extra byte detects growth without allowing readFile to
    // allocate according to a changed or unexpectedly large input.
    const bytes=Buffer.allocUnsafe(before.size+1);let used=0;
    while(used<bytes.length){const {bytesRead}=await file.read(bytes,used,bytes.length-used,null);if(bytesRead===0)break;used+=bytesRead;}
    const after=await file.stat();assert(used===before.size&&after.size===before.size&&after.mtimeMs===before.mtimeMs,'Trace file changed while reading');
    return readCameraTrace(bytes.subarray(0,used),expectedPid,options);
  }finally{await file.close();}
}

if(process.argv[1]&&import.meta.url===pathToFileURL(process.argv[1]).href){
  const [input,pid,output,option]=process.argv.slice(2);assert(input&&pid&&output&&(!option||option==='--inspect-cpu-only'),'Input, original PID, new output and optional --inspect-cpu-only required');const result=await readCameraTraceFile(input,Number(pid),{inspectCpuOnly:option==='--inspect-cpu-only'});await writeFile(output,JSON.stringify(result,null,2)+'\n',{flag:'wx'});console.log(JSON.stringify({records:result.records,methods:result.methodCount,threads:result.threadCount,completeSampledIntervals:result.completeSampledIntervals,openEntriesAtStop:result.openEntriesAtStop,wallQualified:result.wallQualified,wallAnomalies:result.wallClockAnomalies.length,cameraFocus:result.cameraFocus,sampledResidenceOnly:true}));
}
