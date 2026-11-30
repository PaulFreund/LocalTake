// Real recording_export CLI against bounded, immutable Android abort receipts.
// Copies synthetic archives into fresh mirrors; never edits the captured inputs.
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { pathToFileURL } from "node:url";

const hash = (b) => createHash("sha256").update(b).digest("hex");
const json = (b) => JSON.parse(b.toString("utf8").replace(/^\uFEFF/, ""));
const normalized = (p) => path.resolve(p.replace(/^\\\\\?\\/, ""));
function childPath(root, name) {
  assert(typeof name === "string" && name && !name.includes("\\"));
  assert(!name.split("/").some((p) => !p || p === "." || p === ".."));
  const full = path.resolve(root, name);
  assert(path.relative(path.resolve(root), full) && !path.relative(path.resolve(root), full).startsWith(".."));
  return full;
}
async function bounded(p, limit = 262144) {
  const meta = await fs.lstat(p);
  assert(meta.isFile() && !meta.isSymbolicLink() && meta.size <= limit, p);
  const b = await fs.readFile(p);
  assert.equal(b.length, meta.size, p);
  return b;
}
async function pinned(pin, limit) {
  const b = await bounded(pin.path, limit);
  assert.equal(b.length, pin.bytes, pin.path);
  assert.equal(hash(b), pin.sha256, pin.path);
  return b;
}
async function inventory(root) {
  const files = [], bytes = new Map();
  let total = 0, nodes = 0;
  async function walk(p) {
    assert(++nodes <= 160);
    const m = await fs.lstat(p, { bigint: true });
    assert(!m.isSymbolicLink());
    if (m.isDirectory()) {
      for (const name of (await fs.readdir(p)).sort()) await walk(path.join(p, name));
    } else {
      assert(m.isFile() && m.size <= 262144n && files.length < 100);
      const b = await fs.readFile(p), name = path.relative(root, p).replaceAll("\\", "/");
      assert.equal(BigInt(b.length), m.size); total += b.length; assert(total <= 2097152);
      files.push({ path: name, bytes: b.length, sha256: hash(b), mtimeNs: String(m.mtimeNs), mode: Number(m.mode & 511n) });
      bytes.set(name, b);
    }
  }
  await walk(root);
  return { files, bytes, totalBytes: total };
}
async function unchanged(root, before) {
  const after = await inventory(root);
  assert.deepEqual(after.files, before.files, root);
  for (const [name, b] of before.bytes) assert.deepEqual(after.bytes.get(name), b, name);
  return after;
}
async function packets(b) {
  const input = new Input({ source: new BufferSource(b), formats: ALL_FORMATS });
  try {
    const tracks = await input.getTracks();
    assert.equal(tracks.length, 1);
    const track = await input.getPrimaryVideoTrack(); assert(track);
    const config = await track.getDecoderConfig(); assert(config?.description);
    const d = config.description;
    const description = ArrayBuffer.isView(d) ? Buffer.from(d.buffer, d.byteOffset, d.byteLength) : Buffer.from(d);
    const result = [];
    for await (const p of new EncodedPacketSink(track).packets()) {
      assert(result.length < 40 && p.data.length <= 65536);
      result.push({ timestampUs: Math.round(p.timestamp * 1e6), durationUs: Math.round(p.duration * 1e6), key: p.type === "key", bytes: p.data.length, sha256: hash(p.data) });
    }
    return { codec: config.codec, width: config.codedWidth, height: config.codedHeight, descriptionBytes: description.length, descriptionSha256: hash(description), packets: result };
  } finally { input.dispose(); }
}

