// Native audio-graph lifetime check with a silent synthetic constant source.
// Keeps the output connected after stop, exposing an accidental active-source
// flag. No microphone/camera access, user profiles or recordings.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { readFile, mkdtemp } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";
import { TestBrowser } from "./browser-test-driver.mjs";

const baselineRevision =
  process.argv[2] || "8de47d6470b13ca8719d21cf38b9d203f3d3f36e";
assert(/^[a-f0-9]{7,40}$/.test(baselineRevision));
const { stdout: before } = await promisify(execFile)("git", [
  "show",
  baselineRevision + ":apps/client/src/recorder/pcm-worklet.js",
]);
const after = await readFile("apps/client/src/recorder/pcm-worklet.js", "utf8");
const instrument = (source, name) =>
  source.replace(
    'registerProcessor("localtake-pcm", LocalTakePcm);',
    `registerProcessor(${JSON.stringify(name)},class extends LocalTakePcm{process(...args){this.port.postMessage({type:'tick'});return super.process(...args);}});`,
  );
const sources = new Map([
  ["/before.js", instrument(before, "before")],
  ["/after.js", instrument(after, "after")],
]);
const server = createServer((request, response) => {
  const script = sources.get(request.url);
  response.setHeader("Content-Type", script ? "text/javascript" : "text/html");
  response.end(
    script || "<!doctype html><title>Isolated worklet lifetime test</title>",
  );
});
const root = await mkdtemp(join(tmpdir(), "localtake-worklet-"));
const browser = new TestBrowser(root, {
  gpu: true,
  normalTimers: true,
  binding:
    "document.title==='Isolated worklet lifetime test'?{capture:true}:null",
});
try {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const origin = `http://127.0.0.1:${server.address().port}`;
  await browser.start();
  await browser.open(origin);
  const results = [];
  for (const name of ["before", "after"]) {
    const sample =
      await browser.act(`const context=new AudioContext({sampleRate:48000});await context.resume();
      await context.audioWorklet.addModule(${JSON.stringify(origin)}+'/'+${JSON.stringify(name)}+'.js');
      const node=new AudioWorkletNode(context,${JSON.stringify(name)},{processorOptions:{channels:1}});
      let ticks=0;const messages=[];node.port.onmessage=({data})=>{if(data.type==='tick')ticks++;};
      const channel=new MessageChannel();channel.port1.onmessage=({data})=>messages.push(data);
      node.port.postMessage({type:'connect',port:channel.port2},[channel.port2]);
      const input=context.createConstantSource();input.offset.value=0.25;
      const silent=context.createGain();silent.gain.value=0;
      input.connect(node);node.connect(silent);silent.connect(context.destination);input.start();
      const deadline=performance.now()+3000;while(ticks<10&&performance.now()<deadline)await new Promise(resolve=>setTimeout(resolve,20));
      node.port.postMessage({type:'stop'});input.disconnect();input.stop();
      await new Promise(resolve=>setTimeout(resolve,200));const start=ticks;
      await new Promise(resolve=>setTimeout(resolve,400));const afterStop=ticks-start;
      const pcm=messages.filter(m=>m.type==='pcm');
      const sample={afterStop,ticks,state:context.state,currentTime:context.currentTime,messageTypes:messages.map(m=>m.type),ended:messages.some(m=>m.type==='end'),pcmFrames:pcm.reduce((n,m)=>n+m.frames,0),samplePreserved:pcm.some(m=>new Float32Array(m.buffer,0,m.frames).some(x=>x===0.25))};
      node.port.postMessage({type:'dispose'});node.disconnect();silent.disconnect();node.port.close();channel.port1.close();await context.close();return sample;`);
    assert(
      sample.ended && sample.pcmFrames > 0 && sample.samplePreserved,
      "Final synthetic PCM was lost: " + JSON.stringify(sample),
    );
    results.push({ version: name, ...sample });
  }
  assert(
    results[0].afterStop > 0,
    "Original worklet did not reproduce active-source processing",
  );
  assert.equal(
    results[1].afterStop,
    0,
    "Stopped worklet still processes after input detaches",
  );
  assert.deepEqual(browser.failures, []);
  console.log(
    JSON.stringify({
      browser: browser.version,
      baselineRevision,
      observationMs: 400,
      results,
      unhandledOrCsp: 0,
    }),
  );
} finally {
  await browser.stop();
  await new Promise((resolve) => server.close(resolve));
  console.log("Disposable synthetic profile retained: " + root);
}
