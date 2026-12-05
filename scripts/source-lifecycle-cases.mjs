import assert from "node:assert/strict";
import { PerformanceDiagnostics } from "./performance-diagnostics.mjs";

// Native worker/resource lifetime after a single original source fails. Existing
// recovery harness owns the synthetic streams, isolated OPFS and both profiles.
export async function sourceLifecycleCases(api) {
  const { host, guest, start, snapshot, collected, verify, summary } = api;
  for (const browser of [host, guest]) {
    browser.diagnostics = new PerformanceDiagnostics(browser);
    await browser.diagnostics.enable();
  }
  for (const [browser, kind, extension] of [
    [guest, "audio", "wav"],
    [host, "video", "mp4"],
  ]) {
    const id = await start();
    const before = [await snapshot(host), await snapshot(guest)];
    const originalWorkers = new Map(
      [host, guest].map((participant) => [
        participant,
        [...participant.diagnostics.workers.values()].filter((w) => w.active),
      ]),
    );
    await browser.wait(
      "s.recording.status.sources.every(t=>t.segments>=2)",
      "Two durable segments before source write failure",
    );
    const healthyKind = kind === "audio" ? "video" : "audio";
    const healthySaved = await browser.read(
      `s.recording.status.sources.find(t=>t.kind===${JSON.stringify(healthyKind)}).savedSeconds`,
    );
    await browser.act(`globalThis.sourceProbe={disconnects:0};
      globalThis.sourceDisconnect=AudioWorkletNode.prototype.disconnect;
      AudioWorkletNode.prototype.disconnect=function(...args){sourceProbe.disconnects++;return sourceDisconnect.apply(this,args);};`);
    assert.equal(browser.diagnostics.snapshot().activeWorkers, 2);
    for (const worker of browser.diagnostics.workers.values()) {
      if (!worker.active) continue;
      const response = await browser.call(
        "Runtime.evaluate",
        {
          expression: `(()=>{const create=FileSystemFileHandle.prototype.createWritable;
            FileSystemFileHandle.prototype.createWritable=function(...args){
              if(this.name.endsWith(${JSON.stringify("." + extension)})&&/^\\d+_/.test(this.name))
                throw new DOMException('Synthetic source write failure','QuotaExceededError');
              return create.apply(this,args);
            };})()`,
        },
        worker.sessionId,
      );
      assert.equal(response.exceptionDetails, undefined);
    }
    await browser.wait(
      `s.recording?.status.sources.find(t=>t.kind===${JSON.stringify(kind)})?.state==='partial'`,
      "Failed source drained into partial status",
    );
    const until = Date.now() + 10_000;
    while (
      browser.diagnostics.snapshot().activeWorkers !== 1 &&
      Date.now() < until
    )
      await new Promise((resolve) => setTimeout(resolve, 100));
    assert.equal(browser.diagnostics.snapshot().activeWorkers, 1);
    await browser.wait(
      `s.recording.status.sources.some(t=>t.kind===${JSON.stringify(healthyKind)}&&t.state==='recording'&&t.savedSeconds>${healthySaved + 3})`,
      "Healthy source continues committing originals",
    );
    assert.equal(
      await browser.read(
        "s.capture.sources.every(t=>t.track.readyState==='live')",
      ),
      true,
      "A failed original must not stop shared live capture",
    );
    assert.equal(
      await browser.read("sourceProbe.disconnects"),
      kind === "audio" ? 1 : 0,
      "Only a failed audio recorder releases its worklet graph",
    );
    await browser.act(
      "AudioWorkletNode.prototype.disconnect=sourceDisconnect;",
    );
    await host.act("await s.record();");
    await collected(id);
    await verify(id, before, [before[browser === host ? 0 : 1].owner]);
    for (const participant of [host, guest])
      assert.equal(
        originalWorkers.get(participant).filter((w) => w.active).length,
        0,
      );
    const result = `${browser === host ? "host" : "guest"} ${kind} write failure: 2 -> 1 recorder workers while healthy source/live capture continue; partial hashes, collection/re-export and final zero original workers (subsequent readiness probes are separate)`;
    summary.push(result);
    console.log(result);
  }
}

export async function syntheticReplacementDevices(browser) {
  await browser.act(`
    const make=async (kind,id)=>{
      if(id==='unavailable') throw new DOMException('Synthetic device unavailable','NotReadableError');
      let stream, cleanup;
      if(kind==='audio'){
        const context=await s.capture.audioContext(), oscillator=context.createOscillator(), gain=context.createGain(), sink=context.createMediaStreamDestination();
        oscillator.frequency.value=870;gain.gain.value=.04;oscillator.connect(gain);gain.connect(sink);oscillator.start();
        stream=sink.stream;cleanup=()=>{oscillator.stop();gain.disconnect();};
      }else{
        const canvas=document.createElement('canvas');canvas.width=640;canvas.height=360;
        const ctx=canvas.getContext('2d');let frame=0;
        const draw=()=>{ctx.fillStyle=kind==='screen'?'#345e93':'#722e51';ctx.fillRect(0,0,640,360);ctx.fillStyle='#eee';ctx.fillRect((frame++%50)*11,40,40,40);};
        draw();const timer=setInterval(draw,35);stream=canvas.captureStream(30);cleanup=()=>clearInterval(timer);
      }
      const track=stream.getTracks()[0], stop=track.stop.bind(track), settings=track.getSettings.bind(track);
      track.stop=()=>{cleanup();stop();};
      track.getSettings=()=>({...settings(),deviceId:id});
      return stream;
    };
    navigator.mediaDevices.getUserMedia=({video,audio})=>make(video?'video':'audio',(video||audio).deviceId?.exact);
    navigator.mediaDevices.getDisplayMedia=()=>make('screen','own-screen');
  `);
}