const configPath = process.argv[2];
assert(configPath, "usage: node scripts/native-aborted-export-check.mjs PINNED_CONFIG_JSON");
const config = json(await bounded(configPath, 16384));
assert(config.version === 1 && config.syntheticOnly && config.cases.length === 2);
await pinned(config.binary, 64 * 1024 * 1024);
await pinned(config.parser, 4 * 1024 * 1024);
const { Input, BufferSource, ALL_FORMATS, EncodedPacketSink } = await import(pathToFileURL(path.resolve(config.parser.path)).href);
const root = normalized(config.root);
assert(path.dirname(root) === path.resolve("work") && /^aborted-export-[0-9a-f]{32}$/.test(path.basename(root)));
await fs.mkdir(root); // Existing intent/evidence is never silently replayed.
const save = (p, value) => fs.writeFile(p, JSON.stringify(value, null, 2) + "\n", { flag: "wx" });
const results = [];
try {
  for (const item of config.cases) {
    assert(/^[a-z-]+$/.test(item.label));
    const checkpoint = json(await pinned(item.checkpoint, 16384));
    const originals = json(await pinned(item.originals, 262144));
    const ended = json(await pinned(item.ended, 16384));
    assert(checkpoint.activeProcessAbort && checkpoint.directSyntheticNv12 && checkpoint.mode === "recreate-controller-raw-abort");
    assert(!checkpoint.cameraSourceExercised && !checkpoint.androidCameraClockExercised && !checkpoint.actualMediaRecorder);
    assert(ended.oldProcessAbsent && ended.exactPidAndUidAndStartTicksVerified && ended.oldJoinsDidNotRun && ended.exactTarget.pid === checkpoint.pid);
    assert(originals.allByteCompared && checkpoint.committedFrames === 20 && checkpoint.archiveReport.uncommitted.length === 1);
    const one = path.join(root, item.label), source = path.join(one, "source"), dest = path.join(one, "destination");
    await fs.mkdir(one); await fs.mkdir(source); await fs.mkdir(dest);
    const prefix = "files/" + checkpoint.archive + "/", records = originals.files.filter((f) => f.path.startsWith(prefix));
    assert(records.length >= 12 && records.length <= 50);
    let copiedBytes = 0;
    const inputs = [];
    for (const f of records) {
      const b = await bounded(f.local); assert.equal(b.length, f.bytes); assert.equal(hash(b), f.sha256);
      const name = f.path.slice(prefix.length), target = childPath(source, name);
      await fs.mkdir(path.dirname(target), { recursive: true }); await fs.writeFile(target, b, { flag: "wx" });
      assert.deepEqual(await bounded(target), b); copiedBytes += b.length; assert(copiedBytes <= 2097152);
      inputs.push({ path: name, bytes: b.length, sha256: hash(b), capturedCopy: f.local });
    }
    const base = `local/${checkpoint.recordingId}/${checkpoint.participantId}/`;
    for (const f of checkpoint.recordingFiles) {
      const found = inputs.find((i) => i.path === base + f.path);
      assert(found && found.bytes === f.bytes && found.sha256 === f.sha256);
    }
    assert(!inputs.some((f) => f.path === base + "completion.json"));
    const recordingIds = [...new Set(inputs.filter((f) => /^local\/[^/]+\/[^/]+\/recording.json$/.test(f.path)).map((f) => f.path.split("/")[1]))].sort();
    assert.equal(recordingIds.length - 1, item.expectedSiblingRecordings);
    const before = await inventory(source);
    await save(path.join(one, "source-before.json"), { files: before.files, totalBytes: before.totalBytes, inputs, completion: "Missing", siblingRecordings: recordingIds.filter((id) => id !== checkpoint.recordingId) });

    async function cli(label) {
      const args = [source, dest, checkpoint.recordingId, checkpoint.participantId];
      await pinned(config.binary, 64 * 1024 * 1024);
      await save(path.join(one, label + "-intent.json"), { atUtc: new Date().toISOString(), executable: config.binary, args, noBlindReplay: true });
      let output;
      try { output = execFileSync(config.binary.path, args, { windowsHide: true, timeout: 60000, maxBuffer: 2 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"] }); }
      catch (error) {
        await save(path.join(one, label + "-failed.json"), { status: error.status, signal: error.signal, stdout: error.stdout?.toString(), stderr: error.stderr?.toString(), message: error.message });
        throw error;
      }
      await fs.writeFile(path.join(one, label + "-result.json"), output, { flag: "wx" });
      return json(output);
    }
    async function verify(result) {
      const out = normalized(result.directory), m = result.manifest;
      assert.equal(path.dirname(out), dest); assert.equal(path.basename(out), "recording-" + m.fingerprint);
      assert.equal(m.scope, "recording"); assert.equal(m.formatVersion, 2);
      for (const k of ["sourceComplete", "sessionMembershipVerified", "uncommittedCopied", "retirementAllowed"]) assert.equal(m[k], false, k);
      assert(m.metadataVerified && !m.report.complete && !m.report.coverageVerified && !m.audioTimeline && m.videoTimeline);
      assert.deepEqual(m.report, checkpoint.archiveReport);
      assert.equal(m.media.length, 1); assert.equal(m.report.recording.recordingId, checkpoint.recordingId);
      const expected = new Set(["recording.json"]);
      for (const t of m.report.tracks) {
        expected.add(`tracks/${t.trackId}/track.json`); expected.add(`tracks/${t.trackId}/${t.epochId}/epoch.json`); expected.add(`clocks/${t.clock.id}.json`);
      }
      for (const s of m.report.segments) expected.add(`tracks/${s.trackId}/${s.epochId}/${s.fileName.replace(/\.mp4$/, ".segment.json")}`);
      assert.deepEqual(m.metadata.map((e) => e.path).sort(), [...expected].sort());
      const allowed = new Set(["recording-export.json"]);
      async function exported(f) {
        allowed.add(f.file); const b = await bounded(childPath(out, f.file));
        assert.equal(b.length, f.bytes); assert.equal(hash(b), f.sha256); return b;
      }
      assert.deepEqual(json(await bounded(path.join(out, "recording-export.json"))), m);
      for (const e of m.metadata) { assert(e.valid && !e.issue); assert.deepEqual(await exported(e.output), before.bytes.get(base + e.path)); }
      const timeline = json(await exported(m.videoTimeline));
      assert(!timeline.sourceComplete && !timeline.coverageVerified && !timeline.auxiliaryCopied);
      assert.deepEqual(timeline.uncommitted, checkpoint.archiveReport.uncommitted); assert.equal(timeline.outputs.length, 1);
      const v = timeline.outputs[0], s = m.report.segments[0];
      assert.equal(v.frameCount, 20); assert.equal(v.durationUs, 2000000); assert.equal(v.mediaStartUs, s.mediaStartUs); assert.equal(v.timescale, 1000000);
      const outputBytes = await exported(m.media[0]);
      const sourceBytes = before.bytes.get(base + `tracks/${s.trackId}/${s.epochId}/${s.fileName}`); assert(sourceBytes);
      const a = await packets(sourceBytes), b = await packets(outputBytes);
      assert.deepEqual(b, a); assert.equal(b.width, 1280); assert.equal(b.height, 720); assert.equal(b.packets.length, 20); assert(b.packets[0].key);
      for (let i = 0; i < 20; i++) { assert.equal(b.packets[i].timestampUs, i * 100000); assert.equal(b.packets[i].durationUs, 100000); }
      const tree = await inventory(out), locks = tree.files.filter((f) => f.path.endsWith("/export.lock") || f.path === "export.lock");
      assert.equal(locks.length, 2); assert(locks.every((f) => f.bytes === 0)); for (const f of locks) allowed.add(f.path);
      assert.deepEqual(tree.files.map((f) => f.path).sort(), [...allowed].sort());
      return { directory: out, manifest: m, packetProof: b, packageInventory: tree.files, totalBytes: tree.totalBytes };
    }

    const first = await verify(await cli("first"));
    await unchanged(source, before);
    const packageBefore = await inventory(first.directory);
    const repeat = await verify(await cli("repeat"));
    assert.equal(first.directory, repeat.directory); assert.deepEqual(first.manifest, repeat.manifest);
    await unchanged(first.directory, packageBefore); await unchanged(source, before);
    for (const f of records) { const b = await bounded(f.local); assert.equal(hash(b), f.sha256); }
    const after = await inventory(source);
    await save(path.join(one, "source-after.json"), { files: after.files, totalBytes: after.totalBytes, allSourceBytesAndMtimesUnchanged: true });
    const result = { label: item.label, capturedFixtureId: checkpoint.id, recordingId: checkpoint.recordingId, participantId: checkpoint.participantId, source, sourceFiles: before.files.length, sourceBytes: before.totalBytes,
      siblingRecordingsNotExported: item.expectedSiblingRecordings, sourceCompletion: "Missing", uncommittedFiles: checkpoint.archiveReport.uncommitted, pendingJournalsRetained: before.files.filter((f) => f.path.startsWith(base) && f.path.endsWith(".pending.json")),
      sourceBytesAndMtimesUnchanged: true, capturedInputsUnchanged: true, repeatedDirectoryAndFingerprintIdentical: true, allPackageBytesAndMtimesUnchangedOnRepeat: true,
      independentEncodedPacketsAndTimesAndAvccExact: true, newPixelDecodePerformed: false, first, repeated: { directory: repeat.directory, fingerprint: repeat.manifest.fingerprint }, cliInvocations: 2 };
    results.push(result); await save(path.join(one, "verified.json"), result);
  }
  const result = { atUtc: new Date().toISOString(), allChecksPassed: true, cases: results, cliInvocations: results.length * 2, syntheticCopiesOnly: true, originalInputsUnchanged: true,
    sourceComplete: false, uncommittedCopied: false, retirementAllowed: false, noEmulatorOrSensorOrProductStarted: true, actualAndroidExportOrUiTested: false, interruptedExportOrPowerLossTested: false, newPixelDecodePerformed: false };
  await save(path.join(root, "verification.json"), result);
  console.log(JSON.stringify({ root, allChecksPassed: true, cases: results.length, cliInvocations: result.cliInvocations, independentSourcePackets: results.length * 20, immutableSourceFiles: results.reduce((n, c) => n + c.sourceFiles, 0), immutableSourceBytes: results.reduce((n, c) => n + c.sourceBytes, 0) }));
} catch (error) {
  await save(path.join(root, "failure.json"), { atUtc: new Date().toISOString(), message: error.message, stack: error.stack, completedCases: results.map((c) => c.label), doNotBlindlyRerun: true });
  throw error;
}
