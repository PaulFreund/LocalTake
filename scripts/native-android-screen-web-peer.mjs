// Production Web receiver for the synthetic Android SDK -> native live path.
// Real H.264 decode/pixels/stats and reliable-channel rebuild; no media injection.
import assert from "node:assert/strict";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";

async function picture(browser) {
  return browser.act(`const r=[...s.mesh.remotes.values()][0];if(!r)return null;
    const stats=await r.pc.getStats();let v=globalThis.androidInteropVideo;
    if(!v){v=document.createElement('video');v.muted=true;v.playsInline=true;document.body.append(v);globalThis.androidInteropVideo=v;}
    if(v.srcObject!==r.screen){v.srcObject=r.screen;await v.play();}
    let pixel=null;if(v.readyState>=2){const c=document.createElement('canvas');c.width=64;c.height=64;const x=c.getContext('2d');x.drawImage(v,0,0,64,64);pixel=[...x.getImageData(32,32,1,1).data];}
    return{link:r.linkId,pixel,width:v.videoWidth,height:v.videoHeight,
      screenTracks:r.screen.getVideoTracks().map(t=>t.id),cameraTracks:r.stream.getVideoTracks().map(t=>t.id),
      slots:r.pc.getTransceivers().map(t=>({kind:t.receiver.track.kind,mid:t.mid,track:t.receiver.track.id})),
      inbound:[...stats.values()].filter(x=>x.type==='inbound-rtp').map(x=>({kind:x.kind,mid:x.mid,frames:x.framesDecoded??0,samples:x.totalSamplesReceived??0,codec:stats.get(x.codecId)?.mimeType})),
      control:r.control?.readyState,files:r.files?.readyState};`);
}
const frames = (p) =>
  p?.inbound.find((r) => r.mid === p.slots[2]?.mid)?.frames ?? 0;
function roles(p) {
  assert.deepEqual(
    p.slots.map((r) => r.kind),
    ["audio", "video", "video"],
  );
  assert(p.screenTracks.includes(p.slots[2].track));
  assert(!p.cameraTracks.includes(p.slots[2].track));
  assert.equal(p.width, 64);
  assert.equal(p.height, 64);
  assert.equal(p.control, "open");
  assert.equal(p.files, "open");
  assert.equal(
    p.inbound.find((r) => r.mid === p.slots[2].mid).codec.toLowerCase(),
    "video/h264",
  );
  assert(
    p.inbound
      .filter((r) => r.frames > 0)
      .every((r) => r.mid === p.slots[2].mid),
  );
  assert(
    p.inbound.filter((r) => r.kind === "audio").every((r) => r.samples === 0),
  );
}
export async function androidLiveOnlyPeer({
  browser,
  credentials,
  caseRoot,
  marker,
  save,
  wait,
}) {
  await browser.act(`for(const source of [...s.capture.sources])s.capture.remove(source.id);
    await s.room.join(${JSON.stringify(credentials)},'Own Android Live-only receiver');`);
  await browser.wait(
    "s.mesh.compatibleScreen&&s.room.connected&&s.mesh.remotes.size===1",
    "Web joins Android Live-only",
  );
  save(path.join(caseRoot, "web-screen-ready.json"), {
    participantId: credentials.participantId,
  });
  const color = async (channel, previous) => {
    let last;
    await wait(async () => {
      last = await picture(browser);
      const p = last?.pixel;
      return (
        frames(last) >= 5 &&
        (!previous ||
          last.link !== previous.link ||
          frames(last) > frames(previous)) &&
        p?.[channel] > 170 &&
        p.every((v, i) => i === 3 || i === channel || v < 90) &&
        last.control === "open" &&
        last.files === "open"
      );
    }, "Actual Android-path browser decoded color " + channel);
    roles(last);
    return last;
  };
  const blue = await color(2);
  save(path.join(caseRoot, "web-blue.json"), blue);
  await marker(caseRoot, "live-off.json");
  await delay(500);
  const before = await picture(browser);
  await delay(600);
  const after = await picture(browser);
  roles(after);
  assert.equal(
    frames(after),
    frames(before),
    "Live source revocation stops actual decoded frame progression",
  );
  assert.equal(after.link, blue.link);
  save(path.join(caseRoot, "web-live-off.json"), {
    before,
    after,
    observedStableMs: 600,
  });
  await marker(caseRoot, "green-ready.json");
  const green = await color(1, after);
  assert.equal(green.link, blue.link);
  save(path.join(caseRoot, "web-green.json"), green);
  await marker(caseRoot, "rebuild-ready.json");
  await browser.act("[...s.mesh.remotes.values()][0].control.close();");
  await browser.wait(
    `[...s.mesh.remotes.values()][0]?.linkId!==${JSON.stringify(green.link)}&&[...s.mesh.remotes.values()][0]?.control?.readyState==='open'&&[...s.mesh.remotes.values()][0]?.files?.readyState==='open'`,
    "Actual Android-path RTC rebuild",
  );
  const rebuilt = await color(1, green);
  assert.notEqual(rebuilt.link, green.link);
  await marker(caseRoot, "reconnected.json");
  save(path.join(caseRoot, "web-rebuilt.json"), rebuilt);
  assert.deepEqual(browser.failures, []);
  const result = {
    browser: browser.version,
    blue,
    green,
    rebuilt,
    stablePauseMs: 600,
    syntheticSdkAndJava: true,
    actualH264DecodeAndPixels: true,
    physicalAndroidOrMediaCodecRun: false,
    noOriginalRecordingThisCase: true,
  };
  save(path.join(caseRoot, "web-finished.json"), result);
  return result;
}