export async function sourceChanges({
  host,
  guest,
  start,
  snapshot,
  collected,
  verify,
  summary,
}) {
  await guest.act("s.recordScreen=true;");
  const id = await start();
  const before = [await snapshot(host), await snapshot(guest)];
  const original = await guest.read(
    "s.capture.sources.find(x=>x.kind==='video').id",
  );
  await guest.act("globalThis.activeRecorder=s.recording;");
  await syntheticReplacementDevices(guest);
  await assert.rejects(
    guest.act(
      `await s.switchSource(${JSON.stringify(original)},'unavailable');`,
    ),
    /Synthetic device unavailable/,
  );
  assert.equal(
    await guest.read(
      `s.recording===activeRecorder&&s.capture.sources.some(x=>x.id===${JSON.stringify(original)}&&x.track.readyState==='live')`,
    ),
    true,
  );
  await guest.act("await s.add('audio','extra-audio');");
  await guest.wait(
    "s.recording.status.sources.some(x=>x.trackId===s.capture.sources.find(t=>t.settings.deviceId==='extra-audio')?.id&&x.segments>0)",
    "Added microphone commits segments in the same take",
  );
  const added = await guest.read(
    "s.capture.sources.find(t=>t.settings.deviceId==='extra-audio').id",
  );
  await guest.act(`
    globalThis.replacementHeld=false;
    const Processor=globalThis.MediaStreamTrackProcessor;
    const firstFrame=new Promise(resolve=>{globalThis.releaseReplacement=resolve;});
    globalThis.MediaStreamTrackProcessor=class {
      constructor(options) {
        const {readable}=new Processor(options);
        this.readable=options.track.getSettings().deviceId==='switched-video'
          ? readable.pipeThrough(new TransformStream({async transform(frame,controller){
              globalThis.replacementHeld=true;
              await firstFrame;
              controller.enqueue(frame);
            }}))
          : readable;
      }
    };
    globalThis.sourceSwitch=s.switchSource(${JSON.stringify(original)},'switched-video')
      .finally(()=>{globalThis.MediaStreamTrackProcessor=Processor;});
    void globalThis.sourceSwitch.catch(()=>{});
  `);
  await guest.wait(
    "globalThis.replacementHeld",
    "Replacement first frame held",
  );
  const savedBeforeRelease = await guest.read(
    `s.recording.status.sources.find(x=>x.trackId===${JSON.stringify(original)}).capturedSeconds`,
  );
  await guest.wait(
    `s.recording===activeRecorder && s.capture.sources.some(x=>x.id===${JSON.stringify(original)}&&x.track.readyState==='live') &&
     s.recording.status.sources.some(x=>x.trackId===${JSON.stringify(original)}&&x.state==='recording'&&x.capturedSeconds>${savedBeforeRelease})`,
    "Original camera keeps recording while the replacement has no first frame",
    5000,
  );
  await guest.act(
    "globalThis.releaseReplacement(); await globalThis.sourceSwitch;",
  );
  await guest.wait(
    "s.recording.status.sources.some(x=>x.trackId===s.capture.sources.find(t=>t.settings.deviceId==='switched-video')?.id&&x.segments>0)",
    "Replacement camera commits segments",
  );
  const camera = await guest.read(
    "s.capture.sources.find(t=>t.settings.deviceId==='switched-video').id",
  );
  assert.equal(
    await guest.read(
      `s.capture.sources.find(t=>t.settings.deviceId==='switched-video').slotId===${JSON.stringify(original)}`,
    ),
    true,
  );
  await guest.act(`s.removeSource(${JSON.stringify(added)});await s.screen();`);
  await guest.wait(
    "s.recording.status.sources.some(x=>x.kind==='screen'&&x.segments>0)",
    "Screen added with recording consent commits segments",
  );
  const screen = await guest.read(
    "s.capture.sources.find(t=>t.kind==='screen').id",
  );
  await guest.act("await s.screen();");
  await guest.wait(
    `s.recording===activeRecorder&&s.recording.status.sources.filter(x=>${JSON.stringify([original, added, screen])}.includes(x.trackId)).every(x=>x.state==='saved')`,
    "Detached sources saved and unchanged recorder remains active",
  );
  const after = await snapshot(guest);
  assert(after.segments.some((segment) => segment.trackId === camera));
  assert(after.segments.some((segment) => segment.trackId === screen));
  await host.act("await s.record();");
  await collected(id);
  await verify(id, [before[0], before[1], after], []);
  const stored = await host.read(
    `s.library.find(i=>i.recording.recordingId===${JSON.stringify(id)}&&i.recording.participantId===${JSON.stringify(after.owner)}).recording`,
  );
  assert.equal(stored.trackIds.length, 5);
  assert.deepEqual(
    new Set(stored.trackWindows.map((x) => x.trackId)),
    new Set([original, added, camera, screen]),
  );
  assert(stored.trackWindows.every((x) => x.stopMs > x.startMs));
  const result =
    "Guest adds and removes a microphone and screen, keeps the old camera recording until the replacement's first frame, then delivers five verified tracks in the original take";
  summary.push(result);
  console.log(result);
}
