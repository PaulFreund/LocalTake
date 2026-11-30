// Actual SDK compilation + unchanged product Java with scripted Android APIs,
// then exact output records through Rust planes/Codec. No Android runtime/JNI.
import fs from 'node:fs';import path from 'node:path';import assert from 'node:assert/strict';import {spawnSync} from 'node:child_process';
import {loadJson,saveJson,filePin,verifyPin} from './native-folder-files.mjs';
const [stage,configFile]=process.argv.slice(2),config=loadJson(configFile),source=loadJson(config.snapshot.path);
for(const f of [...source.sources,source.env,source.cargoLock,config.snapshot,config.sdk])verifyPin(f);
assert(/^work\/android-color-runtime-[a-f0-9]{32}$/.test(config.root));
function run(name,command,args,env={}) {
 const result=spawnSync(command,args,{env:{...process.env,...env},encoding:'utf8',windowsHide:true,timeout:60000,maxBuffer:8*1024*1024});
 const prefix=config.root+'/'+name;fs.writeFileSync(prefix+'-stdout.log',result.stdout??'',{flag:'wx'});fs.writeFileSync(prefix+'-stderr.log',result.stderr??'',{flag:'wx'});saveJson(prefix+'-exit.json',{atUtc:new Date().toISOString(),exitCode:result.status,signal:result.signal,error:result.error?String(result.error):null});assert.equal(result.status,0,name);return{stdout:filePin(prefix+'-stdout.log'),stderr:filePin(prefix+'-stderr.log'),exit:filePin(prefix+'-exit.json')};
}
if(stage==='sdk') {
 fs.mkdirSync(config.root);const product=config.root+'/sdk-classes',doubles=config.root+'/doubles-classes';fs.mkdirSync(product);fs.mkdirSync(doubles);
 const productSources=['apps/native/android/src/org/localtake/studio/VideoDecoder.java','apps/native/android/src/org/localtake/studio/VideoDecoderInput.java','tests/android-video-decoder/ColorSdk.java','tests/android-video-decoder/SdkContract.java','tests/android-video-decoder/InputTest.java'];
 const compileSdk=run('javac-sdk','javac',['-J-Xmx256m','--release','8','-g','-classpath',config.sdk.path,'-d',product,...productSources]);
 const constants=run('color-sdk','java',['-Xms16m','-Xmx128m','-cp',product,'org.localtake.studio.ColorSdk']);
 const existingSdk=run('existing-sdk','java',['-Xms16m','-Xmx128m','-cp',product,'org.localtake.studio.SdkContract']);
 const existingInput=run('existing-input','java',['-Xms16m','-Xmx128m','-cp',product,'org.localtake.studio.InputTest']);
 const boundarySources=['tests/android-video-decoder/doubles/android/graphics/Rect.java','tests/android-video-decoder/doubles/android/media/MediaFormat.java','tests/android-video-decoder/doubles/android/media/Image.java','tests/android-video-decoder/doubles/android/media/MediaCodec.java','tests/android-video-decoder/ColorBoundaryTest.java'];
 const compileDoubles=run('javac-doubles','javac',['-J-Xmx256m','--release','8','-g','-cp',[product,config.sdk.path].join(path.delimiter),'-d',doubles,...boundarySources]);
 const boundary=run('java-boundary','java',['-Xms16m','-Xmx128m','-cp',[doubles,product,config.sdk.path].join(path.delimiter),'org.localtake.studio.ColorBoundaryTest',config.root+'/java-fixture.json']);
 const bytecode=run('javap','javap',['-classpath',product,'-c','-p','-s','org.localtake.studio.VideoDecoder','org.localtake.studio.VideoDecoder$Output']);
 assert.match(fs.readFileSync(bytecode.stdout.path,'utf8'),/getOutputFormat:\(I\)Landroid\/media\/MediaFormat;/);
 const fixture=loadJson(config.root+'/java-fixture.json');assert.equal(fixture.records.length,12);assert.equal(fixture.wrongTypesFailClosed,3);assert.equal(fixture.indexedFormatReads,12);assert.equal(fixture.globalFormatReads,1);assert.equal(fixture.imagesClosed,12);assert.equal(fixture.buffersReleased,12);assert(fixture.unchangedProductJavaExecuted&&fixture.androidApiDoubles&&!fixture.androidRuntimeOrJniExecuted);
 const classFiles=['VideoDecoder.class','VideoDecoder$Output.class','VideoDecoderInput.class'].map(name=>filePin(product+'/org/localtake/studio/'+name));
 saveJson(config.root+'/java-result.json',{atUtc:new Date().toISOString(),config:filePin(configFile),source:config.snapshot,sdk:config.sdk,productJava:productSources.slice(0,2).map(filePin),classFiles,compileSdk,constants,existingSdk,existingInput,compileDoubles,boundary,bytecode,fixture:filePin(config.root+'/java-fixture.json'),nativeAndroidOrJniExecuted:false});
 console.log(JSON.stringify({root:config.root,javaProof:filePin(config.root+'/java-result.json'),records:12,wrongTypeCleanup:3}));
} else {
 assert.equal(stage,'native');verifyPin(config.native);verifyPin(config.javaResult);const java=loadJson(config.javaResult.path);verifyPin(java.fixture);
 const native=run('rust',''+config.native.path,['--exact','video_display::android::tests::color_evidence::sdk_java_output_metadata_reaches_rust_planes_and_late_tokens','--ignored','--test-threads=1','--nocapture'],{LOCALTAKE_ANDROID_COLOR_ROOT:config.root});
 const proof=loadJson(config.root+'/rust-proof.json');assert.equal(proof.cases.length,12);assert.equal(proof.normalCodecObserved.length,9);assert.equal(proof.normalCodecReleasedTokens.length,12);assert.equal(proof.normalCodecSkippedBeforePixels,3);assert.equal(proof.normalCodecDropped,1);assert(proof.allAcceptedTimingConsumed&&!proof.androidRuntimeOrJniExecuted);
 saveJson(config.root+'/verified.json',{atUtc:new Date().toISOString(),config:filePin(configFile),source:config.snapshot,native:config.native,javaResult:config.javaResult,javaFixture:java.fixture,rust:native,rustProof:filePin(config.root+'/rust-proof.json'),allSelectedPassed:true,actualSdkCompiled:true,unchangedJavaProductExecutedWithApiDoubles:true,normalRustCodecExecutedWithRecordedSession:true,noAndroidRuntimeJniHardwareOrRtc:true});console.log(JSON.stringify({root:config.root,verified:filePin(config.root+'/verified.json')}));
}
for(const f of [...source.sources,source.env,source.cargoLock])verifyPin(f);
