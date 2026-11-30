import {execFile as callbackExecFile} from 'node:child_process';
import {promisify} from 'node:util';
import {readFile,realpath} from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const execFile=promisify(callbackExecFile);
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const modes=new Set(['read','replace','commit','compose','finish','burst','batch']);

/** Connect only to an explicitly isolated LocalTake AVD, never a physical device. */
export async function openInputProbe(deviceFile) {
  const device=JSON.parse(await readFile(deviceFile,'utf8'));
  assert(/^LocalTake(?:Task155|Test)_[a-f0-9]{32}$/.test(device.avdName),'Not a LocalTake test AVD');
  assert(/^emulator-\d+$/.test(device.serial),'A physical device is not accepted');
  const work=(await realpath(path.join(root,'work'))).toLowerCase()+path.sep;
  for(const key of ['directory','avdHome','avdPath']) {
    assert((await realpath(device[key])).toLowerCase().startsWith(work),'AVD must be in project work');
  }
  const adbPath=path.join(device.sdk,'platform-tools',process.platform==='win32'?'adb.exe':'adb');
  const adb=async(...args)=>(await execFile(adbPath,['-s',device.serial,...args],{timeout:30000,maxBuffer:2*1024*1024,windowsHide:true})).stdout;
  const name=(await adb('emu','avd','name')).trim().split(/\r?\n/)[0].trim();
  assert.equal(name,device.avdName,'Refusing to use another emulator');
  return async(mode,text='')=>{
    assert(modes.has(mode),'Unknown input probe mode');
    assert(text.length<=4096,'Probe text exceeds limit');
    const encoded=Buffer.from(text,'utf8').toString('base64');
    const answer=await adb('shell','am','broadcast','-n','org.localtake.inputprobe/.ProbeReceiver','--es','mode',mode,'--es','text64',encoded||"''");
    const match=answer.match(/data="(\{.*\})"/s);
    assert(match,answer);
    const result=JSON.parse(match[1]);
    assert(result.ok,JSON.stringify(result));
    return result;
  };
}

/** Observe an expected IME value remaining stable; application acceptance is checked separately. */
export async function waitForInputText(probe,expected,{timeoutMs=20000,stableMs=2000,intervalMs=250}={}) {
  assert(timeoutMs>=stableMs&&stableMs>=500&&intervalMs>=100,'Invalid observation interval');
  const started=performance.now();
  let previous,changedAt=started;
  const samples=[];
  while(performance.now()-started<timeoutMs) {
    const result=await probe('read');
    assert(typeof result.before==='string'&&typeof result.after==='string','Editor did not return text');
    const text=result.before+result.selected+result.after;
    const now=performance.now();
    if(text!==previous) { previous=text; changedAt=now; }
    samples.push({elapsedMs:Math.round(now-started),text});
    if(text===expected&&now-changedAt>=stableMs) return {expected,stableMs,samples,elapsedMs:Math.round(now-started)};
    await new Promise(resolve=>setTimeout(resolve,intervalMs));
  }
  const error=new Error('Expected IME text did not stabilize within the observation window');
  error.observation={expected,stableMs,samples,elapsedMs:Math.round(performance.now()-started)};
  throw error;
}
if(process.argv[1]&&path.resolve(process.argv[1])===fileURLToPath(import.meta.url)) {
  const [deviceFile,mode,text]=process.argv.slice(2);
  if(!deviceFile||!modes.has(mode)) throw new Error('Usage: node scripts/native-android-input.mjs DEVICE_JSON MODE [SYNTHETIC_TEXT]');
  console.log(JSON.stringify(await (await openInputProbe(deviceFile))(mode,text??'')));
}
