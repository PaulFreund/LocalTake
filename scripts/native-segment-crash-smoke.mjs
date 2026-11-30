// Explicit synthetic CommitStage stops; optional normal Slint repair callbacks.
// No capture devices or RTC. Every terminated process is an exact owned child.
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import { spawn, spawnSync } from "node:child_process";
import { setTimeout as delay } from "node:timers/promises";
import {
  Input,
  BufferSource,
  ALL_FORMATS,
  EncodedPacketSink,
} from "mediabunny";

assert.equal(process.platform, "win32");
const config = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
const uiRepair = config.uiRepair === true;
const work = path.resolve("work"),
  binary = path.resolve(config.binary.path);
const hash = (b) => createHash("sha256").update(b).digest("hex");
const save = (p, v) =>
  fs.writeFileSync(p, JSON.stringify(v, null, 2) + "\n", { flag: "wx" });
const json = (p) => JSON.parse(fs.readFileSync(p, "utf8"));
const canonical = (value) => {
  const resolved = path.resolve(value);
  return (
    resolved.startsWith("\\\\?\\") ? resolved.slice(4) : resolved
  ).toLowerCase();
};
function pin(p) {
  const b = fs.readFileSync(p);
  return { path: p, bytes: b.length, sha256: hash(b) };
}
function verify(p) {
  const actual = pin(p.path);
  assert.equal(actual.bytes, p.bytes);
  assert.equal(actual.sha256, p.sha256, p.path);
}
verify(config.binary);
verify(config.snapshot);
if (uiRepair) {
  verify(config.ui);
  const ui = path.resolve(config.ui.path);
  assert.equal(path.dirname(path.dirname(ui)), work);
  assert(
    path
      .basename(path.dirname(ui))
      .startsWith("native-archive-repair-ui-binary-"),
  );
}
for (const p of json(config.snapshot.path).sources) verify(p);
assert.equal(path.dirname(path.dirname(binary)), work);
assert(
  path
    .basename(path.dirname(binary))
    .startsWith("native-segment-crash-core-binary-"),
);
assert.equal(path.basename(binary), "core.exe");
const root = path.resolve(config.root);
assert.equal(path.dirname(root), work);
assert(path.basename(root).startsWith("native-segment-crash-run-"));
assert(!fs.existsSync(root));
fs.mkdirSync(root);
const fn =
  "original_sender_tests::crash_tests::native_segment_commit_process_stage";
const children = new Set(),
  lifetimes = [],
  cases = [],
  started = Date.now();
