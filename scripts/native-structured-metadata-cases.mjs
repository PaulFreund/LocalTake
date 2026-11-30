// Bounded synthetic inputs, actual native exports and the existing Web schemas.
import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";

const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");

export async function verifyStructuredMetadata({
  manifest,
  directory,
  sourceBase,
  browser,
}) {
  assert.equal(manifest.formatVersion, 2);
  assert.equal(manifest.scope, "recording");
  assert.equal(manifest.sessionMembershipVerified, false);
  assert.equal(manifest.retirementAllowed, false);
  const parsed = [];
  const counts = { clock: 0, event: 0, completion: 0, invalid: 0 };
  for (const entry of manifest.metadata) {
    const raw = await readFile(join(directory, entry.output.file));
    assert.equal(raw.length, entry.output.bytes);
    assert.equal(digest(raw), entry.output.sha256);
    assert.deepEqual(raw, await readFile(join(sourceBase, entry.path)));
    const kind = entry.path.startsWith("clocks/")
      ? "clock"
      : entry.path.startsWith("events/")
        ? "event"
        : entry.path === "completion.json"
          ? "completion"
          : undefined;
    if (!kind || !entry.valid) {
      assert.equal(entry.parsed, undefined);
      if (!entry.valid) {
        assert(entry.issue);
        counts.invalid++;
      }
      continue;
    }
    assert.deepEqual(Object.keys(entry.parsed).sort(), ["data", "kind"]);
    assert.equal(entry.parsed.kind, kind);
    const value = JSON.parse(raw);
    if (kind === "completion") {
      if (value.issues?.length === 0) delete value.issues;
      if (value.timing === null) delete value.timing;
      for (const source of value.sources) {
        if (source.error === null) delete source.error;
        if (source.warning === null) delete source.warning;
      }
    }
    assert.deepEqual(entry.parsed.data, value);
    if (kind === "clock") assert.equal(value.id, entry.path.slice(7, -5));
    if (kind === "completion") {
      assert.equal(value.recordingId, manifest.report.recording.recordingId);
      assert.equal(
        value.participantId,
        manifest.report.recording.participantId,
      );
    }
    counts[kind]++;
    parsed.push(entry.parsed);
  }
  assert.equal(manifest.metadataVerified, counts.invalid === 0);
  if (browser) {
    const protocolUrl = `/@fs/${resolve("packages/protocol/src/index.ts").replaceAll("\\", "/")}`;
    const checked = await browser.act(
      `const m=await import(${JSON.stringify(protocolUrl)});const schemas={clock:m.clockMappingSchema,event:m.recordingEventSchema,completion:m.completionSchema};return ${JSON.stringify(parsed)}.map(p=>({kind:p.kind,data:schemas[p.kind].parse(p.data)}));`,
    );
    assert.deepEqual(checked, parsed);
  }
  return { ...counts, webSchemasVerified: Boolean(browser) };
}

