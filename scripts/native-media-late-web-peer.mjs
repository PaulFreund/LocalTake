import assert from "node:assert/strict";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";

async function read(browser, pixels = false) {
  return browser.act(`const r=[...s.mesh.remotes.values()][0];if(!r)return null;
    const stats=await r.pc.getStats(),slots=r.pc.getTransceivers().map(t=>({kind:t.receiver.track.kind,mid:t.mid,track:t.receiver.track.id,direction:t.currentDirection}));
    const inbound=[...stats.values()].filter(x=>x.type==='inbound-rtp').map(x=>({kind:x.kind,mid:x.mid,frames:x.framesDecoded??0,width:x.frameWidth,height:x.frameHeight,samples:x.totalSamplesReceived??0,energy:x.totalAudioEnergy??0,packets:x.packetsReceived??0,concealedSamples:x.concealedSamples??0,codec:stats.get(x.codecId)?.mimeType}));
    const pixel={};
    if(${pixels})for(const [role,stream,index]of [['camera',r.stream,1],['screen',r.screen,2]]){
      if(!(inbound.find(x=>x.mid===slots[index]?.mid)?.frames>=5))continue;
      let v=globalThis['lateDecoded'+role];if(!v){v=document.createElement('video');v.muted=true;v.playsInline=true;document.body.append(v);globalThis['lateDecoded'+role]=v;}
      if(v.srcObject!==stream){v.srcObject=stream;await v.play();}
      if(v.readyState>=2){const c=document.createElement('canvas');c.width=64;c.height=36;const x=c.getContext('2d');x.drawImage(v,0,0,64,36);
        pixel[role]={width:v.videoWidth,height:v.videoHeight,track:stream.getVideoTracks().map(t=>t.id),rgba:[...x.getImageData(16,9,1,1).data]};}
    }
    return {link:r.linkId,slots,inbound,pixel,control:r.control?.readyState,files:r.files?.readyState};`);
}
const video = (s, index) =>
  s?.inbound.find((x) => x.mid === s.slots[index]?.mid)?.frames ?? 0;
const audio = (s) =>
  s?.inbound.find((x) => x.kind === "audio") ?? { samples: 0, energy: 0 };