function launch(caseRoot, phase) {
  verify(config.binary);
  const out = fs.openSync(path.join(caseRoot, phase + "-stdout.log"), "wx"),
    err = fs.openSync(path.join(caseRoot, phase + "-stderr.log"), "wx");
  const before = Date.now();
  const child = spawn(
    binary,
    [fn, "--exact", "--ignored", "--nocapture", "--test-threads=1"],
    {
      windowsHide: true,
      env: {
        ...process.env,
        LOCALTAKE_SEGMENT_CRASH_SYNTHETIC: "true",
        LOCALTAKE_SEGMENT_CRASH_ROOT: caseRoot,
        LOCALTAKE_SEGMENT_CRASH_PHASE: phase,
      },
      stdio: ["ignore", out, err],
    },
  );
  child.window = { before, after: Date.now() };
  children.add(child);
  child.done = new Promise((resolve) => {
    child.once("error", (e) => {
      child.failure = String(e);
    });
    child.once("close", (code, signal) => {
      children.delete(child);
      fs.closeSync(out);
      fs.closeSync(err);
      const r = {
        phase,
        pid: child.pid,
        code,
        signal,
        failure: child.failure ?? null,
      };
      save(path.join(caseRoot, phase + "-exit.json"), r);
      resolve(r);
    });
  });
  return child;
}
function observe(child) {
  const result = spawnSync(
    "pwsh",
    [
      "-NoLogo",
      "-NoProfile",
      "-File",
      "scripts/native-owned-process-proof.ps1",
      "-TaskProcessId",
      String(child.pid),
    ],
    { windowsHide: true, encoding: "utf8", timeout: 15000 },
  );
  assert.equal(result.status, 0, result.stderr);
  return JSON.parse(result.stdout);
}
function launchUI(caseRoot, mode) {
  verify(config.ui);
  const phase = "ui-" + mode;
  const out = fs.openSync(path.join(caseRoot, phase + "-stdout.log"), "wx");
  const err = fs.openSync(path.join(caseRoot, phase + "-stderr.log"), "wx");
  const child = spawn(config.ui.path, [caseRoot, mode], {
    windowsHide: true,
    env: { ...process.env, SLINT_BACKEND: "winit-software" },
    stdio: ["ignore", out, err],
  });
  children.add(child);
  child.done = new Promise((resolve) => {
    child.once("error", (e) => {
      child.failure = String(e);
    });
    child.once("close", (code, signal) => {
      children.delete(child);
      fs.closeSync(out);
      fs.closeSync(err);
      const result = {
        phase,
        pid: child.pid,
        code,
        signal,
        failure: child.failure ?? null,
      };
      save(path.join(caseRoot, phase + "-exit.json"), result);
      resolve(result);
    });
  });
  return child;
}
async function repairThroughUI(caseRoot, item, valid) {
  // Keep an actual byte copy of the interrupted layout before normal repair
  // retires any identical staging name. Previous-run archives stay untouched.
  const source = path.join(caseRoot, "source"),
    beforeRoot = path.join(caseRoot, "pre-repair-source");
  fs.cpSync(source, beforeRoot, {
    recursive: true,
    errorOnExist: true,
    force: false,
    filter: (p) => !p.endsWith(".lock"),
  });
  const savedLayout = walk(beforeRoot);
  save(path.join(caseRoot, "pre-repair-layout.json"), savedLayout);
  const first = await launchUI(caseRoot, "first").done;
  assert.equal(
    first.code,
    0,
    fs.readFileSync(path.join(caseRoot, "ui-first-stdout.log"), "utf8") +
      fs.readFileSync(path.join(caseRoot, "ui-first-stderr.log"), "utf8"),
  );
  const proof = json(path.join(caseRoot, "ui-first-proof.json")),
    returned = json(path.join(caseRoot, "ui-first-returned.json"));
  assert(
    proof.passed &&
      proof.realSlintCallbacksAndNormalSession &&
      returned.actorJoined &&
      returned.archiveReopened &&
      returned.profileReopened,
  );
  assert(!returned.report.complete && !returned.report.coverageVerified);
  const segments = returned.report.segments.length;
  const manifest = json(
    path.join(proof.exportDirectory, "recording-export.json"),
  );
  const media = [
    await checkExport(
      { directory: proof.exportDirectory, manifest },
      item.kind,
      segments,
    ),
  ];
  for (const p of valid) verify(p);
  const after = walk(source, (p) => !p.endsWith(".lock")),
    exported = walk(path.join(caseRoot, "export"));
  const choice = pin(path.join(caseRoot, "profile", "archive-choice.json"));
  save(path.join(caseRoot, "after-recovery-files.json"), after);
  const again = await launchUI(caseRoot, "reopen").done;
  assert.equal(
    again.code,
    0,
    fs.readFileSync(path.join(caseRoot, "ui-reopen-stdout.log"), "utf8") +
      fs.readFileSync(path.join(caseRoot, "ui-reopen-stderr.log"), "utf8"),
  );
  const reopened = json(path.join(caseRoot, "ui-reopen-proof.json")),
    closed = json(path.join(caseRoot, "ui-reopen-returned.json"));
  assert(
    reopened.archiveChoiceRestoredWithoutReselection &&
      closed.actorJoined &&
      closed.archiveReopened &&
      closed.profileReopened,
  );
  assert.equal(reopened.repair.repairedSegments, 0);
  assert.deepEqual(closed.report.segments, returned.report.segments);
  for (const p of [...after, ...exported, ...savedLayout, choice]) verify(p);
  assert.deepEqual(
    walk(source, (p) => !p.endsWith(".lock")),
    after,
  );
  assert.deepEqual(walk(path.join(caseRoot, "export")), exported);
  if (item.negative !== "none") {
    const n = json(path.join(caseRoot, "negative-input.json"));
    verify(n.after ?? n.file);
  }
  return {
    ...item,
    caseRoot,
    segments,
    repaired: proof.repair.repairedSegments,
    repair: proof.repair,
    media,
    normalProcessExit0: 2,
    intentionalAbortNotTestPass: true,
    normalSlintRepairAndExportCallbacks: true,
    rememberedChoiceReopened: true,
    preRepairLayoutRetained: true,
  };
}
function guard(child, proof) {
  assert(child.exitCode === null && child.signalCode === null);
  const p = proof.root;
  assert(p);
  assert.equal(p.processId, child.pid);
  assert.equal(p.parentProcessId, process.pid);
  assert.equal(
    path.resolve(p.executablePath).toLowerCase(),
    binary.toLowerCase(),
  );
  const birth = Date.parse(p.creationUtc);
  assert(
    birth >= child.window.before - 1500 && birth <= child.window.after + 1500,
  );
  assert.deepEqual(proof.descendantIds, []);
  verify(config.binary);
  return p;
}
async function checkpoint(child, caseRoot) {
  const file = path.join(caseRoot, "checkpoint.json"),
    end = Date.now() + 25000;
  while (Date.now() < end) {
    if (fs.existsSync(file)) {
      try {
        return json(file);
      } catch {}
    }
    assert(
      child.exitCode === null && child.signalCode === null,
      fs.readFileSync(path.join(caseRoot, "capture-stderr.log"), "utf8"),
    );
    await delay(25);
  }
  throw Error("bounded checkpoint timeout");
}
async function stopAt(child, caseRoot, ready) {
  const first = observe(child),
    a = guard(child, first);
  assert.equal(ready.pid, child.pid);
  assert.equal(
    path.resolve(ready.executable).toLowerCase(),
    binary.toLowerCase(),
  );
  assert.equal(canonical(ready.root), canonical(caseRoot));
  assert(
    ready.syntheticOnly &&
      !ready.callbackReturnsNormally &&
      !ready.normalShutdownClaimed,
  );
  const final = observe(child),
    b = guard(child, final);
  assert.deepEqual(b, a);
  save(path.join(caseRoot, "kill-intent.json"), {
    first,
    final,
    binary: config.binary,
    checkpoint: ready,
    plannedSyntheticStop: true,
  });
  assert(child.kill("SIGKILL"));
  const result = await child.done;
  assert(result.code !== 0 || result.signal !== null);
  const gone = observe(child);
  assert(
    !gone.observed.some(
      (p) =>
        p.processId === a.processId &&
        p.creationUtc === a.creationUtc &&
        p.executablePath === a.executablePath,
    ),
  );
  save(path.join(caseRoot, "kill-observed.json"), {
    result,
    gone,
    normalShutdownClaimed: false,
  });
  lifetimes.push({ ...a, caseRoot, intentional: true });
}
function walk(root, filter = () => true) {
  const out = [];
  function visit(dir) {
    for (const name of fs.readdirSync(dir).sort()) {
      const p = path.join(dir, name),
        s = fs.lstatSync(p);
      assert(!s.isSymbolicLink());
      if (s.isDirectory()) visit(p);
      else if (filter(p)) out.push(pin(p));
    }
  }
  visit(root);
  return out;
}
async function packets(file) {
  const input = new Input({
    source: new BufferSource(fs.readFileSync(file)),
    formats: ALL_FORMATS,
  });
  try {
    const track = await input.getPrimaryVideoTrack();
    assert(track);
    const out = [];
    for await (const p of new EncodedPacketSink(track).packets())
      out.push({
        type: p.type,
        timestamp: p.timestamp,
        duration: p.duration,
        sha256: hash(p.data),
      });
    return out;
  } finally {
    input.dispose();
  }
}
const reference = await packets("tests/fixtures/h264-2s.mp4");
assert.equal(reference.length, 20);
async function checkExport(result, kind, segments) {
  const media = result.manifest.media;
  assert.equal(media.length, 1);
  const file = path.join(result.directory, media[0].file);
  verify({ ...media[0], path: file, bytes: media[0].bytes });
  if (kind === "audio") {
    const b = fs.readFileSync(file);
    assert.equal(b.toString("ascii", 0, 4), "RIFF");
    assert.equal(b.readUInt16LE(20), 3);
    assert.equal(b.readUInt16LE(22), 2);
    assert.equal(b.readUInt32LE(24), 48000);
    assert.equal(b.length, 56 + segments * 4800 * 8);
    for (let n = 0; n < segments * 4800; n++) {
      assert.equal(
        b.readFloatLE(56 + n * 8),
        Math.fround((((n % 4800) % 101) - 50) / 100),
      );
      assert.equal(b.readFloatLE(60 + n * 8), -0.25);
    }
    return {
      file: pin(file),
      independentPcmFrames: segments * 4800,
      channels: 2,
      rate: 48000,
    };
  }
  const actual = await packets(file);
  assert.equal(actual.length, segments * reference.length);
  for (let n = 0; n < actual.length; n++) {
    const expected = reference[n % 20];
    assert.equal(actual[n].sha256, expected.sha256);
    assert.equal(actual[n].type, expected.type);
    assert(
      Math.abs(
        actual[n].timestamp - (expected.timestamp + 2 * Math.floor(n / 20)),
      ) < 0.000001,
    );
    assert(Math.abs(actual[n].duration - expected.duration) < 0.000001);
  }
  return {
    file: pin(file),
    independentlyParsedAvcPackets: actual.length,
    visualDecodeNotClaimed: true,
  };
}
let error;
try {
  const matrix = [
    ...["audio", "video", "screen"].flatMap((kind) =>
      ["mediaSynced", "mediaPublished"].map((stage) => ({
        kind,
        stage,
        negative: "none",
      })),
    ),
    { kind: "audio", stage: "receiptPublished", negative: "none" },
    { kind: "audio", stage: "unfinalized", negative: "none" },
    { kind: "audio", stage: "mediaSynced", negative: "corrupt" },
    { kind: "audio", stage: "mediaSynced", negative: "collision" },
  ];
  for (const item of matrix) {
    const caseRoot = path.join(
      work,
      "native-segment-crash-case-" + randomUUID().replaceAll("-", ""),
    );
    fs.mkdirSync(caseRoot);
    for (const name of ["export", "received", "received-export"])
      fs.mkdirSync(path.join(caseRoot, name));
    save(path.join(caseRoot, "config.json"), {
      ...item,
      destinationId: randomUUID(),
    });
    const child = launch(caseRoot, "capture"),
      ready = await checkpoint(child, caseRoot);
    assert.equal(ready.stage, item.stage);
    await stopAt(child, caseRoot, ready);
    const f = json(path.join(caseRoot, "fixture.json")),
      epoch = path.join(
        caseRoot,
        "source",
        "local",
        f.recording.recordingId,
        f.recording.participantId,
        "tracks",
        f.track.trackId,
        f.track.epochId,
      );
    const raw = walk(path.join(caseRoot, "source"));
    save(path.join(caseRoot, "after-abort-files.json"), raw);
    const candidatePath = path.join(epoch, ".sequence-000001.json");
    assert.equal(fs.existsSync(candidatePath), item.stage !== "unfinalized");
    if (item.stage !== "unfinalized") {
      const candidate = json(candidatePath),
        final = path.join(epoch, candidate.fileName),
        receipt = final.replace(/\.(wav|mp4)$/, ".segment.json");
      assert.equal(fs.existsSync(final), item.stage !== "mediaSynced");
      assert.equal(fs.existsSync(receipt), item.stage === "receiptPublished");
      const staged = raw.find(
        (p) =>
          path.basename(p.path).startsWith(".uncommitted-") &&
          p.path.endsWith(item.kind === "audio" ? ".wav" : ".mp4"),
      );
      const bytes = fs.readFileSync(fs.existsSync(final) ? final : staged.path);
      assert.equal(bytes.length, candidate.byteLength);
      assert.equal(hash(bytes), candidate.sha256);
      if (item.negative === "corrupt") {
        const changed = Buffer.from(bytes);
        changed[changed.length - 1] ^= 1;
        fs.writeFileSync(staged.path, changed);
        save(path.join(caseRoot, "negative-input.json"), {
          type: "corrupt-own-synthetic-staging",
          before: staged,
          after: pin(staged.path),
        });
      }
      if (item.negative === "collision") {
        const blocker = Buffer.from("own synthetic destination conflict");
        fs.writeFileSync(final, blocker, { flag: "wx" });
        save(path.join(caseRoot, "negative-input.json"), {
          type: "preserve-conflicting-own-destination",
          file: pin(final),
        });
      }
    }
    const valid = raw.filter(
      (p) =>
        p.path.endsWith(".segment.json") ||
        path.basename(p.path) === f.baseline.fileName,
    );
    for (const p of valid) verify(p);
    if (uiRepair) {
      const result = await repairThroughUI(caseRoot, item, valid);
      cases.push(result);
      save(path.join(caseRoot, "case-result.json"), result);
      console.log(
        JSON.stringify({
          kind: item.kind,
          stage: item.stage,
          negative: item.negative,
          segments: result.segments,
          repaired: result.repaired,
          normalSlintRepair: true,
          passed: true,
        }),
      );
      continue;
    }
    const rec = launch(caseRoot, "recover"),
      recExit = await rec.done;
    assert.equal(
      recExit.code,
      0,
      fs.readFileSync(path.join(caseRoot, "recover-stdout.log"), "utf8") +
        fs.readFileSync(path.join(caseRoot, "recover-stderr.log"), "utf8"),
    );
    const proof = json(path.join(caseRoot, "recovery-proof.json"));
    assert(!proof.completionInvented);
    assert.equal(proof.normalEndAcks, 1);
    const segments = proof.report.segments.length;
    const media = [
      await checkExport(proof.sourceExport, item.kind, segments),
      await checkExport(proof.receivedExport, item.kind, segments),
    ];
    for (const p of valid) verify(p);
    const after = walk(
      path.join(caseRoot, "source"),
      (p) => !p.endsWith(".lock"),
    );
    save(path.join(caseRoot, "after-recovery-files.json"), after);
    const exportedBeforeReopen = [
      ...walk(path.join(caseRoot, "export")),
      ...walk(path.join(caseRoot, "received-export")),
    ];
    const re = launch(caseRoot, "reopen"),
      reExit = await re.done;
    assert.equal(
      reExit.code,
      0,
      fs.readFileSync(path.join(caseRoot, "reopen-stdout.log"), "utf8") +
        fs.readFileSync(path.join(caseRoot, "reopen-stderr.log"), "utf8"),
    );
    for (const p of after) verify(p);
    assert.deepEqual(
      walk(path.join(caseRoot, "source"), (p) => !p.endsWith(".lock")),
      after,
    );
    for (const p of exportedBeforeReopen) verify(p);
    assert.deepEqual(
      [
        ...walk(path.join(caseRoot, "export")),
        ...walk(path.join(caseRoot, "received-export")),
      ],
      exportedBeforeReopen,
    );
    cases.push({
      ...item,
      caseRoot,
      segments,
      repair: proof.recovery,
      offeredFiles: proof.offeredFiles,
      media,
      normalProcessExit0: 2,
      intentionalAbortNotTestPass: true,
    });
    save(path.join(caseRoot, "case-result.json"), cases.at(-1));
    console.log(
      JSON.stringify({
        kind: item.kind,
        stage: item.stage,
        negative: item.negative,
        segments,
        repaired: proof.recovery.repaired,
        passed: true,
      }),
    );
  }
} catch (e) {
  error = String(e.stack ?? e);
  save(path.join(root, "failure-observed.json"), {
    error,
    atUtc: new Date().toISOString(),
  });
  console.error(error);
}
// No unguarded cleanup kill: failed fixture children finish their bounded hold.
for (const child of children) await child.done;
save(path.join(root, "result.json"), {
  atUtc: new Date().toISOString(),
  elapsedMs: Date.now() - started,
  binary: config.binary,
  snapshot: config.snapshot,
  cases,
  lifetimes,
  intentionalNativeAborts: lifetimes.length,
  remainingChildren: children.size,
  error,
  passed: !error,
  fixtureAndProtocolOnly: !uiRepair,
  rtcSlintAndPhysicalCaptureNotExecuted: !uiRepair,
  slintRepairCallbacksExecuted: uiRepair,
  rtcAndPhysicalCaptureNotExecuted: true,
});
console.log(
  JSON.stringify({
    root,
    cases: cases.length,
    elapsedMs: Date.now() - started,
    error,
    remainingChildren: children.size,
  }),
);
if (error) process.exitCode = 1;