export async function structuredMetadataCases({
  Probe,
  root,
  browser,
  cases,
  fixture,
  audio,
  pcm,
  files,
  exportCli,
  recordingExportBinary,
  decodedWav,
}) {
  const source = join(root, "structured-metadata-source"),
    data = fixture();
  data.recording.trackIds = [data.audio.trackId];
  const probe = new Probe(source);
  await probe.wait("ready");
  await probe.request(
    { type: "init", recording: data.recording, tracks: [data.audio] },
    "initialized",
  );
  const segment = await audio(probe, data.audio, 0, 0, pcm());
  const sourceBase = join(
    source,
    "local",
    data.recording.recordingId,
    data.recording.participantId,
  );
  await mkdir(join(sourceBase, "events"), { recursive: true });
  const event = {
    type: "slate",
    localMs: 12.5,
    label: "ÄΩ 😀",
    kind: "extension",
    payload: { flags: [true, false], count: -12 },
  };
  await writeFile(
    join(sourceBase, "events", randomUUID() + ".json"),
    JSON.stringify(event),
  );
  const uncertainClock = {
    ...data.audio.clock,
    id: randomUUID(),
    samples: 0,
    uncertaintyMs: 9999,
  };
  await writeFile(
    join(sourceBase, "clocks", uncertainClock.id + ".json"),
    JSON.stringify(uncertainClock),
  );
  const completion = {
    formatVersion: 1,
    recordingId: data.recording.recordingId,
    participantId: data.recording.participantId,
    finishedAt: new Date().toISOString(),
    sources: [
      {
        trackId: data.audio.trackId,
        label: data.audio.label,
        kind: "audio",
        state: "saved",
        savedSeconds: 2,
        capturedSeconds: 2,
        bytes: segment.byteLength,
        segments: 1,
      },
    ],
    timing: { startMs: 0, stopMs: 2000 },
  };
  const finished = await probe.request(
    { type: "finish", completion },
    "finished",
  );
  assert.equal(finished.report.complete, true);
  await probe.close();
  const before = await files(source),
    target = join(root, "structured-metadata-export");
  await mkdir(target);
  const result = await exportCli(
    source,
    target,
    data.recording,
    true,
    recordingExportBinary,
  );
  const verified = await verifyStructuredMetadata({
    manifest: result.manifest,
    directory: result.directory,
    sourceBase,
    browser,
  });
  assert.deepEqual(verified, {
    clock: 2,
    event: 1,
    completion: 1,
    invalid: 0,
    webSchemasVerified: true,
  });
  assert.equal(result.manifest.metadata.length, 8);
  assert.equal(result.manifest.sourceComplete, true);
  assert.deepEqual(
    result.manifest.metadata.find((m) => m.parsed?.kind === "event").parsed
      .data,
    event,
  );
  assert(
    result.manifest.metadata.some(
      (m) =>
        m.parsed?.kind === "clock" &&
        m.parsed.data.id === uncertainClock.id &&
        m.parsed.data.samples === 0,
    ),
  );
  const media = result.manifest.media;
  assert.equal(media.length, 1);
  const raw = await readFile(join(result.directory, media[0].file));
  assert.equal(raw.length, media[0].bytes);
  assert.equal(digest(raw), media[0].sha256);
  const decoded = await decodedWav(raw);
  assert.deepEqual(decoded, {
    frames: 96000,
    channels: 2,
    rate: 48000,
    hash: digest(pcm()),
  });
  assert.deepEqual(await files(source), before);
  cases.push({
    case: "structured clock event and completion metadata accepted by real Web schemas",
    sourceDirectory: source,
    exportDirectory: result.directory,
    ...verified,
    metadataFiles: 8,
    audioFrames: 96000,
    exactF32Payload: true,
    allRawCopiesAndHashesVerified: true,
    eventExtensionsPreserved: true,
    schemaEvidenceDoesNotCalibrateClock: true,
    sourceComplete: true,
    retirementAllowed: false,
    sourcePreserved: true,
  });

  for (const kind of ["clock", "event", "completion"]) {
    const conflictTarget = join(root, "structured-metadata-conflict-" + kind);
    await mkdir(conflictTarget);
    const exported = await exportCli(
      source,
      conflictTarget,
      data.recording,
      true,
      recordingExportBinary,
    );
    const path = join(exported.directory, "recording-export.json"),
      changed = exported.manifest;
    const parsed = changed.metadata.find((m) => m.parsed?.kind === kind).parsed
      .data;
    if (kind === "clock") parsed.offsetMs += 1;
    else if (kind === "event") parsed.localMs += 1;
    else
      parsed.finishedAt = new Date(
        Date.parse(parsed.finishedAt) + 1000,
      ).toISOString();
    const bytes = Buffer.from(JSON.stringify(changed));
    await writeFile(path, bytes);
    await exportCli(
      source,
      conflictTarget,
      data.recording,
      false,
      recordingExportBinary,
    );
    assert.deepEqual(await readFile(path), bytes);
    assert.deepEqual(await files(source), before);
  }
  cases.push({
    case: "structured parsed marker changes conflict without replacing evidence",
    kinds: ["clock", "event", "completion"],
    conflicts: 3,
    validJsonChanges: true,
    changedMarkersPreserved: true,
    sourcePreserved: true,
  });
}
