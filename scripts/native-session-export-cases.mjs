// Reuse the isolated originals harness, actual Rust exporter and Web decoders.
import assert from "node:assert/strict";
import { randomUUID, createHash } from "node:crypto";
import {
  cp,
  mkdir,
  readFile,
  readdir,
  stat,
  writeFile,
} from "node:fs/promises";
import { join, resolve } from "node:path";
import { once } from "node:events";
import { verifyStructuredMetadata } from "./native-structured-metadata-cases.mjs";
import { verifySessionClockEvidence } from "./native-session-clock-cases.mjs";

export async function sessionExportCases({
  Probe,
  root,
  browser,
  launch,
  stop,
  extension,
  cases,
  source,
  fixture,
  audio,
  pcm,
  recording,
  files,
  decodedWav,
  decodedMp4,
  videoDecodedExpected,
  uiEnabled = false,
}) {
  const directory = join(root, "session-export-source");
  await cp(source, directory, { recursive: true });
  const host = recording.participantId;
  const guest = randomUUID(),
    missing = randomUUID(),
    empty = randomUUID(),
    extra = randomUUID();
  const state = {
    roomId: recording.roomId,
    name: "Synthetischer Sitzungsexport",
    archiveDestinationId: host,
    peers: [host, guest, missing, empty].map((id, i) => ({
      id,
      name: i ? "Gleicher Gastname" : "Host ÄΩ 😀",
      role: i ? "guest" : "host",
      connected: true,
      ready: false,
      archiveReady: false,
      recording: null,
    })),
    take: {
      id: recording.recordingId,
      createdAt: recording.createdAt,
      commandId: randomUUID(),
      phase: "done",
      participants: [host, guest, missing, empty],
      ready: [],
    },
  };
  async function add(id, media) {
    const data = fixture();
    data.recording = {
      ...recording,
      participantId: id,
      participantName: "Gleicher Gastname",
      trackIds: [data.audio.trackId],
    };
    const probe = new Probe(directory);
    await probe.wait("ready");
    await probe.request(
      { type: "init", recording: data.recording, tracks: [data.audio] },
      "initialized",
    );
    if (media) await audio(probe, data.audio, 0, 0, pcm());
    await probe.close();
    return data;
  }
  await add(guest, true);
  await add(empty, false);
  await add(extra, false);
  let probe = new Probe(directory);
  await probe.wait("ready");
  await probe.request(
    { type: "session.remember", state, own: host },
    "session.remember",
  );
  await probe.close();
  let sourceFiles = await files(directory);
  const target = join(root, "session-export");
  await mkdir(target);
  async function cli(destination, succeeds = true) {
    const child = launch(
      resolve(`target/debug/examples/session_export${extension}`),
      [directory, destination, recording.recordingId],
      process.env,
      true,
    );
    let result = "";
    child.stdout.on("data", (b) => {
      result += b;
      assert(result.length <= 256 * 1024);
    });
    child.stdin.end();
    const [code] = await once(child, "close");
    if (!succeeds) {
      assert.notEqual(code, 0);
      return;
    }
    assert.equal(code, 0, child.errors);
    return JSON.parse(result);
  }
  const digest = (b) => createHash("sha256").update(b).digest("hex");
  async function verifyFile(root, file) {
    const bytes = await readFile(join(root, file.file));
    assert.equal(bytes.length, file.bytes);
    assert.equal(digest(bytes), file.sha256);
    return bytes;
  }
  async function verify(result, decode = false) {
    const m = result.manifest;
    const clockEvidence = await verifySessionClockEvidence({
      ...result,
      browser: decode ? browser : undefined,
    });
    assert.equal(m.scope, "session");
    assert.equal(m.rosterVerified, true);
    assert.equal(m.sourceComplete, false);
    assert.equal(m.retirementAllowed, false);
    assert.equal(m.timelineAligned, false);
    assert.equal(m.uncommittedCopied, false);
    assert.deepEqual(m.additionalParticipants, [extra]);
    assert.deepEqual(
      JSON.parse(
        await readFile(join(result.directory, "session-export.json"), "utf8"),
      ),
      m,
    );
    const roster = await verifyFile(result.directory, m.roster);
    assert.deepEqual(
      roster,
      await readFile(
        join(directory, "local", recording.recordingId, "session.json"),
      ),
    );
    let media = 0,
      videoFrames = 0,
      audioFrames = 0;
    for (const p of m.participants) {
      assert.equal(p.name, state.peers.find((peer) => peer.id === p.id).name);
      if (!p.package) {
        assert.equal(p.id, missing);
        assert.equal(p.status, "missing");
        continue;
      }
      const child = JSON.parse(await verifyFile(result.directory, p.package));
      const childRoot = join(result.directory, p.package.file.split("/")[0]);
      await verifyStructuredMetadata({
        manifest: child,
        directory: childRoot,
        sourceBase: join(directory, "local", recording.recordingId, p.id),
        browser: decode ? browser : undefined,
      });
      assert.equal(child.report.recording.recordingId, recording.recordingId);
      assert.equal(child.report.recording.participantId, p.id);
      assert.equal(child.sessionMembershipVerified, false);
      assert.equal(child.retirementAllowed, false);
      assert.equal(p.status, p.id === empty ? "empty" : "partial");
      assert.equal(p.mediaFiles, child.media.length);
      media += child.media.length;
      assert.equal(p.metadataFiles, child.metadata.length);
      assert.equal(
        p.invalidMetadata,
        child.metadata.filter((m) => !m.valid).length,
      );
      assert.equal(
        p.mediaBytes,
        child.media.reduce((n, f) => n + f.bytes, 0),
      );
      for (const entry of child.metadata) {
        const bytes = await verifyFile(childRoot, entry.output);
        assert.deepEqual(
          bytes,
          await readFile(
            join(directory, "local", recording.recordingId, p.id, entry.path),
          ),
        );
      }
      for (const f of [child.audioTimeline, child.videoTimeline].filter(
        Boolean,
      ))
        await verifyFile(childRoot, f);
      let index = 0;
      for (const f of child.media) {
        const bytes = await verifyFile(childRoot, f);
        if (!decode) continue;
        if (f.file.endsWith(".wav")) {
          const decoded = await decodedWav(bytes);
          assert.equal(decoded.frames, 96000);
          assert.equal(decoded.hash, digest(pcm()));
          audioFrames += decoded.frames;
        } else {
          const decoded = await decodedMp4(bytes);
          assert.deepEqual(decoded, videoDecodedExpected[index++]);
          videoFrames += decoded.frames.length;
        }
      }
    }
    assert.equal(media, 4);
    if (decode) {
      assert.equal(audioFrames, 192000);
      assert.equal(videoFrames, 120);
    }
    return { media, audioFrames, videoFrames, clockEvidence };
  }
  const first = await cli(target);
  const decoded = await verify(first, true);
  if (uiEnabled) {
    const child = launch(
      resolve(`target/debug/examples/session_export_ui_smoke${extension}`),
      [root, directory],
      process.env,
      true,
    );
    let output = "";
    child.stdout.on("data", (bytes) => {
      output += bytes;
      assert(output.length <= 256 * 1024);
    });
    child.stdin.end();
    const deadline = setTimeout(() => child.kill(), 60000);
    let code;
    try {
      [code] = await once(child, "close");
    } finally {
      clearTimeout(deadline);
    }
    assert.equal(code, 0, child.errors);
    assert(
      output.includes(
        "Owned session export worker joined; archive/profile leases released.",
      ),
    );
    const ui = JSON.parse(
      output
        .split(/\r?\n/)
        .find((line) => line.startsWith("{") && line.includes('"passed":true')),
    );
    for (const key of [
      "passed",
      "explicitSessionSelection",
      "sameSessionNamesDistinctIds",
      "noParticipantId",
      "missingEmptyPartialAndAdditionalRendered",
      "fullIdsRendered",
      "invalidMetadataRendered",
      "repeatPreservedBytesAndMtime",
      "rosterConflictRenderedAndPreserved",
      "previousSuccessCleared",
      "rosterOnlyExportRendered",
      "clockEvidenceRendered",
      "sourcePreserved",
    ])
      assert.equal(ui[key], true, key);
    assert.equal(ui.physicalDevicesOpened, false);
    assert.equal(ui.networkOpened, false);
    const m = JSON.parse(
      await readFile(join(ui.exportDirectory, "session-export.json"), "utf8"),
    );
    const decoded = await verify(
      { directory: ui.exportDirectory, manifest: m },
      true,
    );
    const rosterOnly = JSON.parse(
      await readFile(
        join(ui.rosterOnlyDirectory, "session-export.json"),
        "utf8",
      ),
    );
    assert.equal(rosterOnly.recordingId, ui.rosterOnlyRecording);
    assert.equal(rosterOnly.participants.length, 2);
    assert(
      rosterOnly.participants.every(
        (p) =>
          p.status === "missing" && p.package === null && p.mediaFiles === 0,
      ),
    );
    assert.equal(rosterOnly.sourceComplete, false);
    assert.equal(rosterOnly.retirementAllowed, false);
    await verifySessionClockEvidence({
      manifest: rosterOnly,
      directory: ui.rosterOnlyDirectory,
      browser,
    });
    assert.deepEqual(
      await verifyFile(ui.rosterOnlyDirectory, rosterOnly.roster),
      await readFile(
        join(
          ui.sourceDirectory,
          "local",
          ui.rosterOnlyRecording,
          "session.json",
        ),
      ),
    );
    assert.deepEqual(await files(directory), sourceFiles);
    cases.push({
      case: "Slint roster-bound session export with owned actor and independent Web decode",
      ...ui,
      ...decoded,
      ownerJoinAndLeaseRelease: true,
      sourceFixturePreserved: true,
      allPublishedHashesVerified: true,
    });
    cases.push({
      case: "Slint roster-only session export without participant originals",
      expected: 2,
      missing: 2,
      media: 0,
      directory: ui.rosterOnlyDirectory,
      rosterByteExact: true,
      sourcePreserved: true,
      ownerJoinAndLeaseRelease: true,
    });
  }
  const sourceBefore = await files(directory);
  assert.deepEqual(sourceBefore, sourceFiles);
  const paths = [];
  async function inventory(root) {
    for (const entry of await readdir(root, { withFileTypes: true })) {
      const path = join(root, entry.name);
      if (entry.isDirectory()) await inventory(path);
      else if (!entry.name.endsWith(".lock"))
        paths.push([path, await readFile(path), (await stat(path)).mtimeMs]);
    }
  }
  await inventory(first.directory);
  const repeat = await cli(target);
  assert.deepEqual(repeat, first);
  for (const [path, bytes, time] of paths) {
    assert.deepEqual(await readFile(path), bytes);
    assert.equal((await stat(path)).mtimeMs, time);
  }
  assert(
    !(await stat(join(directory, "local", recording.recordingId, missing)).then(
      () => true,
      (e) => {
        if (e.code === "ENOENT") return false;
        throw e;
      },
    )),
  );
  cases.push({
    case: "session export binds four expected IDs, missing/empty/partial and additional IDs",
    ...decoded,
    rosterByteExact: true,
    sameGuestNamesDistinctIds: true,
    repeatPreservedBytesAndMtime: true,
    sourcePreserved: true,
  });
  for (const [stage, count] of [
    ["sessionExportSourceVerified", 1],
    ["sessionExportRosterSynced", 1],
    ["sessionExportRosterPublished", 1],
    ["sessionExportMediaSynced", 1],
    ["sessionExportMediaPublished", 1],
    ["sessionExportMetadataSynced", 1],
    ["sessionExportMetadataPublished", 1],
    ["sessionExportParticipantPublished", 1],
    ["sessionExportParticipantPublished", 2],
    ["sessionExportManifestSynced", 1],
    ["sessionExportManifestPublished", 1],
  ]) {
    const destination = join(root, `${stage}-${count}`);
    await mkdir(destination);
    probe = new Probe(directory, {
      ...process.env,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: stage,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_COUNT: String(count),
    });
    await probe.wait("ready");
    const after = probe.send({
      type: "session.export",
      recordingId: recording.recordingId,
      destination,
    });
    await probe.wait(
      (v) => v.event === "stage" && v.stage === stage && v.paused,
      after,
    );
    const marker = join(
      destination,
      `session-${first.manifest.fingerprint}`,
      "session-export.json",
    );
    const exists = await stat(marker).then(
      () => true,
      (e) => {
        if (e.code === "ENOENT") return false;
        throw e;
      },
    );
    assert.equal(exists, stage === "sessionExportManifestPublished");
    await stop(probe.child);
    const resumed = await cli(destination);
    assert.deepEqual(resumed.manifest, first.manifest);
    await verify(resumed);
    assert.deepEqual(await files(directory), sourceFiles);
    const childDirs = (await readdir(resumed.directory)).filter((n) =>
      n.startsWith("recording-"),
    );
    assert.equal(childDirs.length, 3);
    cases.push({
      case: `session export process terminated at ${stage} occurrence ${count}`,
      resumed: true,
      canonicalParticipants: 3,
      canonicalMedia: 4,
      sourcePreserved: true,
      markerOnlyAfterCommit: exists,
    });
  }
  for (const role of [
    "roster",
    "session-marker",
    "child-marker",
    "media",
    "empty-metadata",
  ]) {
    const destination = join(root, `session-conflict-${role}`);
    await mkdir(destination);
    const result = await cli(destination);
    const childMember = result.manifest.participants.find((p) => p.id === host);
    const childMarker = join(result.directory, childMember.package.file);
    const child = JSON.parse(await readFile(childMarker, "utf8"));
    const childRoot = join(
      result.directory,
      childMember.package.file.split("/")[0],
    );
    const path =
      role === "roster"
        ? join(result.directory, "session.json")
        : role === "session-marker"
          ? join(result.directory, "session-export.json")
          : role === "child-marker"
            ? childMarker
            : join(
                childRoot,
                role === "media"
                  ? child.media[0].file
                  : child.metadata.find((m) => m.output.bytes === 0).output
                      .file,
              );
    const markerPath = join(result.directory, "session-export.json"),
      marker = await readFile(markerPath);
    const raw = await readFile(path),
      changed = raw.length ? Buffer.from(raw) : Buffer.from("x");
    if (raw.length) changed[0] ^= 1;
    await writeFile(path, changed);
    await cli(destination, false);
    assert.deepEqual(await readFile(path), changed);
    if (role !== "session-marker")
      assert.deepEqual(await readFile(markerPath), marker);
    assert.deepEqual(await files(directory), sourceFiles);
  }
  cases.push({
    case: "session export refuses changed roster, session/child marker, media and empty metadata",
    conflicts: 5,
    sourcePreserved: true,
  });
  const oldMarker = await readFile(
    join(first.directory, "session-export.json"),
  );
  await add(missing, true);
  sourceFiles = await files(directory);
  const arrived = await cli(target);
  assert.notEqual(arrived.directory, first.directory);
  assert.equal(
    arrived.manifest.participants.find((p) => p.id === missing).status,
    "partial",
  );
  assert.equal(
    arrived.manifest.participants.find((p) => p.id === missing).mediaFiles,
    1,
  );
  assert.deepEqual(
    await readFile(join(first.directory, "session-export.json")),
    oldMarker,
  );
  assert.deepEqual(await files(directory), sourceFiles);
  cases.push({
    case: "session export adds a previously missing participant as a new snapshot after restart",
    oldSnapshotPreserved: true,
    sourcePreserved: true,
  });
}
