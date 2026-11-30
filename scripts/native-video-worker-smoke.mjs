// Real owned Windows worker: take plans -> MFT -> rotating MP4s -> Web decoder.
// The image source and clock exchanges are synthetic. No sensor or user profile.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { basename, join, resolve } from "node:path";
import { TestBrowser } from "./browser-test-driver.mjs";

assert.equal(process.platform, "win32");
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/video-worker-"));
const browser = new TestBrowser(join(root, "browser"), {
  binding:
    "document.title === 'Synthetic native video worker' ? {capture:true} : null",
});
await mkdir(browser.profile);
const children = new Set(),
  media = new Map(),
  cases = [];
const binary = resolve("target/debug/examples/video_worker_probe.exe");
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");

async function probe(mode, index) {
  const directory = join(root, `archive-${index}`);
  const child = spawn(binary, [directory, mode], {
    windowsHide: true,
    stdio: ["ignore", "pipe", "pipe"],
  });
  children.add(child);
  child.once("exit", () => children.delete(child));
  child.once("error", () => children.delete(child));
  let output = "",
    errors = "";
  child.stdout.on("data", (bytes) => {
    output += bytes;
    if (output.length > 1024 * 1024) child.kill();
  });
  child.stderr.on("data", (bytes) => {
    errors = (errors + bytes).slice(-8000);
  });
  const timer = setTimeout(() => child.kill(), 45000);
  try {
    const [code, signal] = await once(child, "close");
    assert.equal(
      code,
      0,
      `native worker ${mode} failed (${signal}): ${errors}`,
    );
  } finally {
    clearTimeout(timer);
  }
  const value = JSON.parse(output),
    report = value.report;
  assert.equal(value.joined, true);
  assert.equal(value.reopened, true);
  assert.equal(report.complete, mode === "record");
  assert.equal(report.tracks.length, 1);
  assert.equal(
    value.frames,
    mode === "record" ? 240 : mode === "empty-stop" ? 0 : 90,
  );
  const track = report.tracks[0];
  assert.equal(track.clock.epoch, "synthetic-worker-epoch");
  assert.equal(track.localStartMs, 0);
  let frameIndex = 0,
    lastEnd = null,
    totalBytes = 0;
  const receipts = [];
  for (const [sequence, segment] of report.segments.entries()) {
    assert.equal(segment.sequence, sequence);
    assert.equal(segment.clockMappingId, track.clock.id);
    assert.equal(segment.firstFrameIsKey, true);
    assert.equal(basename(segment.fileName), segment.fileName);
    if (lastEnd !== null) assert.equal(segment.mediaStartUs, lastEnd);
    lastEnd = segment.mediaStartUs + segment.mediaDurationUs;
    const path = join(
      directory,
      "local",
      report.recording.recordingId,
      report.recording.participantId,
      "tracks",
      track.trackId,
      track.epochId,
      segment.fileName,
    );
    const bytes = await readFile(path);
    assert.equal(bytes.length, segment.byteLength);
    assert.equal(hash(bytes), segment.sha256);
    totalBytes += bytes.length;
    const name = `/worker-${index}-${sequence}.mp4`;
    media.set(name, bytes);
    const decoded = await browser.act(`
      const m = await import('/mediabunny.mjs');
      const bytes = new Uint8Array(await (await fetch(${JSON.stringify(name)})).arrayBuffer());
      const input = new m.Input({ source:new m.BufferSource(bytes), formats:m.ALL_FORMATS });
      try {
        const track = await input.getPrimaryVideoTrack();
        if (!track) throw new Error('native worker video track absent');
        const canvas = new OffscreenCanvas(320,180), ctx = canvas.getContext('2d',{willReadFrequently:true}), frames=[];
        for await (const sample of new m.VideoSampleSink(track).samples()) {
          sample.draw(ctx,0,0);
          frames.push({time:Math.round(sample.timestamp*1e6),duration:Math.round(sample.duration*1e6),width:sample.displayWidth,height:sample.displayHeight,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});
          sample.close();
        }
        return {codec:track.codec,frames};
      } finally {input.dispose();}
    `);
    assert.equal(decoded.codec, "avc");
    assert.equal(decoded.frames.length, segment.frameCount);
    let expectedTime = 0;
    for (const frame of decoded.frames) {
      const duration = [33333, 50000, 16667][frameIndex % 3];
      const expectedLuma = Math.round(
        ((32 + 3 * (frameIndex % 60) - 16) * 255) / 219,
      );
      assert.equal(frame.time, expectedTime);
      assert.equal(frame.duration, duration);
      assert.equal(frame.width, 320);
      assert.equal(frame.height, 180);
      for (const channel of frame.pixel.slice(0, 3))
        assert(
          Math.abs(channel - expectedLuma) <= 12,
          `worker luma/order mismatch at ${frameIndex}`,
        );
      assert.equal(frame.pixel[3], 255);
      expectedTime += duration;
      frameIndex++;
    }
    assert.equal(expectedTime, segment.mediaDurationUs);
    receipts.push({
      sequence,
      frames: segment.frameCount,
      durationUs: segment.mediaDurationUs,
      bytes: segment.byteLength,
      sha256: segment.sha256,
    });
  }
  assert.equal(frameIndex, value.frames);
  assert.equal(totalBytes, value.bytes);
  const completion = JSON.parse(
    await readFile(
      join(
        directory,
        "local",
        report.recording.recordingId,
        report.recording.participantId,
        "completion.json",
      ),
      "utf8",
    ),
  );
  assert.equal(
    completion.sources[0].state,
    mode === "record" ? "saved" : mode === "empty-stop" ? "failed" : "partial",
  );
  if (mode === "record") {
    assert.equal(report.coverageVerified, true);
    assert.deepEqual(report.issues, []);
    assert(
      Math.abs(completion.timing.stopMs - completion.timing.startMs - 8000) <
        1e-6,
    );
  } else {
    assert(report.issues.length > 0);
    if (mode === "empty-stop")
      assert.equal(completion.timing.stopMs, completion.timing.startMs);
    else assert.equal(completion.timing, undefined);
  }
  cases.push({
    case: mode,
    decodedFrames: frameIndex,
    complete: report.complete,
    joined: true,
    reopened: true,
    segments: receipts,
  });
}

const server = createServer(async (request, response) => {
  try {
    if (request.url === "/") {
      response.writeHead(200, { "Content-Type": "text/html" });
      response.end(
        "<!doctype html><title>Synthetic native video worker</title>",
      );
    } else if (request.url === "/mediabunny.mjs") {
      response.writeHead(200, { "Content-Type": "text/javascript" });
      response.end(
        await readFile(
          resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs"),
        ),
      );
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
  await probe("record", 0);
  await probe("early-close", 1);
  await probe("invalid-frame", 2);
  await probe("wrong-stop", 3);
  await probe("empty-stop", 4);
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
  for (const result of cleanup)
    if (result.status === "rejected") throw result.reason;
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
      roomDispatchTested: false,
      remainingNativeChildren: children.size,
      browserStopped: true,
      serverStopped: true,
    },
    null,
    2,
  ),
);
