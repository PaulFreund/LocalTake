// Execute the exact fixture C timer guards with deterministic clock reads.
// No Android/JNI/real-clock/throughput claim. Compiler is supplied explicitly.
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
const compiler=process.argv[2];assert(compiler&&path.isAbsolute(compiler));
const source='tests/android-camera2-source/color_probe.h';
const header=fs.readFileSync(source,'utf8');
function extract(start,end){const a=header.indexOf(start),b=header.indexOf(end,a);assert(a>=0&&b>a);return header.slice(a,b);}
const types=extract('typedef struct { int64_t wall, cpu; }','static int64_t camera_probe_now(');
const functions=extract('static camera_probe_meter camera_probe_begin(void)', '#define LOCALTAKE_COLOR_ENTER()');
const directory='work/camera2-color-clock-contract-'+crypto.randomUUID().replaceAll('-','');fs.mkdirSync(directory);
fs.copyFileSync(source,path.join(directory,'color_probe.h'),fs.constants.COPYFILE_EXCL);
const generated=`#include <stdint.h>
#include <stdio.h>
#include <limits.h>
#include <assert.h>
typedef int64_t jlong;
typedef int clockid_t;
#define CLOCK_MONOTONIC 1
#define CLOCK_THREAD_CPUTIME_ID 3
${types}
static int64_t fixture_wall, fixture_cpu;
static int64_t camera_probe_now(clockid_t id) { assert(id==1||id==3); return id==1?fixture_wall:fixture_cpu; }
${functions}
static camera_probe_trace fresh(void) {
    camera_probe_trace t={.spans={-1,-1,-1,-1,-1,-1,-1,-1},.valid=1,.failure_stage=-1,.failed_clock={-1,-1,-1,-1}};
    return t;
}
int main(void) {
    const int64_t cases[][5]={
        {10,20,100,60,0}, {0,0,0,0,0},
        {-1,20,100,60,1}, {10,-1,100,60,1},
        {10,20,-1,60,1}, {10,20,100,-1,1},
        {100,20,99,60,2}, {10,60,100,59,3},
        {10,20,100,111,4},
        {0,0,INT64_MAX,INT64_MAX,0},
        {0,0,INT64_MAX-1,INT64_MAX,4}
    };
    for (unsigned i=0;i<sizeof(cases)/sizeof(cases[0]);++i) {
        const int64_t *v=cases[i];camera_probe_trace t=fresh();jlong out[2]={-1,-1};
        fixture_wall=v[2];fixture_cpu=v[3];
        int ok=camera_probe_end((camera_probe_meter){v[0],v[1]},out,&t,2);
        assert(ok==(v[4]==0));assert(t.valid==ok);assert(t.failure==v[4]);
        if(ok){assert(out[0]==v[2]-v[0]&&out[1]==v[3]-v[1]);assert(t.failure_stage==-1);}
        else {assert(out[0]==-1&&out[1]==-1&&t.failure_stage==2);
            assert(t.failed_clock[0]==v[0]&&t.failed_clock[1]==v[1]&&t.failed_clock[2]==v[2]&&t.failed_clock[3]==v[3]);
            // Later errors and later valid samples cannot erase the first fault.
            camera_probe_failure(&t,5,3,-1,-1,-1,-1);assert(t.failure==v[4]&&t.failure_stage==2);
            fixture_wall=100;fixture_cpu=60;assert(camera_probe_end((camera_probe_meter){10,20},out,&t,3));
            assert(!t.valid&&t.failure==v[4]&&t.failure_stage==2&&t.failed_clock[0]==v[0]);
        }
    }
    camera_probe_trace t=fresh();camera_color_trace=&t;fixture_wall=100;fixture_cpu=60;t.current=camera_probe_begin();
    camera_probe_next(0);camera_probe_next(1);camera_probe_next(2);
    assert(t.valid&&t.stage==3&&!t.failure);for(int i=2;i<8;++i)assert(t.spans[i]==0);
    camera_probe_next(3);assert(!t.valid&&t.failure==5&&t.failure_stage==3);
    t=fresh();t.stage=1;camera_probe_next(0);assert(!t.valid&&t.failure==5&&t.failure_stage==0&&t.stage==1);
    camera_color_trace=NULL;camera_probe_next(0);assert(t.failure==5);
    puts("{\\\"clockCases\\\":11,\\\"stageCases\\\":3,\\\"allRejectedOrAcceptedAsSpecified\\\":true,\\\"firstFailurePreserved\\\":true}");
    return 0;
}
`;
// The generated C is retained alongside the complete original header, executable
// and output. Function slices above are unchanged; only clock reads are stubbed.
const c=path.join(directory,'clock_contract.c'),exe=path.join(directory,process.platform==='win32'?'clock_contract.exe':'clock_contract');
fs.writeFileSync(c,generated,{flag:'wx'});
const flags=['-std=c11','-O2','-Wall','-Wextra','-Wconversion','-Werror',c,'-o',exe];
execFileSync(compiler,flags,{stdio:'pipe'});
const stdout=execFileSync(path.resolve(exe),[],{encoding:'utf8'});fs.writeFileSync(path.join(directory,'stdout.json'),stdout,{flag:'wx'});const checks=JSON.parse(stdout);assert(checks.allRejectedOrAcceptedAsSpecified&&checks.firstFailurePreserved);
const pin=p=>({path:p,bytes:fs.statSync(p).size,sha256:crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex')});
const result={atUtc:new Date().toISOString(),directory,compiler:pin(compiler),flags,checks,inputs:[pin(source),pin('tests/android-camera2-source/color_clock_contract.mjs')],artifacts:[pin(path.join(directory,'color_probe.h')),pin(c),pin(exe),pin(path.join(directory,'stdout.json'))],exactCFunctionBodiesExtracted:true,clockReadsAreDeterministicStubs:true,androidJniAndRealClockTest:false};
fs.writeFileSync(path.join(directory,'result.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});console.log(JSON.stringify(result));
