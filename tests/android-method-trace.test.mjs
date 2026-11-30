import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,writeFile,open} from 'node:fs/promises';
import path from 'node:path';
import {readCameraTrace,readCameraTraceFile} from '../scripts/android-method-trace.mjs';

const entries=[
  [1,4,0,10,100],[1,8,0,20,110],[1,8,1,40,4110],[1,4,1,50,4120],
  [2,12,0,3,90],[2,12,1,13,5100],
];
function trace({records=entries,clock='dual',pid=17,overflow='false',extra='',count=records.length,threads='1\tlocaltake-camera-events\n2\tlocaltake-camera-source-probe\n'}={}) {
  const dictionary=`*version\n3\ndata-file-overflow=${overflow}\nclock=${clock}\nvm=art\npid=${pid}\nelapsed-time-usec=6000\nnum-method-calls=${count}\n${extra}*threads\n${threads}*methods\n0x4\torg/localtake/studio/CameraCapture\timage\t()V\tCameraCapture.java\t1\n0x8\torg/localtake/studio/NativeCameraCopy\tnativePack\t()Z\tNativeCameraCopy.java\t1\n0xc\tjava/lang/Object\twait\t(J)V\tObject.java\t1\n*end\n`;
  const binary=Buffer.alloc(32+records.length*14);binary.writeUInt32LE(0x574f4c53,0);binary.writeUInt16LE(3,4);binary.writeUInt16LE(32,6);binary.writeUInt16LE(14,16);
  records.forEach(([tid,id,action,cpu,wall],i)=>{const at=32+i*14;binary.writeUInt16LE(tid,at);binary.writeUInt32LE(id+action,at+2);binary.writeUInt32LE(cpu,at+6);binary.writeUInt32LE(wall,at+10);});return Buffer.concat([Buffer.from(dictionary),binary]);
}
test('separates per-thread CPU from sampled wall residence and nested exclusive time',()=>{
  const r=readCameraTrace(trace(),17),copy=r.cameraFocus.find(m=>m.method.includes('nativePack')),root=r.cameraFocus.find(m=>m.method.includes('\timage\t'));
  assert.equal(copy.inclusiveCpuMicros,20);assert.equal(copy.inclusiveWallMicros,4000);assert.equal(root.exclusiveCpuMicros,20);assert.equal(root.exclusiveWallMicros,20);assert.equal(r.consumerTopExclusiveWall[0].inclusiveWallMicros,5010);assert.equal(r.completeSampledIntervals,3);assert.equal(r.openEntriesAtStop,0);assert(r.sampledResidenceOnly&&!r.exactNativeCallCostClaimed&&!r.physicalPerformanceClaimed);
  assert(r.samplingIntervalMustComeFromOriginalRequest&&!('samplingIntervalMicros' in r));
});
test('handles recursive entries and exception unroll without inventing final exits',()=>{
  const r=readCameraTrace(trace({records:[[1,4,0,0,0],[1,4,0,1,1],[1,4,2,3,6],[1,4,1,5,10],[1,8,0,6,11]]}),17);const root=r.cameraFocus.find(m=>m.method.includes('\timage\t'));assert.equal(root.sampledIntervals,2);assert.equal(root.unwinds,1);assert.equal(root.inclusiveCpuMicros,7);assert.equal(root.exclusiveCpuMicros,5);assert.equal(root.exclusiveWallMicros,10);assert.equal(r.openEntriesAtStop,1);assert.equal(r.cameraIntervals.length,2);
});
test('rejects overflow, single clocks, stale process and duplicate metadata',()=>{
  for(const args of [{overflow:'true'},{clock:'wall'},{clock:'thread-cpu'},{pid:18},{extra:'clock=dual\n'}])assert.throws(()=>readCameraTrace(trace(args),17));
});
test('rejects unknown thread, unknown method, reserved action and duplicate dictionary IDs',()=>{
  for(const records of [[[9,4,0,0,0]],[[1,16,0,0,0]],[[1,4,3,0,0]]])assert.throws(()=>readCameraTrace(trace({records}),17));assert.throws(()=>readCameraTrace(trace({threads:'1\tlocaltake-camera-events\n1\tother\n'}),17));
});
test('refuses truncated or incorrectly sized records and incorrect count',()=>{
  const raw=trace();assert.throws(()=>readCameraTrace(raw.subarray(0,-1),17));assert.throws(()=>readCameraTrace(trace({count:7}),17));const start=raw.indexOf(Buffer.from('SLOW'));const wrong=Buffer.from(raw);wrong.writeUInt16LE(10,start+16);assert.throws(()=>readCameraTrace(wrong,17));
});
test('clocks must increase within each thread rather than across independent threads',()=>{
  assert.doesNotThrow(()=>readCameraTrace(trace(),17));for(const records of [[[1,4,0,10,100],[1,4,1,9,101]],[[1,4,0,10,100],[1,4,1,11,99]]])assert.throws(()=>readCameraTrace(trace({records}),17));
});
test('requires balanced method identity and refuses unsupported headers and size',()=>{
  assert.throws(()=>readCameraTrace(trace({records:[[1,4,0,0,0],[1,8,1,1,1]]}),17));assert.throws(()=>readCameraTrace(trace({records:[[1,4,1,1,1]]}),17));const raw=trace(),start=raw.indexOf(Buffer.from('SLOW')),wrong=Buffer.from(raw);wrong.writeUInt32LE(1,start);assert.throws(()=>readCameraTrace(wrong,17));assert.throws(()=>readCameraTrace(Buffer.alloc(6*1024*1024+1),17));assert.throws(()=>readCameraTrace(Buffer.from('*version\n4\n*end\nSLOW'),17));
});
test('accepts the ART indexed method zero emitted as bare decimal zero',()=>{
  const raw=trace({records:[[1,0,0,0,0],[1,4,0,1,1],[1,4,1,3,6],[1,0,1,5,10]]}),text=raw.subarray(0,raw.indexOf(Buffer.from('*end\n'))).toString(),tail=raw.subarray(raw.indexOf(Buffer.from('*end\n'))),dictionary=text.replace('*methods\n','*methods\n0\tandroid.os.HandlerThread\trun\t()V\tHandlerThread.java\n');const r=readCameraTrace(Buffer.concat([Buffer.from(dictionary),tail]),17);assert.equal(r.completeSampledIntervals,2);assert.equal(r.openEntriesAtStop,0);
});
test('explicit partial inspection retains discontinuities and suppresses all wall estimates',()=>{
  const b=trace({records:[[1,4,0,0,100],[1,8,0,10,10000],[1,8,1,30,500],[1,4,1,50,600]]});assert.throws(()=>readCameraTrace(b,17));const r=readCameraTrace(b,17,{inspectCpuOnly:true});assert(!r.wallQualified&&r.partialInspection&&r.threadCpuMonotonic&&r.clocksNotClampedOrRewritten);assert.equal(r.wallClockAnomalies.length,2);assert.equal(r.wallClockAnomalies[0].wallMicros,10000);assert.equal(r.wallClockAnomalies[1].previousWallMicros,10000);assert.deepEqual(r.cameraTopExclusiveWall,[]);assert.deepEqual(r.consumerTopExclusiveWall,[]);for(const s of r.cameraFocus){assert.equal(s.inclusiveWallMicros,null);assert.equal(s.exclusiveWallMicros,null);assert.equal(s.maxInclusiveWallMicros,null);}for(const s of r.cameraIntervals){assert.equal(s.enterWallMicros,null);assert.equal(s.exitWallMicros,null);assert.equal(s.inclusiveWallMicros,null);}assert.equal(r.cameraFocus.find(m=>m.method.includes('nativePack')).inclusiveCpuMicros,20);
});
test('CPU-only inspection still rejects CPU regression and stale/truncated evidence',()=>{
  assert.throws(()=>readCameraTrace(trace({records:[[1,4,0,10,100],[1,4,1,9,101]]}),17,{inspectCpuOnly:true}));assert.throws(()=>readCameraTrace(trace(),18,{inspectCpuOnly:true}));assert.throws(()=>readCameraTrace(trace().subarray(0,-1),17,{inspectCpuOnly:true}));
});
test('file reader validates size before a bounded read and keeps exact PID/format checks',async()=>{
  const dir=await mkdtemp(path.join(process.cwd(),'work','android-method-trace-reader-')),small=path.join(dir,'valid.trace'),large=path.join(dir,'over-budget.trace');await writeFile(small,trace(),{flag:'wx'});const f=await open(large,'wx');try{await f.truncate(6*1024*1024+1);}finally{await f.close();}assert.equal((await readCameraTraceFile(small,17)).records,6);await assert.rejects(readCameraTraceFile(small,18));await assert.rejects(readCameraTraceFile(large,17),/Trace file size/);
});
