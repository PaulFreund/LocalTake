import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { checkScreenFrameTiming } from "./native-screen-frame-timing.mjs";

export async function startWebMedia(browser) {
  return browser.act(`globalThis.addDuplexCanvas=async(kind,width,height,color)=>{
    const canvas=document.createElement('canvas');canvas.width=width;canvas.height=height;const ctx=canvas.getContext('2d');let n=0;
    const draw=()=>{ctx.fillStyle=color;ctx.fillRect(0,0,width,height);ctx.fillStyle=n++%2?'#eeeeee':'#222222';ctx.fillRect(0,0,20,20);};draw();
    const timer=setInterval(draw,100),stream=canvas.captureStream(10),track=stream.getVideoTracks()[0];
    await s.capture.register({id:crypto.randomUUID(),label:'Own generated duplex '+kind,kind,stream,track,settings:track.getSettings(),synthetic:true,cleanup:()=>clearInterval(timer)});
    return track.getSettings();};
    const screen=await addDuplexCanvas('screen',256,144,'#2244dd'),camera=await addDuplexCanvas('video',160,90,'#ffee11');
    const context=await s.capture.audioContext(),osc=context.createOscillator(),gain=context.createGain(),destination=context.createMediaStreamDestination();
    osc.frequency.value=550;gain.gain.value=.05;osc.connect(gain);gain.connect(destination);osc.start();const track=destination.stream.getAudioTracks()[0];
    await s.capture.register({id:crypto.randomUUID(),label:'Own duplex 550 Hz',kind:'audio',track,stream:destination.stream,settings:track.getSettings(),synthetic:true,cleanup:()=>{osc.stop();gain.disconnect();}});
    return{screen,camera,audio:track.getSettings(),allGenerated:true};`);
}
export async function exchangeWebMedia({ browser, caseRoot, marker, save }) {
  const initial = await marker(caseRoot, "native-receive-initial.json");
  const outbound =
    await browser.act(`const r=[...s.mesh.remotes.values()][0],stats=await r.pc.getStats();
    return {slots:r.pc.getTransceivers().map(t=>({mid:t.mid,kind:t.sender.track?.kind})),
      senders:{camera:r.senders.video?.track?.id,screen:r.senders.screen?.track?.id,audio:r.senders.audio?.track?.id},
      outgoing:[...stats.values()].filter(x=>x.type==='outbound-rtp').map(x=>({kind:x.kind,mid:x.mid,frames:x.framesEncoded,packets:x.packetsSent,codec:stats.get(x.codecId)?.mimeType}))};`);
  assert(
    outbound.outgoing.filter(
      (x) =>
        x.kind === "video" &&
        x.frames >= 5 &&
        x.codec.toLowerCase() === "video/h264",
    ).length === 2,
  );
  assert(
    outbound.outgoing.some(
      (x) =>
        x.kind === "audio" &&
        x.packets > 5 &&
        x.codec.toLowerCase() === "audio/opus",
    ),
  );
  assert.notEqual(initial.screenStream, initial.cameraStream);
  assert(initial.nonSilentSamplesToSilentOutput >= 4800);
  const pause = await marker(caseRoot, "native-screen-paused.json");
  assert(pause.screenCleared && pause.cameraContinues && pause.audioContinues);
  const portrait = await browser.act(
    `s.capture.remove(s.capture.sources.find(x=>x.kind==='screen').id);return await addDuplexCanvas('screen',144,256,'#7744cc');`,
  );
  assert(portrait.width < portrait.height);
  save(path.join(caseRoot, "web-portrait-ready.json"), {
    settings: portrait,
    outbound,
  });
  const resumed = await marker(caseRoot, "native-receive-portrait.json");
  assert(resumed.screen.width < resumed.screen.height);
  assert(
    resumed.nonSilentSamplesToSilentOutput >
      initial.nonSilentSamplesToSilentOutput,
  );
  return {
    initial,
    outbound,
    pause,
    portrait: resumed,
    noPhysicalOutput: true,
  };
}
function file(root, relative, limit = 2 * 1024 * 1024) {
  assert(
    typeof relative === "string" &&
      relative &&
      !relative.includes("\\") &&
      !relative.split("/").some((x) => !x || x === "." || x === ".."),
  );
  const target = path.resolve(root, relative);
  assert(target.startsWith(path.resolve(root) + path.sep));
  const stat = fs.lstatSync(target);
  assert(stat.isFile() && !stat.isSymbolicLink() && stat.size <= limit);
  return fs.readFileSync(target);
}
export async function decodeSavedOriginal({ browser, caseRoot, marker, save }) {
  const manifest = await marker(caseRoot, "saved-original.json");
  assert(manifest.copiedFromActualSavedOriginal);
  assert.equal(manifest.root, "saved-original");
  assert(manifest.files.length > 0 && manifest.files.length <= 100);
  const root = path.join(caseRoot, manifest.root),
    files = new Map();
  let total = 0;
  for (const f of manifest.files) {
    const bytes = file(root, f.path);
    assert.equal(bytes.length, f.bytes);
    total += bytes.length;
    assert(total <= 4 * 1024 * 1024);
    files.set(f.path, bytes);
  }
  const bundle =
    "/@fs/" +
    path
      .resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs")
      .replaceAll("\\", "/");
  const results = [];
  for (const [receiptPath, bytes] of files) {
    if (!receiptPath.endsWith(".segment.json")) continue;
    const receipt = JSON.parse(bytes.toString("utf8"));
    if (!receipt.fileName.endsWith(".mp4")) continue;
    assert.equal(path.basename(receipt.fileName), receipt.fileName);
    const mediaPath = path.posix.join(
        path.posix.dirname(receiptPath),
        receipt.fileName,
      ),
      mp4 = files.get(mediaPath);
    assert(mp4);
    assert.equal(mp4.length, receipt.byteLength);
    const sha256 = createHash("sha256").update(mp4).digest("hex");
    assert.equal(sha256, receipt.sha256);
    assert(receipt.frameCount > 0 && receipt.firstFrameIsKey === true);
    const decoded =
      await browser.act(`const m=await import(${JSON.stringify(bundle)}),bytes=Uint8Array.from(atob(${JSON.stringify(mp4.toString("base64"))}),c=>c.charCodeAt(0)),input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});
      try{const track=await input.getPrimaryVideoTrack();if(!track)throw Error('Saved native original has no video');const canvas=new OffscreenCanvas(64,64),ctx=canvas.getContext('2d',{willReadFrequently:true}),frames=[];
      for await(const sample of new m.VideoSampleSink(track).samples()){sample.draw(ctx,0,0);frames.push({at:Math.round(sample.timestamp*1e6),duration:Math.round(sample.duration*1e6),width:sample.displayWidth,height:sample.displayHeight,pixel:[...ctx.getImageData(32,32,1,1).data]});sample.close();if(frames.length>1800)throw Error('Saved original decode limit');}
      return {codec:track.codec,resolution:await track.getTimeResolution(),frames};}finally{input.dispose();}`);
    assert.equal(decoded.codec, "avc");
    assert.equal(decoded.frames.length, receipt.frameCount);
    let end = 0,
      previous = -1,
      maxOverlap = 0;
    const tolerance = Math.ceil(1e6 / decoded.resolution) + 2;
    for (const f of decoded.frames) {
      assert.equal(f.width, 64);
      assert.equal(f.height, 64);
      assert(
        f.pixel[2] > 170 &&
          f.pixel[0] < 90 &&
          f.pixel[1] < 90 &&
          f.pixel[3] === 255,
      );
      const timing = checkScreenFrameTiming({
        atUs: f.at,
        durationUs: f.duration,
        previousAtUs: previous,
        previousEndUs: end,
        resolution: decoded.resolution,
      });
      previous = f.at;
      end = timing.endUs;
      maxOverlap = Math.max(maxOverlap, timing.overlapUs);
    }
    assert(Math.abs(decoded.frames[0].at) <= tolerance);
    assert(Math.abs(end - receipt.mediaDurationUs) <= tolerance);
    results.push({
      path: mediaPath,
      bytes: mp4.length,
      sha256,
      frames: decoded.frames.length,
      durationUs: end,
      receiptDurationUs: receipt.mediaDurationUs,
      toleranceUs: tolerance,
      maxFrameEndOverlapUs: maxOverlap,
      firstPixel: decoded.frames[0].pixel,
      lastPixel: decoded.frames.at(-1).pixel,
    });
  }
  assert(results.length > 0);
  assert.equal(
    results.length,
    [...files.keys()].filter((p) => p.endsWith(".mp4")).length,
  );
  const result = {
    allSavedMp4Decoded: true,
    segments: results.length,
    frames: results.reduce((n, r) => n + r.frames, 0),
    bytes: results.reduce((n, r) => n + r.bytes, 0),
    files: results,
  };
  save(path.join(caseRoot, "web-saved-original-decoded.json"), result);
  return result;
}
