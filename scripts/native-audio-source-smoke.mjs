// No sensors/browser/network: synthetic provider -> source owner -> WAV/archive.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, readFile } from "node:fs/promises";
import { basename, join, resolve } from "node:path";

assert.equal(process.platform, "win32");
await mkdir(resolve("work"), { recursive: true });
const root = await mkdtemp(resolve("work/audio-source-"));
const children = new Set();
const cases = [];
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
  child.stderr.on("data", (b) => {
    errors = (errors + b).slice(-8000);
  });
  if (input) child.stdin.end(input);
  const timer = setTimeout(() => child.kill(), 30000);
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
  let at = 12;
  while (at + 8 <= bytes.length) {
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
    } else if (type === "fact") {
      assert.equal(fact, undefined);
      fact = value;
    }
    at += 8 + size + (size % 2);
  }
  assert.equal(at, bytes.length);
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
  const directory = join(root, `archive-${index}`);
  const value = JSON.parse(
    await run("target/debug/examples/audio_source_probe.exe", [
      directory,
      mode,
    ]),
  );
  assert(value.joined && value.reopened && value.prematureCompletionRefused);
  assert.equal(value.devicesOpened, false);
  assert.equal(value.roomDispatchTested, false);
  assert.equal(value.realTimeTested, false);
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
    .map((line) => JSON.parse(line));
  const report = events.find((e) => e.event === "report").report;
  assert.deepEqual(report, value.report);
  const complete = ["record", "silent"].includes(mode);
  const failed = ["packet-gap", "timestamp-error"].includes(mode);
  assert.equal(report.complete, complete);
  // This field means the timing coverage was checked, including a checked
  // partial result. Only `complete` says every selected source passed.
  assert.equal(report.coverageVerified, complete || failed);
  assert.equal(report.tracks.length, 2);
  assert.equal(report.recording.trackIds.length, 2);
  assert.equal(new Set(report.recording.trackIds).size, 2);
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
  const states = completion.sources.map((s) => s.state);
  assert.deepEqual(
    states,
    complete
      ? ["saved", "saved"]
      : failed
        ? ["partial", "saved"]
        : mode === "prepare-only"
          ? ["failed", "failed"]
          : ["partial", "partial"],
  );
  if (complete || failed)
    assert(
      Math.abs(completion.timing.stopMs - completion.timing.startMs - 3000) <
        1e-6,
    );
  else assert.equal(completion.timing, undefined);
  if (failed) {
    assert(value.sourceErrors[0] && value.sourceErrors[1] === null);
    assert(completion.sources[0].error.includes("Sampleclock"));
  } else if (mode !== "drop")
    assert.deepEqual(value.sourceErrors, [null, null]);
  if (complete) assert.deepEqual(report.issues, []);
  else assert(report.issues.length > 0);
  let sampleFrames = 0,
    scalarValues = 0,
    silentValues = 0;
  const mapping = report.tracks[0].clock;
  for (const [trackIndex, track] of report.tracks.entries()) {
    assert.deepEqual(track.clock, mapping);
    assert.equal(track.localStartMs, 0);
    assert.equal(track.kind, "audio");
    const rate = trackIndex === 0 ? 44100 : 48000,
      channels = trackIndex === 0 ? 2 : 1;
    assert.equal(track.sampleRate, rate);
    assert.equal(track.channels, channels);
    const info = value.audio[trackIndex];
    assert.equal(info.trackId, track.trackId);
    assert.equal(info.rate, rate);
    assert.equal(info.channels, channels);
    if (completion.timing)
      assert.equal(
        info.firstSample,
        Math.ceil((completion.timing.startMs * rate) / 1000),
      );
    const expectedFrames =
      mode === "prepare-only"
        ? 0
        : mode === "shutdown"
          ? (rate * 12) / 10
          : failed && trackIndex === 0
            ? Math.ceil(rate / 4093) * 4093
            : rate * 3;
    assert.equal(info.frames, expectedFrames);
    const segments = report.segments
      .filter((s) => s.trackId === track.trackId)
      .sort((a, b) => a.sequence - b.sequence);
    assert.equal(segments.length, Math.ceil(expectedFrames / (rate * 2)));
    let cursor = 0;
    for (const [sequence, segment] of segments.entries()) {
      assert.equal(segment.sequence, sequence);
      assert.equal(segment.clockMappingId, mapping.id);
      assert.equal(segment.sampleStart, info.firstSample + cursor);
      assert.equal(
        segment.sampleCount,
        Math.min(rate * 2, expectedFrames - cursor),
      );
      assert.equal(
        segment.mediaStartUs,
        Math.round((segment.sampleStart * 1e6) / rate),
      );
      assert.equal(
        segment.mediaDurationUs,
        Math.round((segment.sampleCount * 1e6) / rate),
      );
      assert.equal(basename(segment.fileName), segment.fileName);
      const bytes = await readFile(
        join(parent, "tracks", track.trackId, track.epochId, segment.fileName),
      );
      assert.equal(bytes.length, segment.byteLength);
      assert.equal(
        createHash("sha256").update(bytes).digest("hex"),
        segment.sha256,
      );
      const data = wav(bytes, rate, channels);
      assert.equal(data.length, segment.sampleCount * channels * 4);
      for (let n = 0; n < segment.sampleCount; n++) {
        const position = cursor + n;
        const silent = info.silentRanges.some(
          ([from, to]) => position >= from && position < to,
        );
        const expected = silent ? 0 : (position % 257) / 256 - 0.5;
        assert.equal(data.readFloatLE(n * channels * 4), expected);
        if (channels === 2)
          assert.equal(
            data.readFloatLE((n * 2 + 1) * 4),
            silent ? 0 : -expected * 0.5,
          );
        if (silent) silentValues += channels;
      }
      cursor += segment.sampleCount;
      sampleFrames += segment.sampleCount;
      scalarValues += segment.sampleCount * channels;
    }
    assert.equal(cursor, expectedFrames);
  }
  assert.equal(silentValues > 0, mode === "silent");
  cases.push({
    mode,
    complete,
    states,
    segments: report.segments.length,
    sampleFrames,
    scalarValues,
    silentValues,
    issues: report.issues.length,
  });
}
try {
  for (const [index, mode] of [
    "record",
    "packet-gap",
    "timestamp-error",
    "silent",
    "shutdown",
    "prepare-only",
    "drop",
  ].entries())
    await verify(mode, index);
} finally {
  for (const child of [...children]) {
    if (child.exitCode !== null || child.signalCode !== null) continue;
    const exited = once(child, "exit");
    child.kill();
    await exited;
  }
}
assert.equal(children.size, 0);
console.log(
  JSON.stringify(
    {
      root,
      cases,
      remainingNativeChildren: children.size,
      devicesOpened: false,
      networkUsed: false,
      syntheticTimestamps: true,
      acceleratedPullFixture: true,
    },
    null,
    2,
  ),
);
