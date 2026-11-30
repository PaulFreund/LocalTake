// Multi-track owner + real WAV files/Windows MFT; synthetic sources/clock only.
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
const root = await mkdtemp(resolve("work/multisource-")),
  children = new Set(),
  media = new Map(),
  cases = [];
const browser = new TestBrowser(join(root, "browser"), {
  binding:
    "document.title === 'Synthetic native multi-source' ? {capture:true} : null",
});
await mkdir(browser.profile);
const hash = (b) => createHash("sha256").update(b).digest("hex");
async function run(binary, args, input) {
  const child = spawn(resolve(binary), args, {
    windowsHide: true,
    stdio: [input ? "pipe" : "ignore", "pipe", "pipe"],
  });
  children.add(child);
  child.once("exit", () => children.delete(child));
  child.once("error", () => children.delete(child));
  let output = "",
    errors = "";
  child.stdout.on("data", (b) => {
    output += b;
    if (output.length > 2 * 1024 * 1024) child.kill();
  });
  child.stderr.on("data", (b) => (errors = (errors + b).slice(-8000)));
  if (input) child.stdin.end(input);
  const timer = setTimeout(() => child.kill(), 45000);
  try {
    const [code, signal] = await once(child, "close");
    assert.equal(code, 0, `${args.at(-1)}: ${signal}: ${errors}`);
  } finally {
    clearTimeout(timer);
  }
  return output;
}
function wav(bytes, rate, channels) {
  assert.equal(bytes.toString("ascii", 0, 4), "RIFF");
  assert.equal(bytes.readUInt32LE(4) + 8, bytes.length);
  assert.equal(bytes.toString("ascii", 8, 12), "WAVE");
  let format, data, fact;
  for (let at = 12; at + 8 <= bytes.length;) {
    const type = bytes.toString("ascii", at, at + 4),
      size = bytes.readUInt32LE(at + 4);
    assert(at + 8 + size <= bytes.length);
    const value = bytes.subarray(at + 8, at + 8 + size);
    if (type === "fmt ") {
      assert.equal(format, undefined);
      format = value;
    } else if (type === "data") {
      assert.equal(data, undefined);
      data = value;
    } else if (type === "fact") fact = value;
    at += 8 + size + (size % 2);
  }
  assert(format && data && fact);
  assert.equal(format.readUInt16LE(0), 3);
  assert.equal(format.readUInt16LE(2), channels);
  assert.equal(format.readUInt32LE(4), rate);
  assert.equal(format.readUInt32LE(8), rate * channels * 4);
  assert.equal(format.readUInt16LE(12), channels * 4);
  assert.equal(format.readUInt16LE(14), 32);
  assert.equal(data.length % (channels * 4), 0);
  assert.equal(fact.readUInt32LE(0), data.length / (channels * 4));
  return data;
}
async function verify(mode, index) {
  const directory = join(root, `archive-${index}`),
    value = JSON.parse(
      await run("target/debug/examples/media_take_probe.exe", [
        directory,
        mode,
      ]),
    );
  assert(value.joined && value.reopened && value.prematureCompletionRefused);
  assert.equal(value.devicesOpened, false);
  const events = (
    await run(
      "target/debug/examples/archive_probe.exe",
      [directory],
      JSON.stringify({
        type: "report",
        recordingId: value.report.recording.recordingId,
        participantId: value.report.recording.participantId,
      }) + "\n",
    )
  )
    .trim()
    .split(/\r?\n/)
    .map((s) => JSON.parse(s));
  const report = events.find((e) => e.event === "report").report;
  assert.deepEqual(report, value.report);
  assert.equal(report.complete, mode === "record");
  assert.equal(report.tracks.length, 3);
  const parent = join(
    directory,
    "local",
    report.recording.recordingId,
    report.recording.participantId,
  );
  const completion = JSON.parse(
    await readFile(join(parent, "completion.json"), "utf8"),
  );
  assert.deepEqual(completion, value.completion);
  assert.equal(completion.sources.length, 3);
  const states = completion.sources.map((s) => s.state);
  assert.deepEqual(
    states,
    mode === "record"
      ? ["saved", "saved", "saved"]
      : ["audio-gap", "audio-reset"].includes(mode)
        ? ["saved", "partial", "saved"]
        : mode === "prepare-only"
          ? ["failed", "failed", "failed"]
          : ["partial", "partial", "partial"],
  );
  if (["record", "audio-gap", "audio-reset"].includes(mode)) {
    assert(
      Math.abs(completion.timing.stopMs - completion.timing.startMs - 6000) <
        1e-6,
    );
  } else assert.equal(completion.timing, undefined);
  if (mode === "record") {
    assert.equal(report.coverageVerified, true);
    assert.deepEqual(report.issues, []);
  } else assert(report.issues.length > 0);
  let decodedFrames = 0,
    sampleFrames = 0,
    scalars = 0,
    segments = 0;
  const mapping = report.tracks[0].clock;
  for (const track of report.tracks) {
    assert.deepEqual(track.clock, mapping);
    assert.equal(track.localStartMs, 0);
    const originals = report.segments
      .filter((s) => s.trackId === track.trackId)
      .sort((a, b) => a.sequence - b.sequence);
    let frameIndex = 0,
      sampleOffset = 0,
      lastEnd = null;
    const info = value.audio.find((a) => a.trackId === track.trackId);
    for (const [sequence, s] of originals.entries()) {
      assert.equal(s.sequence, sequence);
      assert.equal(s.clockMappingId, mapping.id);
      assert.equal(basename(s.fileName), s.fileName);
      if (lastEnd !== null) assert.equal(s.mediaStartUs, lastEnd);
      lastEnd = s.mediaStartUs + s.mediaDurationUs;
      const bytes = await readFile(
        join(parent, "tracks", track.trackId, track.epochId, s.fileName),
      );
      assert.equal(bytes.length, s.byteLength);
      assert.equal(hash(bytes), s.sha256);
      segments++;
      if (track.kind === "audio") {
        assert(info);
        assert.equal(track.sampleRate, info.rate);
        assert.equal(track.channels, info.channels);
        assert.equal(s.sampleStart, info.firstSample + sampleOffset);
        assert.equal(
          s.mediaStartUs,
          Math.round((s.sampleStart * 1e6) / info.rate),
        );
        const data = wav(bytes, info.rate, info.channels);
        assert.equal(data.length / (info.channels * 4), s.sampleCount);
        assert.equal(
          s.mediaDurationUs,
          Math.round((s.sampleCount * 1e6) / info.rate),
        );
        for (let n = 0; n < s.sampleCount; n++) {
          const expected = ((sampleOffset + n) % 257) / 256 - 0.5;
          assert.equal(data.readFloatLE(n * info.channels * 4), expected);
          if (info.channels === 2)
            assert.equal(data.readFloatLE((n * 2 + 1) * 4), -expected * 0.5);
        }
        sampleOffset += s.sampleCount;
        sampleFrames += s.sampleCount;
        scalars += s.sampleCount * info.channels;
      } else {
        assert.equal(s.firstFrameIsKey, true);
        const name = `/multi-${index}-${sequence}.mp4`;
        media.set(name, bytes);
        const decoded =
          await browser.act(`const m=await import('/mediabunny.mjs');const bytes=new Uint8Array(await(await fetch(${JSON.stringify(name)})).arrayBuffer());const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});
          try {const track=await input.getPrimaryVideoTrack();const canvas=new OffscreenCanvas(320,180),ctx=canvas.getContext('2d',{willReadFrequently:true}),frames=[];
            for await(const sample of new m.VideoSampleSink(track).samples()){sample.draw(ctx,0,0);frames.push({time:Math.round(sample.timestamp*1e6),duration:Math.round(sample.duration*1e6),width:sample.displayWidth,height:sample.displayHeight,pixel:Array.from(ctx.getImageData(4,4,1,1).data)});sample.close();}return {codec:track.codec,frames};}finally{input.dispose();}`);
        assert.equal(decoded.codec, "avc");
        assert.equal(decoded.frames.length, s.frameCount);
        let at = 0;
        for (const f of decoded.frames) {
          const duration = [33333, 33333, 33334][frameIndex % 3];
          assert.equal(f.time, at);
          assert.equal(f.duration, duration);
          assert.equal(f.width, 320);
          assert.equal(f.height, 180);
          const luma = Math.round(
            ((32 + 3 * (frameIndex % 60) - 16) * 255) / 219,
          );
          for (const c of f.pixel.slice(0, 3)) assert(Math.abs(c - luma) <= 12);
          assert.equal(f.pixel[3], 255);
          at += duration;
          frameIndex++;
        }
        assert.equal(at, s.mediaDurationUs);
        decodedFrames += s.frameCount;
      }
    }
    if (track.kind === "audio") {
      if (info) assert.equal(sampleOffset, info.samples);
      else assert.equal(originals.length, 0);
    } else assert.equal(frameIndex, value.frames);
    const source = completion.sources.find((s) => s.trackId === track.trackId);
    assert.equal(source.segments, originals.length);
    assert.equal(
      source.bytes,
      originals.reduce((n, s) => n + s.byteLength, 0),
    );
    if (source.state === "saved" && completion.timing) {
      assert(lastEnd / 1000 >= completion.timing.stopMs - 250);
    }
  }
  assert.equal(decodedFrames, value.frames);
  cases.push({
    case: mode,
    complete: report.complete,
    states,
    decodedFrames,
    sampleFrames,
    pcmValues: scalars,
    segments,
    hashesVerified: segments,
    joined: true,
    reopenedBySeparateProcess: true,
    prematureCompletionRefused: true,
  });
}
const server = createServer(async (req, res) => {
  try {
    if (req.url === "/") {
      res.writeHead(200, { "Content-Type": "text/html" });
      res.end("<!doctype html><title>Synthetic native multi-source</title>");
    } else if (req.url === "/mediabunny.mjs") {
      res.writeHead(200, { "Content-Type": "text/javascript" });
      res.end(
        await readFile(
          resolve("node_modules/mediabunny/dist/bundles/mediabunny.mjs"),
        ),
      );
    } else if (media.has(req.url)) {
      res.writeHead(200, { "Content-Type": "video/mp4" });
      res.end(media.get(req.url));
    } else {
      res.writeHead(req.url === "/favicon.ico" ? 204 : 404);
      res.end();
    }
  } catch {
    res.writeHead(500);
    res.end();
  }
});
try {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  await browser.start();
  await browser.open(`http://127.0.0.1:${server.address().port}/`);
  for (const [index, mode] of [
    "record",
    "audio-gap",
    "audio-reset",
    "early-close",
    "wrong-stop",
    "prepare-only",
    "drop",
  ].entries())
    await verify(mode, index);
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
      clockRepliesSynthetic: true,
      roomDispatchTested: false,
      remainingNativeChildren: children.size,
      browserStopped: true,
      serverStopped: true,
    },
    null,
    2,
  ),
);
