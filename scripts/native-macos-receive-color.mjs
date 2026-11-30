import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {digest,filePin,loadJson,saveJson,verifyPin} from './native-folder-files.mjs';

// A narrow source-fragment contract, not a normal application/decoder build.
// On Mac the same fixture calls real CF/CoreVideo APIs on synthetic buffers;
// elsewhere the clearly named API model only qualifies the reader's contract.
const config=loadJson(process.argv[2]);
assert(/macos-receive-color-runtime-[a-f0-9]{32}$/.test(config.root));
assert(!fs.existsSync(config.root));verifyPin(config.snapshot);verifyPin(config.rustc);
const snapshot=loadJson(config.snapshot.path);
assert(snapshot.env===null||typeof snapshot.env?.path==='string','explicit environment pin or null; never transfer .env to a Mac fixture');
const inputPins=[...snapshot.sources,...(snapshot.env?[snapshot.env]:[]),snapshot.cargoLock];
for(const f of inputPins)verifyPin(f);
fs.mkdirSync(config.root,{recursive:false});
const root=config.root;
function write(name,bytes){fs.writeFileSync(path.join(root,name),bytes,{flag:'wx'});return filePin(path.join(root,name));}
function fragment(file,start,end){
 const bytes=fs.readFileSync(file),text=bytes.toString('utf8'),a=text.indexOf(start);assert(a>=0&&text.indexOf(start,a+start.length)===-1,start);
 const b=end===null?text.length:text.indexOf(end,a+start.length);assert(b>a,end);
 const result=text.slice(a,b);assert(Buffer.from(text,'utf8').equals(bytes));
 return {file:filePin(file),start,end,bytes:Buffer.byteLength(result),sha256:digest(Buffer.from(result)),text:result};
}
const fragments=[
 fragment('apps/native/src/video_source.rs','/// Nonlinear source RGB transfer;','/// Source-thread tap.'),
 fragment('apps/native/src/video_encoder/macos/native.rs','pub(crate) struct Retained(','struct SessionHandle('),
 fragment('apps/native/src/video_display_macos/native.rs','fn color(raw: Handle) -> Color {',null),
];
const production=write('production.rs',fragments.map(f=>f.text).join('\n'));
saveJson(path.join(root,'fragments.json'),fragments.map(({text,...meta})=>meta));
for(const name of ['contract.rs','model.rs','corevideo.rs','abi.c'])write(name,fs.readFileSync('tests/macos-receive-color/'+name));
write('main.rs','include!("production.rs");\ninclude!("contract.rs");\n');
function run(name,exe,args,timeout=30000){
 const startedAt=new Date().toISOString(),r=spawnSync(exe,args,{cwd:process.cwd(),encoding:'utf8',timeout,maxBuffer:4000000,windowsHide:true,env:{...process.env,RUST_BACKTRACE:'0',...(process.platform==='darwin'?{MACOSX_DEPLOYMENT_TARGET:'12.0'}:{})}});
 const result={startedAt,endedAt:new Date().toISOString(),exe,args,exitCode:r.status,signal:r.signal,error:r.error?{code:r.error.code,message:r.error.message}:null,stdout:write(name+'.stdout.log',r.stdout??''),stderr:write(name+'.stderr.log',r.stderr??'')};saveJson(path.join(root,name+'.json'),result);return {result,stdout:r.stdout??'',stderr:r.stderr??''};
}
const version=run('rustc-version',config.rustc.path,['--version','--verbose']);assert.equal(version.result.exitCode,0);assert(version.stdout.includes('rustc 1.99.1'));
let sdk=null;
if(process.platform==='darwin'){
 const detected=run('sdk-path','/usr/bin/xcrun',['--sdk','macosx','--show-sdk-path']);assert.equal(detected.result.exitCode,0);sdk=detected.stdout.trim();assert(fs.statSync(sdk).isDirectory());
 const abi=run('sdk-abi','/usr/bin/xcrun',['--sdk','macosx','clang','-target','arm64-apple-macos12.0','-isysroot',sdk,'-std=c11','-Wall','-Wextra','-Werror','-fsyntax-only',path.join(root,'abi.c')]);assert.equal(abi.result.exitCode,0);
}
const exe=path.join(root,'color-contract'+(process.platform==='win32'?'.exe':'')),args=['--edition=2024','--crate-name','localtake_receive_color_contract','-Dwarnings','-C','opt-level=0','-C','debuginfo=0',path.join(root,'main.rs'),'-o',exe];
// ARM64 macOS requires signed executable pages. Keep the linker's automatic
// local ad-hoc hashes for this isolated test; no identity/certificate is used.
// Normal application/package build scripts still produce unsigned artifacts.
const build=run('compile',config.rustc.path,args,60000);assert.equal(build.result.exitCode,0,build.stderr);
let linkerSignature=null;
if(process.platform==='darwin'){
 const signature=run('linker-signature','/usr/bin/codesign',['--display','--verbose=4',path.resolve(exe)]);
 assert.equal(signature.result.exitCode,0,signature.stderr);assert(signature.stderr.includes('Signature=adhoc')&&signature.stderr.includes('linker-signed'));linkerSignature=signature.result;
}
const runtime=run('contract',path.resolve(exe),[]);assert.equal(runtime.result.exitCode,0,runtime.stderr);const proof=JSON.parse(runtime.stdout);assert.equal(proof.backend,process.platform==='darwin'?'actual-corevideo-synthetic-attachments':'scripted-cf-boundary');
assert.deepEqual([proof.cartesianCases,proof.known,proof.diagnostic,proof.otherBufferChecks,proof.transitions,proof.queries,proof.outstanding],[441,4,437,441,9,2673,0]);assert.equal(proof.copies,proof.releases);assert.equal(proof.videoToolboxDecoded,false);assert.equal(proof.normalApplicationCompiled,false);
saveJson(path.join(root,'proof.json'),proof);
for(const f of inputPins)verifyPin(f);verifyPin(config.rustc);verifyPin(production);
saveJson(path.join(root,'verified.json'),{atUtc:new Date().toISOString(),configuration:filePin(process.argv[2]),snapshot:config.snapshot,rustc:config.rustc,platform:process.platform,sdk,production,fragments:filePin(path.join(root,'fragments.json')),binary:filePin(exe),build:build.result,run:runtime.result,proof:filePin(path.join(root,'proof.json')),linkerSignature,normalApplicationCompiled:false,videoToolboxDecoded:false,deviceSensorOrUiStarted:false,sourceAndLockExact:true,envPinChecked:Boolean(snapshot.env)});
console.log(JSON.stringify({verified:filePin(path.join(root,'verified.json')),proof}));