function roles(s, camera) {
  assert.deepEqual(
    s.slots.map((x) => x.kind),
    ["audio", "video", "video"],
  );
  assert.equal(s.control, "open");
  assert.equal(s.files, "open");
  for (const index of camera ? [1, 2] : [2]) {
    const row = s.inbound.find((x) => x.mid === s.slots[index].mid);
    assert.equal(row.codec.toLowerCase(), "video/h264");
    assert(row.frames >= 5);
    const p = s.pixel[index === 1 ? "camera" : "screen"];
    assert(p?.track.includes(s.slots[index].track));
  }
  if (camera) {
    const p = s.pixel.camera;
    assert.equal(p.width, 320);
    assert.equal(p.height, 180);
    assert(p.rgba.slice(0, 3).every((x) => x > 130 && x < 180));
    assert(
      Math.max(...p.rgba.slice(0, 3)) - Math.min(...p.rgba.slice(0, 3)) < 8,
    );
    assert.notEqual(s.slots[1].track, s.slots[2].track);
  }
  const p = s.pixel.screen.rgba;
  assert(
    p[0] > 170 && p[1] < 90 && p[2] < 90,
    "Actual own-window red quadrant",
  );
}
export async function lateNativeMediaPeer({
  browser,
  credentials,
  caseRoot,
  marker,
  save,
  wait,
}) {
  await browser.act(`for(const source of [...s.capture.sources])s.capture.remove(source.id);
    await s.room.join(${JSON.stringify(credentials)},'Own late native media receiver');`);
  await browser.wait(
    "s.mesh.compatibleScreen&&s.room.connected&&s.mesh.remotes.size===1",
    "Web joins late media room",
  );
  save(path.join(caseRoot, "web-screen-ready.json"), {
    participantId: credentials.participantId,
  });
  const decoded = async (label, link, camera, sound) => {
    let last;
    await wait(async () => {
      last = await read(browser);
      return (
        last?.link === link &&
        last.control === "open" &&
        last.files === "open" &&
        video(last, 2) >= 5 &&
        (!camera || video(last, 1) >= 5) &&
        (!sound || (audio(last).samples > 4800 && audio(last).energy > 0))
      );
    }, label);
    last = await read(browser, true);
    roles(last, camera);
    return last;
  };
  const screenMarker = await marker(caseRoot, "late-screen-ready.json");
  const screen = await decoded(
    "Screen before late consent",
    screenMarker.link,
    false,
    false,
  );
  await delay(600);
  const noCapture = await read(browser, true);
  assert.equal(noCapture.link, screen.link);
  assert.equal(video(noCapture, 1), 0);
  assert.equal(audio(noCapture).samples, 0);
  assert.equal(audio(noCapture).energy, 0);
  assert(video(noCapture, 2) > video(screen, 2));
  save(path.join(caseRoot, "web-screen-only.json"), {
    before: screen,
    after: noCapture,
    observedMs: 600,
  });
  const cameraMarker = await marker(caseRoot, "late-camera-ready.json");
  assert.notEqual(cameraMarker.link, screen.link);
  const camera = await decoded(
    "Late camera actual decode without RTC intervention",
    cameraMarker.link,
    true,
    false,
  );
  assert.equal(audio(camera).samples, 0);
  assert.equal(audio(camera).energy, 0);
  save(path.join(caseRoot, "web-camera-only.json"), camera);
  const audioMarker = await marker(caseRoot, "late-audio-ready.json");
  assert.notEqual(audioMarker.link, camera.link);
  const all = await decoded(
    "Late audio actual Opus and both H264 roles",
    audioMarker.link,
    true,
    true,
  );
  assert.equal(audio(all).codec.toLowerCase(), "audio/opus");
  save(path.join(caseRoot, "web-late-all.json"), all);
  const pause = await marker(caseRoot, "late-pause-ready.json");
  assert.equal(pause.link, all.link);
  await delay(700);
  const before = await read(browser, true);
  await delay(600);
  const after = await read(browser, true);
  const energyTolerance = Math.max(1e-8, audio(before).energy * 1e-6);
  save(path.join(caseRoot, "web-late-pause-observed.json"), {
    before,
    after,
    observedMs: 600,
    energyTolerance,
    audioEnergyDelta: audio(after).energy - audio(before).energy,
  });
  assert.equal(after.link, all.link);
  assert.equal(video(after, 1), video(before, 1));
  assert.equal(audio(after).packets, audio(before).packets);
  assert(
    Math.abs(audio(after).energy - audio(before).energy) <= energyTolerance,
  );
  assert(video(after, 2) > video(before, 2));
  roles(after, true);
  save(path.join(caseRoot, "web-late-paused.json"), {
    before,
    after,
    observedMs: 600,
  });
  const resume = await marker(caseRoot, "late-resume-ready.json");
  assert.equal(resume.link, all.link);
  let resumed;
  await wait(async () => {
    resumed = await read(browser);
    return (
      resumed?.link === all.link &&
      video(resumed, 1) >= video(after, 1) + 5 &&
      video(resumed, 2) > video(after, 2) &&
      audio(resumed).samples > audio(after).samples + 4800 &&
      audio(resumed).packets >= audio(after).packets + 5 &&
      audio(resumed).energy > audio(after).energy + 1e-6
    );
  }, "Explicit resume actual media on unchanged RTC");
  resumed = await read(browser, true);
  roles(resumed, true);
  assert.deepEqual(browser.failures, []);
  const identity = await browser.read(
    "({connected:s.room.connected,participantId:s.room.credentials.participantId,sources:s.capture.sources.length})",
  );
  assert(identity.connected);
  assert.equal(identity.participantId, credentials.participantId);
  assert.equal(identity.sources, 0);
  const result = {
    browser: browser.version,
    screen,
    noCapture,
    camera,
    all,
    paused: { before, after, energyTolerance },
    resumed,
    identity,
    automaticLateCameraAndAudioRebuild: true,
    manualRtcIntervention: false,
    noImplicitCaptureObservedMs: 600,
    pauseObservedMs: 600,
    sameRtcAfterPauseResume: true,
    actualH264PixelsAndOpusDecoded: true,
    noPhysicalSensorsOrOutput: true,
    unhandledOrCsp: 0,
  };
  save(path.join(caseRoot, "web-finished.json"), result);
  return {
    automaticLateCameraAndAudioRebuild: true,
    actualH264PixelsAndOpusDecoded: true,
    sameRtcAfterPauseResume: true,
    manualRtcIntervention: false,
  };
}
