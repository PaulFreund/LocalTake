import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";

// Actual StudioRuntime.probe, RecordingSession, worker, WebCodecs and OPFS.
// Constructor maintenance is disabled for the unrelated exported singleton;
// the explicit runtime fixture owns generated streams and no coordinator.
export async function recorderReadinessCases({ browser, url, mode, save }) {
  assert(["baseline", "positive"].includes(mode));
  const cases =
    mode === "baseline"
      ? [
          {
            name: "video-slow-baseline",
            suffix: ".mp4",
            kind: "video",
            delayMs: 3000,
            repeat: true,
          },
        ]
      : [
          {
            name: "fast",
            suffix: ".mp4",
            kind: "video",
            delayMs: 0,
            repeat: false,
          },
          {
            name: "video-transient",
            suffix: ".mp4",
            kind: "video",
            delayMs: 2500,
            repeat: false,
          },
          {
            name: "video-long-transient",
            suffix: ".mp4",
            kind: "video",
            delayMs: 5000,
            repeat: false,
            expectedReady: false,
          },
          {
            name: "video-slow",
            suffix: ".mp4",
            kind: "video",
            delayMs: 3000,
            repeat: true,
          },
          {
            name: "audio-slow",
            suffix: ".wav",
            kind: "audio",
            delayMs: 3000,
            repeat: true,
          },
        ];
  const results = [];
  for (const specification of cases) {
    await browser.open(url);
    const workers = new Map(),
      pending = new Set(),
      workerErrors = [],
      io = [];
    const injection = `(()=>{
      const spec=${JSON.stringify(specification)},create=FileSystemFileHandle.prototype.createWritable;
      let used=false,sequence=0;
      const report=value=>reportReadinessClose(JSON.stringify({...value,at:performance.timeOrigin+performance.now()}));
      FileSystemFileHandle.prototype.createWritable=async function(...args){
        const stream=await create.apply(this,args);
        if(spec.delayMs&&(!used||spec.repeat)&&this.name.endsWith(spec.suffix)&&/^\\d+_/.test(this.name)){
          used=true;const name=this.name,close=stream.close,index=sequence++;
          stream.close=async function(...closeArgs){
            report({type:'hold',name,index,delayMs:spec.delayMs});
            await new Promise(resolve=>setTimeout(resolve,spec.delayMs));report({type:'native-begin',name,index});
            const result=await close.apply(this,closeArgs);report({type:'native-end',name,index});return result;
          };
        }
        return stream;
      };return true;
    })()`;
    const listener = (raw) => {
      const event = JSON.parse(raw.data);
      if (
        event.method === "Target.attachedToTarget" &&
        event.params.targetInfo.type === "worker"
      ) {
        const worker = { sessionId: event.params.sessionId, active: true };
        workers.set(worker.sessionId, worker);
        const operation = (async () => {
          try {
            await browser.call("Runtime.enable", {}, worker.sessionId);
            await browser.call(
              "Runtime.addBinding",
              { name: "reportReadinessClose" },
              worker.sessionId,
            );
            const response = await browser.call(
              "Runtime.evaluate",
              { expression: injection, returnByValue: true },
              worker.sessionId,
            );
            assert.equal(response.exceptionDetails, undefined);
            assert.equal(response.result.value, true);
          } catch (error) {
            workerErrors.push(String(error.stack ?? error));
          } finally {
            await browser
              .call("Runtime.runIfWaitingForDebugger", {}, worker.sessionId)
              .catch((error) => workerErrors.push(String(error)));
          }
        })().finally(() => pending.delete(operation));
        pending.add(operation);
      } else if (event.method === "Target.detachedFromTarget") {
        const worker = workers.get(event.params.sessionId);
        if (worker) worker.active = false;
      } else if (
        event.method === "Runtime.bindingCalled" &&
        event.params.name === "reportReadinessClose" &&
        workers.has(event.sessionId)
      ) {
        assert(io.length < 512);
        io.push({
          sessionId: event.sessionId,
          ...JSON.parse(event.params.payload),
        });
      }
    };
    browser.socket.addEventListener("message", listener);
    await browser.call(
      "Target.setAutoAttach",
      {
        autoAttach: true,
        waitForDebuggerOnStart: false,
        flatten: true,
        filter: [{ type: "worker" }, { exclude: true }],
      },
      browser.session,
    );
    const wait = async (expression, label, timeout = 60000) => {
      const deadline = Date.now() + timeout;
      while (Date.now() < deadline) {
        assert.deepEqual(workerErrors, []);
        if (await browser.read(expression)) return;
        await delay(100);
      }
      throw Error(
        `${specification.name}: ${label}: ${JSON.stringify(await browser.read("rp.snapshot()"))}`,
      );
    };
    try {
      await browser.act(`
        const nativeInterval=globalThis.setInterval;let disabledConstructorIntervals=0,StudioRuntime;
        try{globalThis.setInterval=()=>{disabledConstructorIntervals++;return 0;};
          ({StudioRuntime}=await import('/src/core/runtime.ts'));}
        finally{globalThis.setInterval=nativeInterval;}
        const [{RecordingSession},{LocalStore},{SessionClock}]=await Promise.all([
          import('/src/recorder/session.ts'),import('/src/storage/store.ts'),import('/src/core/clock.ts')]);
        const clone=value=>JSON.parse(JSON.stringify(value));
        globalThis.rp={workers:[],events:[],phaseSnapshots:[],scans:[],presence:[],diagnostics:[],disabledConstructorIntervals,
          sequence:0,rootName:'readiness-'+crypto.randomUUID(),probeDone:false};
        rp.root=await(await navigator.storage.getDirectory()).getDirectoryHandle(rp.rootName,{create:true});rp.store=new LocalStore(rp.root);
        rp.context=new AudioContext({sampleRate:48000});await rp.context.resume();
        rp.canvas=document.createElement('canvas');rp.canvas.width=1280;rp.canvas.height=720;rp.paint=rp.canvas.getContext('2d');
        rp.video=rp.canvas.captureStream(0);rp.videoTrack=rp.video.getVideoTracks()[0];
        rp.destination=rp.context.createMediaStreamDestination();rp.destination.channelCount=2;
        rp.oscillator=rp.context.createOscillator();rp.gain=rp.context.createGain();rp.gain.gain.value=.04;
        rp.oscillator.connect(rp.gain);rp.gain.connect(rp.destination);rp.oscillator.start();rp.audioTrack=rp.destination.stream.getAudioTracks()[0];
        rp.sources=[{id:crypto.randomUUID(),kind:'video',label:'Generated 720p',stream:rp.video,track:rp.videoTrack,
          synthetic:true,encoderPreference:'prefer-software'},
          {id:crypto.randomUUID(),kind:'audio',label:'Generated stereo',stream:rp.destination.stream,track:rp.audioTrack,synthetic:true}];
        rp.capture=Object.assign(new EventTarget(),{sources:rp.sources,audioContext:async()=>rp.context,micMuted:false,camMuted:false});
        rp.clock=new SessionClock();
        const NativeWorker=globalThis.Worker;rp.NativeWorker=NativeWorker;
        globalThis.Worker=class extends NativeWorker{
          constructor(...args){super(...args);this.ended=false;rp.workers.push(this);this.addEventListener('message',({data})=>{
            if(data.type==='finished'||data.type==='progress'&&data.status.error)
              rp.events.push({type:data.type,kind:this.kind,purpose:this.purpose,status:clone(data.status),at:performance.timeOrigin+performance.now()});
          });}
          postMessage(message,...args){if(message.type==='init'){this.kind=message.track.kind;this.purpose=message.recording.purpose;
            this.recordingId=message.recording.recordingId;}return super.postMessage(message,...args);}
          terminate(){this.ended=true;return super.terminate();}
        };
        const scan=LocalStore.prototype.scan;
        LocalStore.prototype.scan=async function(...args){const result=await scan.apply(this,args);if(this.area==='temp')rp.scans.push(clone(result));return result;};
        rp.studio=Object.assign(Object.create(StudioRuntime.prototype),{
          revision:0,store:rp.store,storageKind:'diagnostic',storageWritable:true,storageChoosing:false,directoryToReconnect:null,
          capture:rp.capture,room:{credentials:null,state:null,clock:rp.clock,connected:true,send:message=>rp.presence.push(clone(message))},
          mesh:{paused:false},ownerId:crypto.randomUUID(),name:'Synthetic readiness',quality:'720',recordScreen:true,
          transfer:{transfers:new Map()},sync:{items:[],status:{pending:0}},library:[],manifests:[],recording:null,lastRecording:null,
          pendingStart:false,openingDefaults:false,busy:'',archiveWriting:false,exportPending:false,archiveError:'',
          checkRevision:0,probePassed:false,armed:false,probing:false,probeOperation:null,cleanupLimitedProbeRevision:-1,
          readinessError:'',diagnostics:{record:(scope,event,detail)=>rp.diagnostics.push({scope,event,detail:clone(detail??{}),at:performance.timeOrigin+performance.now()})},
          changed:()=>{if(rp.studio?.probePhase==='stopping'&&!rp.endOfWindow){rp.endOfWindow=clone({at:performance.timeOrigin+performance.now(),
            status:rp.studio.currentProbe.status,performance:Object.fromEntries(rp.studio.currentProbe.performance)});}},
        });
        rp.snapshot=()=>clone({at:performance.timeOrigin+performance.now(),probeDone:rp.probeDone,probePassed:rp.studio.probePassed,
          armed:rp.studio.armed,readinessReason:rp.studio.readinessReason,startBlocked:rp.studio.startBlocked,
          phase:rp.studio.probePhase,lastProbeSnapshot:rp.studio.lastProbeSnapshot,endOfWindow:rp.endOfWindow,
          workers:rp.workers.map(w=>({kind:w.kind,purpose:w.purpose,recordingId:w.recordingId,ended:w.ended})),
          longStatus:rp.long?.status,longErrors:rp.longErrors,presence:rp.presence,
          tracks:rp.sources.map(s=>({kind:s.kind,state:s.track.readyState,settings:s.track.getSettings()}))});
        rp.timer=setInterval(()=>{rp.paint.fillStyle=rp.sequence++%2?'#314159':'#173141';rp.paint.fillRect(0,0,1280,720);
          rp.paint.fillStyle='#fff';rp.paint.fillRect(rp.sequence%1200,30,60,60);rp.videoTrack.requestFrame();},1000/30);
        rp.probePromise=rp.studio.probe().then(()=>rp.probeDone=true).catch(error=>{rp.probeFatal=String(error.stack??error);rp.probeDone=true;});
        rp.startLong=async()=>{rp.longErrors=[];rp.long=new RecordingSession(rp.store,rp.capture,rp.clock,rp.sources,
          crypto.randomUUID(),rp.studio.ownerId,'Synthetic sustained comparison','720',{purpose:'recording'});
          rp.long.addEventListener('error',event=>rp.longErrors.push({message:event.detail,at:performance.timeOrigin+performance.now()}));await rp.long.start();};
      `);
      await wait("rp.probeDone", "actual six-second runtime probe completed");
      await Promise.allSettled(pending);
      assert.deepEqual(workerErrors, []);
      const probe = await browser.act(
        `if(rp.probeFatal)throw Error(rp.probeFatal);return {snapshot:rp.snapshot(),scans:rp.scans,diagnostics:rp.diagnostics,rootName:rp.rootName};`,
      );
      const expectedReady =
        mode === "baseline" ||
        (specification.expectedReady ?? !specification.repeat);
      assert.equal(probe.snapshot.probePassed, expectedReady);
      // Paul 30.11.: a passed check makes the person ready to record; there is
      // no separate consent switch any more (opting out stays possible).
      assert.equal(probe.snapshot.armed, expectedReady);
      assert.equal(
        probe.snapshot.readinessReason ===
          "Bereit zur Aufnahme – Geräte und Aufnahmeordner geprüft.",
        expectedReady,
      );
      assert.equal(probe.snapshot.startBlocked === "", expectedReady);
      assert(probe.snapshot.endOfWindow);
      assert.equal(probe.snapshot.workers.length, 2);
      assert(probe.snapshot.workers.every((w) => w.ended));
      assert(probe.snapshot.tracks.every((t) => t.state === "live"));
      assert.equal(probe.scans.length, 1);
      assert.equal(probe.scans[0].complete, true);
      const track = probe.scans[0].tracks.find(
        (t) => t.kind === specification.kind,
      );
      const preStop = probe.snapshot.endOfWindow.status.sources.find(
        (s) => s.kind === specification.kind,
      );
      const holds = io.filter((event) => event.type === "hold");
      if (specification.delayMs) {
        assert(holds.length >= (specification.repeat ? 2 : 1));
        assert(holds[0].name.startsWith("000000_"));
        for (const hold of holds)
          assert(
            io.some(
              (event) =>
                event.type === "native-end" &&
                event.sessionId === hold.sessionId &&
                event.index === hold.index,
            ),
          );
      } else assert.equal(holds.length, 0);
      if (mode === "baseline" || !expectedReady) assert(preStop.segments < 2);
      else assert(preStop.segments >= 2);
      assert.equal(
        probe.scans[0].tracks.find((t) => t.kind === "video").width,
        1280,
      );
      assert.equal(
        probe.scans[0].tracks.find((t) => t.kind === "video").height,
        720,
      );
      assert.equal(
        probe.scans[0].tracks.find((t) => t.kind === "audio").sampleRate,
        48000,
      );
      assert.equal(
        probe.scans[0].tracks.find((t) => t.kind === "audio").channels,
        2,
      );
      assert.equal(probe.scans[0].recording.purpose, "check");
      const checkRemoved = await browser.act(
        `const temp=await rp.root.getDirectoryHandle('temp');try{await temp.getDirectoryHandle(rp.scans[0].recording.recordingId);return false;}
          catch(error){if(error.name!=='NotFoundError')throw error;return true;}`,
      );
      assert(checkRemoved);
      if (!expectedReady)
        assert.match(
          probe.snapshot.readinessReason,
          /Gerätecheck fehlgeschlagen/,
        );
      let sustained = null;
      if (mode === "baseline") {
        await browser.act("await rp.startLong();");
        await wait(
          "rp.long.status.sources.length===2&&rp.long.status.sources.every(s=>s.segments>=2)",
          "verified prefix during longer recording",
        );
        const before = await browser.act(
          "return {inventory:await rp.store.scan(rp.long.meta.recordingId,rp.long.meta.participantId),snapshot:rp.snapshot()};",
        );
        await wait(
          "Boolean(rp.long.status.sources.find(s=>s.kind==='video')?.error)",
          "longer capture hits unchanged backlog guard",
        );
        const failure = await browser.read("rp.snapshot()");
        assert.match(
          failure.longStatus.sources.find((s) => s.kind === "video").error,
          /mehr als acht Sekunden Rückstand/,
        );
        assert.equal(failure.longStatus.state, "recording");
        assert(failure.tracks.every((t) => t.state === "live"));
        await wait(
          "rp.workers.filter(w=>w.purpose==='recording'&&w.kind==='video').every(w=>w.ended)",
          "failed source drains before retirement",
        );
        const final =
          await browser.act(`await rp.long.stop();const inventory=await rp.store.scan(rp.long.meta.recordingId,rp.long.meta.participantId),hashes=[];
          for(const segment of inventory.segments){const b=await rp.store.segmentBytes(segment);
            const sha256=[...new Uint8Array(await crypto.subtle.digest('SHA-256',b))].map(v=>v.toString(16).padStart(2,'0')).join('');
            hashes.push({trackId:segment.trackId,sequence:segment.sequence,sha256,expected:segment.sha256});}
          return {snapshot:rp.snapshot(),inventory,hashes};`);
        assert.equal(final.snapshot.longStatus.state, "partial");
        assert.equal(final.inventory.complete, false);
        assert(final.snapshot.workers.every((w) => w.ended));
        for (const h of final.hashes) assert.equal(h.sha256, h.expected);
        for (const s of before.inventory.segments)
          assert(
            final.inventory.segments.some(
              (t) =>
                t.trackId === s.trackId &&
                t.sequence === s.sequence &&
                t.sha256 === s.sha256 &&
                t.epochId === s.epochId,
            ),
          );
        assert.equal(
          final.snapshot.longStatus.sources.find((s) => s.kind === "audio")
            .state,
          "saved",
        );
        sustained = { before, failure, final };
      }
      const activeWorkers = [...workers.values()].filter(
        (w) => w.active,
      ).length;
      assert.equal(activeWorkers, 0);
      const result = {
        specification,
        mode,
        probe,
        checkRemoved,
        sustained,
        io,
        activeWorkers,
        workerErrors,
        ready: probe.snapshot.probePassed,
        confirmedSegmentsBeforeStop: preStop.segments,
        insufficientLiveConfirmations: preStop.segments < 2,
        demonstratedFalseReady: mode === "baseline",
        sourceProfile:
          "1280x720p30 8Mbit/s prefer-software;48000Hz stereo; generated media; isolated desktop Edge/OPFS.",
      };
      save(`${specification.name}.json`, result);
      results.push({
        name: specification.name,
        ready: result.ready,
        confirmedSegmentsBeforeStop: preStop.segments,
        checkComplete: probe.scans[0].complete,
        checkRemoved,
        demonstratedFalseReady: result.demonstratedFalseReady,
        finalLongState: sustained?.final.snapshot.longStatus.state ?? null,
        finalLongSegments: sustained?.final.inventory.segments.length ?? 0,
        activeWorkers,
      });
      console.log(
        JSON.stringify({ phase: "readiness-case-passed", ...results.at(-1) }),
      );
    } catch (error) {
      save(`${specification.name}-failure.json`, {
        specification,
        mode,
        error: String(error.stack ?? error),
        workerErrors,
        io,
        snapshot: await browser
          .read("globalThis.rp?.snapshot()")
          .catch(() => null),
      });
      throw error;
    } finally {
      await Promise.allSettled(pending);
      await browser
        .act(
          `if(globalThis.rp){await rp.studio?.stopProbe().catch(()=>{});await rp.probePromise?.catch(()=>{});await rp.long?.stop().catch(()=>{});
        clearInterval(rp.timer);try{rp.oscillator?.stop();}catch{}rp.videoTrack?.stop();rp.audioTrack?.stop();await rp.context?.close().catch(()=>{});
        if(rp.NativeWorker)globalThis.Worker=rp.NativeWorker;}`,
        )
        .catch(() => {});
      browser.socket.removeEventListener("message", listener);
    }
  }
  return results;
}
