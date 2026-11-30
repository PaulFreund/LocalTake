// Real Windows H.264 MFT -> native MP4/receipt -> independent Web decoder.
// Generated NV12 only. No sensor, user profile, room or production service.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { basename, join, resolve } from "node:path";
import { TestBrowser } from "./browser-test-driver.mjs";

assert.equal(
  process.platform,
  "win32",
  "this probe requires the actual Windows codec",
);
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/mf-codec-"));
const browser = new TestBrowser(join(root, "browser"), {
  binding:
    "document.title === 'Synthetic native codec verification' ? {capture:true} : null",
});
await mkdir(browser.profile);
const binary = resolve("target/debug/examples/video_encode_probe.exe");
const bundle = resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs");
const children = new Set();
const media = new Map();
const cases = [];
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
function metadata() {
  const trackId = randomUUID(),
    clock = randomUUID(),
    now = new Date().toISOString();
  return {
    recording: {
      formatVersion: 1,
      recordingId: randomUUID(),
      participantId: randomUUID(),
      participantName: "Synthetic Windows encoder",
      createdAt: now,
      appVersion: "native-video-encode-test",
      trackIds: [trackId],
      purpose: "check",
    },
    track: {
      formatVersion: 1,
      trackId,
      epochId: randomUUID(),
      label: "Synthetic gray NV12",
      kind: "video",
      codec: "avc",
      width: 320,
      height: 180,
      frameRate: 30,
      bitrate: 2000000,
      localStartMs: 0,
      clock: {
        id: clock,
        epoch: "synthetic-codec-clock",
        localMs: 0,
        offsetMs: 0,
        drift: 0,
        uncertaintyMs: 0,
        samples: 1,
      },
      settings: { source: "synthetic NV12", codecAdapter: "Windows MFT" },
    },
  };
}
async function probe(mode, index) {
  const fixture = metadata(),
    file = join(root, `fixture-${index}.json`),
    directory = join(root, `archive-${index}`);
  await writeFile(file, JSON.stringify(fixture));
  const child = spawn(binary, [directory, file, mode], {
    windowsHide: true,
    stdio: ["ignore", "pipe", "pipe"],
  });
  children.add(child);
  child.once("exit", () => children.delete(child));
  child.once("error", () => children.delete(child));
  let output = "",
    errors = "";
  child.stdout.on("data", (b) => {
    output += b;
    if (output.length > 1024 * 1024) child.kill();
  });
  child.stderr.on("data", (b) => {
    errors = (errors + b).slice(-8000);
  });
  const timer = setTimeout(() => child.kill(), 45000);
  try {
    const [code, signal] = await once(child, "exit");
    assert.equal(code, 0, `native codec ${mode} failed (${signal}): ${errors}`);
  } finally {
    clearTimeout(timer);
  }
  const value = JSON.parse(output);
  if (mode !== "encode") {
    assert.equal(value.poisoned, true);
    assert.equal(value.report.segments.length, 0);
    assert.equal(value.report.complete, false);
    if (mode === "sink-error") assert.equal(value.outputFramesBeforeFault, 12);
    cases.push({ case: mode, falseCommit: false });
    return;
  }
  assert.equal(value.frames.length, 60);
  assert.equal(value.report.segments.length, 1);
  assert.equal(
    value.report.complete,
    false,
    "no fabricated capture completion",
  );
  assert.equal(value.segment.frameCount, 60);
  assert.equal(value.segment.mediaStartUs, 5000000);
  assert.equal(value.segment.mediaDurationUs, 2000000);
  assert(value.frames[0].key, "independent clip must start with IDR");
  let time = 5000000;
  for (let i = 0; i < 60; i++) {
    const duration = [33333, 50000, 16667][i % 3];
    assert.equal(value.frames[i].timestampUs, time);
    assert.equal(value.frames[i].durationUs, duration);
    time += duration;
  }
  assert.equal(time, 7000000);
  const segment = value.segment;
  assert.equal(basename(segment.fileName), segment.fileName);
  const path = join(
    directory,
    "local",
    fixture.recording.recordingId,
    fixture.recording.participantId,
    "tracks",
    fixture.track.trackId,
    fixture.track.epochId,
    segment.fileName,
  );
  const bytes = await readFile(path);
  assert.equal(bytes.length, segment.byteLength);
  assert.equal(hash(bytes), segment.sha256);
  const name = `/clip-${index}.mp4`;
  media.set(name, bytes);
  const decoded = await browser.act(`
    const m = await import('/mediabunny.mjs');
    const bytes = new Uint8Array(await (await fetch(${JSON.stringify(name)})).arrayBuffer());
    const input = new m.Input({ source: new m.BufferSource(bytes), formats: m.ALL_FORMATS });
    try {
      const track = await input.getPrimaryVideoTrack();
      if (!track) throw new Error('native video track absent');
      const canvas = new OffscreenCanvas(320, 180), ctx = canvas.getContext('2d', {willReadFrequently:true}), frames = [];
      for await (const sample of new m.VideoSampleSink(track).samples()) {
        sample.draw(ctx, 0, 0);
        frames.push({time:Math.round(sample.timestamp*1e6), duration:Math.round(sample.duration*1e6), width:sample.displayWidth, height:sample.displayHeight, pixel:Array.from(ctx.getImageData(4,4,1,1).data)});
        sample.close();
      }
      return {codec:track.codec, frames};
    } finally { input.dispose(); }
  `);
  assert.equal(decoded.codec, "avc");
  assert.equal(decoded.frames.length, 60);
  for (let i = 0; i < 60; i++) {
    const frame = decoded.frames[i],
      expected = Math.round(((32 + 3 * i - 16) * 255) / 219);
    assert.equal(frame.time, value.frames[i].timestampUs - 5000000);
    assert.equal(frame.duration, value.frames[i].durationUs);
    assert.equal(frame.width, 320);
    assert.equal(frame.height, 180);
    for (const channel of frame.pixel.slice(0, 3))
      assert(
        Math.abs(channel - expected) <= 12,
        `decoded luma/order mismatch at frame ${i}: ${frame.pixel} vs ${expected}`,
      );
    assert.equal(frame.pixel[3], 255);
  }
  cases.push({
    case: `encode-decode-${index}`,
    frames: 60,
    durationUs: 2000000,
    keyFrames: value.frames.filter((f) => f.key).length,
    bytes: bytes.length,
    hash: segment.sha256,
  });
}

