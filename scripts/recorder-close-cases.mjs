import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";
import { PerformanceDiagnostics } from "./performance-diagnostics.mjs";

// The caller owns a fresh browser profile, local module server and output files.
// Real recorder workers/OPFS are used; only one close promise is delayed. This
// models a pending provider, not native disk speed or physical-device capture.
export async function recorderCloseCases({ browser, url, save }) {
  const results = [];
  for (const specification of [
    { name: "video-short", kind: "video", suffix: ".mp4", holdMs: 2500 },
    {
      name: "audio-short",
      kind: "audio",
      suffix: ".segment.json",
      holdMs: 2500,
    },
    { name: "video-sustained", kind: "video", suffix: ".mp4", holdMs: 12000 },
    {
      name: "audio-sustained",
      kind: "audio",
      suffix: ".segment.json",
      holdMs: 12000,
    },
  ]) {
    await browser.open(url);
    const diagnostics = new PerformanceDiagnostics(browser);
    await diagnostics.enable();
    const events = [];
    const listener = (raw) => {
      const event = JSON.parse(raw.data);
      if (
        event.method === "Runtime.bindingCalled" &&
        event.params.name === "reportRecorderClose" &&
        diagnostics.workers.has(event.sessionId)
      ) {
        assert(events.length < 100);
        events.push({
          sessionId: event.sessionId,
          ...JSON.parse(event.params.payload),
        });
      }
    };
    browser.socket.addEventListener("message", listener);
    const wait = async (predicate, label, timeout = 45000) => {
      const deadline = Date.now() + timeout;
      while (Date.now() < deadline) {
        if (await predicate()) return;
        await delay(100);
      }
      throw Error(
        `${specification.name}: ${label}: ${JSON.stringify(await browser.read("cp.snapshot()"))}`,
      );
    };
    try {
      await browser.act(`
        const [{RecordingSession},{LocalStore},{SessionClock}]=await Promise.all([
          import('/src/recorder/session.ts'),import('/src/storage/store.ts'),import('/src/core/clock.ts')]);
        globalThis.cp={workers:[],events:[],errors:[],sequence:0,rootName:'close-probe-'+crypto.randomUUID()};
        cp.root=await(await navigator.storage.getDirectory()).getDirectoryHandle(cp.rootName,{create:true});
        cp.store=new LocalStore(cp.root);
        cp.context=new AudioContext({sampleRate:48000});await cp.context.resume();
        cp.canvas=document.createElement('canvas');cp.canvas.width=1280;cp.canvas.height=720;
        cp.paint=cp.canvas.getContext('2d');cp.video=cp.canvas.captureStream(0);cp.videoTrack=cp.video.getVideoTracks()[0];
        cp.destination=cp.context.createMediaStreamDestination();cp.destination.channelCount=2;
        cp.oscillator=cp.context.createOscillator();cp.gain=cp.context.createGain();cp.gain.gain.value=.04;
        cp.oscillator.connect(cp.gain);cp.gain.connect(cp.destination);cp.oscillator.start();
        cp.audioTrack=cp.destination.stream.getAudioTracks()[0];
        cp.sources=[{id:crypto.randomUUID(),kind:'video',label:'Generated 720p canvas',stream:cp.video,
          track:cp.videoTrack,synthetic:true,encoderPreference:'prefer-software'},
          {id:crypto.randomUUID(),kind:'audio',label:'Generated stereo tone',stream:cp.destination.stream,
          track:cp.audioTrack,synthetic:true}];
        cp.snapshot=()=>({at:performance.timeOrigin+performance.now(),status:cp.session.status,
          performance:Object.fromEntries(cp.session.performance),errors:cp.errors,events:cp.events,
          workers:cp.workers.map(w=>({kind:w.kind,ended:w.ended})),
          tracks:cp.sources.map(s=>({kind:s.kind,state:s.track.readyState,settings:s.track.getSettings()}))});
        const NativeWorker=globalThis.Worker;
        globalThis.Worker=class extends NativeWorker{
          constructor(...args){super(...args);this.kind=cp.sources[cp.workers.length].kind;this.ended=false;cp.workers.push(this);
            this.addEventListener('message',({data})=>{
              if(data.type==='progress'&&data.status.error||data.type==='finished'||data.type==='diagnostic')
                cp.events.push({kind:this.kind,type:data.type,stage:data.stage,status:data.status,at:performance.timeOrigin+performance.now()});
            });}
          terminate(){this.ended=true;cp.events.push({kind:this.kind,type:'terminate',at:performance.timeOrigin+performance.now()});return super.terminate();}
        };
        cp.session=new RecordingSession(cp.store,Object.assign(new EventTarget(),{audioContext:async()=>cp.context}),
          new SessionClock(),cp.sources,crypto.randomUUID(),crypto.randomUUID(),'Synthetic delayed close','720');
        cp.session.addEventListener('error',event=>cp.errors.push({message:event.detail,at:performance.timeOrigin+performance.now()}));
        try{await cp.session.start();}finally{globalThis.Worker=NativeWorker;}
        cp.timer=setInterval(()=>{cp.paint.fillStyle=cp.sequence++%2?'#314159':'#173141';cp.paint.fillRect(0,0,1280,720);
          cp.paint.fillStyle='#fff';cp.paint.fillRect(cp.sequence%1200,20,60,60);cp.videoTrack.requestFrame();},1000/30);
      `);
      await wait(
        () =>
          browser.read(
            "cp.session.status.sources.length===2&&cp.session.status.sources.every(s=>s.segments>=2)",
          ),
        "two verified segments per source",
        60000,
      );
      const before =
        await browser.act(`const inventory=await cp.store.scan(cp.session.meta.recordingId,cp.session.meta.participantId);
        return {meta:cp.session.meta,rootName:cp.rootName,inventory,snapshot:cp.snapshot()};`);
      assert.equal(before.inventory.tracks.length, 2);
      const video = before.inventory.tracks.find(
        (track) => track.kind === "video",
      );
      const audio = before.inventory.tracks.find(
        (track) => track.kind === "audio",
      );
      assert.equal(video.width, 1280);
      assert.equal(video.height, 720);
      assert.equal(video.frameRate, 30);
      assert.equal(video.bitrate, 8_000_000);
      assert.equal(audio.sampleRate, 48000);
      assert.equal(audio.channels, 2);
      const workers = [...diagnostics.workers.values()].filter(
        (worker) => worker.active,
      );
      assert.equal(workers.length, 2);
      for (const worker of workers) {
        await browser.call("Runtime.enable", {}, worker.sessionId);
        await browser.call(
          "Runtime.addBinding",
          { name: "reportRecorderClose" },
          worker.sessionId,
        );
        const injected = await browser.call(
          "Runtime.evaluate",
          {
            expression: `(()=>{
          const spec=${JSON.stringify(specification)},targetEpoch=${JSON.stringify(before.inventory.tracks.find((track) => track.kind === specification.kind).epochId)};
          const create=FileSystemFileHandle.prototype.createWritable,getFile=FileSystemDirectoryHandle.prototype.getFileHandle,eligible=new WeakSet();
          FileSystemDirectoryHandle.prototype.getFileHandle=async function(...args){
            const file=await getFile.apply(this,args);if(this.name===targetEpoch)eligible.add(file);return file;
          };
          const probe=globalThis.recorderCloseProbe={armed:true,encodeCalls:0,maxEncoderQueue:0};
          const now=()=>performance.timeOrigin+performance.now();
          const report=value=>reportRecorderClose(JSON.stringify({...value,at:now(),encodeCalls:probe.encodeCalls,maxEncoderQueue:probe.maxEncoderQueue}));
          const encode=VideoEncoder.prototype.encode,flush=VideoEncoder.prototype.flush;
          VideoEncoder.prototype.encode=function(...args){probe.encodeCalls++;probe.maxEncoderQueue=Math.max(probe.maxEncoderQueue,this.encodeQueueSize);return encode.apply(this,args);};
          VideoEncoder.prototype.flush=async function(...args){report({type:'encoder-flush-begin'});try{return await flush.apply(this,args);}finally{report({type:'encoder-flush-end'});}};
          FileSystemFileHandle.prototype.createWritable=async function(...args){
            const stream=await create.apply(this,args);
            if(probe.armed&&eligible.has(this)&&this.name.endsWith(spec.suffix)&&/^\\d+_/.test(this.name)){
              probe.armed=false;const name=this.name,close=stream.close;
              stream.close=async function(...closeArgs){
                report({type:'hold-begin',name,holdMs:spec.holdMs});
                await new Promise(resolve=>setTimeout(resolve,spec.holdMs));
                report({type:'native-close-begin',name});
                try{const result=await close.apply(this,closeArgs);report({type:'native-close-end',name});return result;}
                catch(error){report({type:'native-close-error',name,message:String(error)});throw error;}
              };
            }
            return stream;
          };return true;
        })()`,
            returnByValue: true,
          },
          worker.sessionId,
        );
        assert.equal(injected.exceptionDetails, undefined);
        assert.equal(injected.result.value, true);
      }
      await wait(
        () => events.some((event) => event.type === "hold-begin"),
        "controlled close hold began",
      );
      const held = await browser.read("cp.snapshot()");
      const sustained = specification.holdMs > 8000;
      let failedWhileHeld = null;
      if (sustained) {
        await wait(
          () =>
            browser.read(
              `Boolean(cp.session.status.sources.find(s=>s.kind===${JSON.stringify(specification.kind)})?.error)`,
            ),
          "source reports backlog before close release",
        );
        failedWhileHeld = await browser.read("cp.snapshot()");
        assert(
          !events.some((event) => event.type === "native-close-begin"),
          "failure must precede controlled release",
        );
        const affected = failedWhileHeld.status.sources.find(
          (source) => source.kind === specification.kind,
        );
        assert.match(
          affected.error,
          /mehr als acht Sekunden Rückstand beim Sichern/,
        );
        assert.equal(affected.state, "partial");
        assert(
          failedWhileHeld.workers.every((worker) => !worker.ended),
          "pending close is drained before worker termination",
        );
        assert.equal(failedWhileHeld.errors.length, 1);
        const metric = failedWhileHeld.performance[affected.trackId];
        assert(
          metric.ioStage.endsWith(
            `${events.find((event) => event.type === "hold-begin").name}: Schließen`,
          ),
        );
      }
      await wait(
        () => events.some((event) => event.type === "native-close-end"),
        "delayed native close finished",
      );
      const closeEvents = events.filter((event) =>
        /^(hold|native-close)/.test(event.type),
      );
      assert.deepEqual(
        closeEvents.map((event) => event.type),
        ["hold-begin", "native-close-begin", "native-close-end"],
      );
      assert(
        closeEvents[1].at - closeEvents[0].at >= specification.holdMs - 20,
      );
      const healthyKind = specification.kind === "video" ? "audio" : "video";
      const healthyBefore = before.snapshot.status.sources.find(
        (source) => source.kind === healthyKind,
      ).savedSeconds;
      const affectedBefore = before.snapshot.status.sources.find(
        (source) => source.kind === specification.kind,
      ).segments;
      await wait(
        () =>
          browser.read(`cp.session.status.sources.find(s=>s.kind===${JSON.stringify(healthyKind)}).savedSeconds>${healthyBefore + 4}&&
        cp.session.status.sources.find(s=>s.kind===${JSON.stringify(specification.kind)}).segments>${affectedBefore}&&
        ${sustained ? `cp.workers.find(w=>w.kind===${JSON.stringify(specification.kind)}).ended` : "cp.session.status.sources.every(s=>!s.error)"}`),
        "drain/catch-up and healthy source advancement",
      );
      const recovered = await browser.read("cp.snapshot()");
      assert.equal(recovered.status.state, "recording");
      assert(recovered.tracks.every((track) => track.state === "live"));
      assert.equal(recovered.errors.length, sustained ? 1 : 0);
      if (!sustained)
        assert(recovered.workers.every((worker) => !worker.ended));
      else
        assert(
          !recovered.workers.find((worker) => worker.kind === healthyKind)
            .ended,
        );
      const final =
        await browser.act(`await cp.session.stop();clearInterval(cp.timer);
        const inventory=await cp.store.scan(cp.session.meta.recordingId,cp.session.meta.participantId),hashes=[];
        for(const segment of inventory.segments){const bytes=await cp.store.segmentBytes(segment);
          const hash=[...new Uint8Array(await crypto.subtle.digest('SHA-256',bytes))].map(v=>v.toString(16).padStart(2,'0')).join('');
          hashes.push({trackId:segment.trackId,sequence:segment.sequence,sha256:hash,expected:segment.sha256});}
        return {snapshot:cp.snapshot(),inventory,hashes};`);
      assert.equal(
        final.snapshot.status.state,
        sustained ? "partial" : "saved",
      );
      assert.equal(final.inventory.complete, !sustained);
      assert(final.snapshot.workers.every((worker) => worker.ended));
      assert(final.snapshot.tracks.every((track) => track.state === "live"));
      for (const hash of final.hashes) assert.equal(hash.sha256, hash.expected);
      for (const segment of before.inventory.segments)
        assert(
          final.inventory.segments.some(
            (current) =>
              current.trackId === segment.trackId &&
              current.sequence === segment.sequence &&
              current.epochId === segment.epochId &&
              current.sha256 === segment.sha256,
          ),
        );
      await browser.act(
        `cp.oscillator.stop();cp.videoTrack.stop();cp.audioTrack.stop();await cp.context.close();`,
      );
      await browser.open(url);
      const reopened =
        await browser.act(`const {LocalStore}=await import('/src/storage/store.ts');
        const root=await(await navigator.storage.getDirectory()).getDirectoryHandle(${JSON.stringify(before.rootName)});
        return new LocalStore(root).scan(${JSON.stringify(before.meta.recordingId)},${JSON.stringify(before.meta.participantId)});`);
      assert.equal(reopened.complete, !sustained);
      assert.equal(reopened.recording.recordingId, before.meta.recordingId);
      assert.equal(reopened.recording.participantId, before.meta.participantId);
      assert.deepEqual(reopened.segments, final.inventory.segments);
      assert.equal(workers.filter((worker) => worker.active).length, 0);
      const result = {
        specification,
        before,
        held,
        failedWhileHeld,
        recovered,
        final,
        reopened,
        events,
        injectedHoldMs: closeEvents[1].at - closeEvents[0].at,
        actualNativeCloseMs: closeEvents[2].at - closeEvents[1].at,
        firstErrorAfterHoldMs: failedWhileHeld
          ? failedWhileHeld.errors[0].at - closeEvents[0].at
          : null,
        finalVerifiedSegments: final.inventory.segments.length,
        allHashesVerified: true,
        previousReceiptsPreserved: true,
        freshPageIdentityAndSegmentsPreserved: true,
        allOriginalWorkersEnded: true,
      };
      save(`${specification.name}.json`, result);
      results.push({
        ...specification,
        injectedHoldMs: result.injectedHoldMs,
        actualNativeCloseMs: result.actualNativeCloseMs,
        firstErrorAfterHoldMs: result.firstErrorAfterHoldMs,
        finalVerifiedSegments: result.finalVerifiedSegments,
        state: final.snapshot.status.state,
        allHashesVerified: true,
        previousReceiptsPreserved: true,
        freshPageIdentityAndSegmentsPreserved: true,
        allOriginalWorkersEnded: true,
      });
      console.log(
        JSON.stringify({
          phase: "recorder-close-case-passed",
          ...results.at(-1),
        }),
      );
    } catch (error) {
      save(`${specification.name}-failure.json`, {
        specification,
        events,
        snapshot: await browser
          .read("globalThis.cp?.snapshot()")
          .catch(() => null),
        error: String(error.stack ?? error),
      });
      throw error;
    } finally {
      await browser
        .act(
          `if(globalThis.cp){clearInterval(cp.timer);await cp.session?.stop().catch(()=>{});
        try{cp.oscillator?.stop();}catch{}cp.videoTrack?.stop();cp.audioTrack?.stop();await cp.context?.close().catch(()=>{});}`,
        )
        .catch(() => {});
      browser.socket.removeEventListener("message", listener);
    }
  }
  return results;
}
