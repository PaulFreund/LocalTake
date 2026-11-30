import assert from "node:assert/strict";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import {
  startWebMedia,
  exchangeWebMedia,
  decodeSavedOriginal,
} from "./native-macos-screen-web-media.mjs";
import { resumeWebPeer } from "./native-macos-screen-web-resume.mjs";

// Existing production Web mesh and decoder. No RTP injection, decoder stub,
// fake stats or physical capture; a canvas reads actual decoded video pixels.
async function picture(browser) {
  return browser.act(`const r=[...s.mesh.remotes.values()][0];if(!r)return null;
    const stats=await r.pc.getStats();let v=globalThis.interopDecodedVideo;
    if(!v){v=document.createElement('video');v.muted=true;v.playsInline=true;v.width=64;v.height=64;document.body.append(v);globalThis.interopDecodedVideo=v;}
    if(v.srcObject!==r.screen){v.srcObject=r.screen;await v.play();}
    let pixel=null;if(v.readyState>=2){const c=document.createElement('canvas');c.width=64;c.height=64;const x=c.getContext('2d');x.drawImage(v,0,0,64,64);pixel=[...x.getImageData(32,32,1,1).data];}
    return {link:r.linkId,pixel,width:v.videoWidth,height:v.videoHeight,
      screenTracks:r.screen.getVideoTracks().map(t=>t.id),cameraTracks:r.stream.getVideoTracks().map(t=>t.id),
      slots:r.pc.getTransceivers().map(t=>({kind:t.receiver.track.kind,mid:t.mid,track:t.receiver.track.id,direction:t.currentDirection})),
      inbound:[...stats.values()].filter(x=>x.type==='inbound-rtp'&&x.kind==='video').map(x=>({mid:x.mid,frames:x.framesDecoded??0,width:x.frameWidth,height:x.frameHeight,codec:stats.get(x.codecId)?.mimeType})),
      control:r.control?.readyState,files:r.files?.readyState};`);
}
function screenFrames(p) {
  return p?.inbound.find((x) => x.mid === p.slots[2]?.mid)?.frames ?? 0;
}
function assertRoles(p) {
  assert.deepEqual(
    p.slots.map((x) => x.kind),
    ["audio", "video", "video"],
  );
  assert(p.screenTracks.includes(p.slots[2].track));
  assert(!p.cameraTracks.includes(p.slots[2].track));
  assert(
    p.inbound
      .filter((x) => x.frames > 0)
      .every((x) => x.mid === p.slots[2].mid),
  );
  assert.equal(p.width, 64);
  assert.equal(p.height, 64);
  assert.equal(p.control, "open");
  assert.equal(p.files, "open");
  assert.equal(
    p.inbound.find((x) => x.mid === p.slots[2].mid).codec.toLowerCase(),
    "video/h264",
  );
}
export async function macosScreenPeer({
  browser,
  credentials,
  caseRoot,
  marker,
  save,
  wait,
  media = false,
  resume = false,
}) {
  await browser.act(`for(const source of [...s.capture.sources])s.capture.remove(source.id);`);
  const webSources = media ? await startWebMedia(browser) : null;
  await browser.act(
    `await s.room.join(${JSON.stringify(credentials)},'Own generated-pixel Web receiver');`,
  );
  await browser.wait(
    "s.mesh.compatibleScreen&&s.room.connected&&s.mesh.remotes.size===1",
    "Web joins private Mac Screen",
  );
  save(path.join(caseRoot, "web-screen-ready.json"), {
    participantId: credentials.participantId,
  });
  if (media) save(path.join(caseRoot, "web-send-ready.json"), webSources);
  const color = async (name, channel, previous) => {
    let last;
    await wait(async () => {
      last = await picture(browser);
      const pixel = last?.pixel;
      return (
        screenFrames(last) >= 5 &&
        (!previous ||
          last.link !== previous.link ||
          screenFrames(last) > screenFrames(previous)) &&
        pixel?.[channel] > 170 &&
        pixel.every((v, i) => i === 3 || i === channel || v < 90) &&
        last.control === "open" &&
        last.files === "open"
      );
    }, "Actual browser decoded " + name);
    assertRoles(last);
    return last;
  };
  const blue = await color("blue", 2);
  save(path.join(caseRoot, "web-blue.json"), blue);
  await marker(caseRoot, "live-off.json");
  const stable = async (label) => {
    await delay(500);
    const before = await picture(browser);
    await delay(600);
    const after = await picture(browser);
    assert.equal(screenFrames(after), screenFrames(before), label);
    assert.equal(after.link, blue.link);
    assertRoles(after);
    return { before, after, observedStableMs: 600 };
  };
  const off = await stable(
    "Live revocation stops browser frame progression while original continues",
  );
  save(path.join(caseRoot, "web-live-off.json"), off);
  await marker(caseRoot, "live-not-rearmed.json");
  const noRearm = await stable(
    "Consent bit alone does not start another encoder",
  );
  save(path.join(caseRoot, "web-not-rearmed.json"), noRearm);
  await marker(caseRoot, "green-ready.json");
  const savedOriginal = media
    ? await decodeSavedOriginal({ browser, caseRoot, marker, save })
    : null;
  const green = await color(
    "green after Saved and explicit new pick",
    1,
    off.after,
  );
  assert.equal(green.link, blue.link);
  save(path.join(caseRoot, "web-green.json"), green);
  await marker(caseRoot, "red-ready.json");
  const red = await color("red after source/SDK/codec joins", 0, green);
  assert.equal(red.link, blue.link);
  save(path.join(caseRoot, "web-red.json"), red);
  const outgoing = media
    ? await exchangeWebMedia({ browser, caseRoot, marker, save })
    : null;
  await browser.act("[...s.mesh.remotes.values()][0].control.close();");
  await browser.wait(
    `[...s.mesh.remotes.values()][0]?.linkId!==${JSON.stringify(red.link)}&&[...s.mesh.remotes.values()][0]?.control?.readyState==='open'&&[...s.mesh.remotes.values()][0]?.files?.readyState==='open'`,
    "Actual private Mac/Web RTC rebuild",
  );
  const rebuilt = await color("red on rebuilt actual RTC", 0, red);
  assert.notEqual(rebuilt.link, red.link);
  save(path.join(caseRoot, "web-rebuilt.json"), rebuilt);
  await marker(caseRoot, "reconnected.json");
  assert.deepEqual(browser.failures, []);
  const result = {
    browser: browser.version,
    blue,
    green,
    red,
    rebuilt,
    liveOffStableMs: off.observedStableMs,
    noRearmStableMs: noRearm.observedStableMs,
    unhandledOrCsp: 0,
    noPhysicalCapture: true,
    outgoing,
    savedOriginal,
  };
  save(path.join(caseRoot, "web-finished.json"), result);
  const resumed = resume
    ? await resumeWebPeer({
        browser,
        caseRoot,
        marker,
        save,
        color,
        screenFrames,
        last: rebuilt,
        original: savedOriginal,
      })
    : null;
  return {
    colors: [blue.pixel, green.pixel, red.pixel, rebuilt.pixel],
    frames: [blue, green, red, rebuilt].map(screenFrames),
    distinctScreenRole: true,
    actualRtcRebuild: true,
    outgoingMediaVerified: Boolean(outgoing),
    savedOriginalDecoded: Boolean(savedOriginal),
    fullHostResumeVerified: Boolean(resumed),
  };
}