const server = createServer(async (request, response) => {
  try {
    if (request.url === "/") {
      response.writeHead(200, { "Content-Type": "text/html" });
      response.end(
        "<!doctype html><title>Synthetic native codec verification</title>",
      );
    } else if (request.url === "/mediabunny.mjs") {
      response.writeHead(200, { "Content-Type": "text/javascript" });
      response.end(await readFile(bundle));
    } else if (media.has(request.url)) {
      response.writeHead(200, { "Content-Type": "video/mp4" });
      response.end(media.get(request.url));
    } else {
      response.writeHead(request.url === "/favicon.ico" ? 204 : 404);
      response.end();
    }
  } catch {
    response.writeHead(500);
    response.end();
  }
});
try {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  await browser.start();
  await browser.open(`http://127.0.0.1:${server.address().port}/`);
  for (let i = 0; i < 3; i++) await probe("encode", i);
  await probe("sink-error", 3);
  await probe("invalid-frame", 4);
  assert.deepEqual(browser.failures, []);
} finally {
  const cleanup = await Promise.allSettled([
    browser.stop(),
    (async () => {
      for (const child of [...children]) {
        if (child.exitCode !== null || child.signalCode !== null) continue;
        const exit = once(child, "exit");
        child.kill();
        await exit;
      }
    })(),
    (async () => {
      if (server.listening) {
        server.closeAllConnections();
        await new Promise((r) => server.close(r));
      }
    })(),
  ]);
  for (const result of cleanup) {
    if (result.status === "rejected") throw result.reason;
  }
}
assert.equal(children.size, 0);
assert.equal(server.listening, false);
assert(browser.child.exitCode !== null || browser.child.signalCode !== null);
console.log(
  JSON.stringify(
    {
      root,
      browser: browser.version,
      cases,
      unhandled: browser.failures.length,
      devicesOpened: false,
      hardwareAccelerationProven: false,
      remainingNativeChildren: children.size,
      browserStopped: true,
      serverStopped: true,
    },
    null,
    2,
  ),
);
