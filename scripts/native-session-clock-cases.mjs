// Inspect real native snapshots and compare their affine estimates with the Web clock.
import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import { mkdir, readFile, readdir, stat, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { once } from "node:events";
const digest = (b) => createHash("sha256").update(b).digest("hex");
const near = (a, b) =>
  assert(
    Math.abs(a - b) <=
      1e-8 + Number.EPSILON * Math.max(Math.abs(a), Math.abs(b)) * 8,
    `${a} != ${b}`,
  );

export async function verifySessionClockEvidence({
  manifest,
  directory,
  browser,
}) {
  assert.equal(manifest.formatVersion, 2);
  assert.equal(manifest.timelineAligned, false);
  assert.equal(manifest.retirementAllowed, false);
  const e = manifest.clockEvidence;
  assert.equal(e.formatVersion, 1);
  assert.deepEqual(
    [
      e.policy.minSamples,
      e.policy.maxUncertaintyMs,
      e.policy.minDrift,
      e.policy.maxDrift,
      e.policy.projectionRadiusMs,
    ],
    [3, 50, 0.999, 1.001, 15000],
  );
  for (const key of [
    "sampleFreshnessVerified",
    "inputLatencyCalibrated",
    "driftCorrectionApplied",
  ])
    assert.equal(e.policy[key], false);
  const expected = new Map(),
    web = [];
  for (const p of manifest.participants) {
    if (!p.package) continue;
    const raw = await readFile(join(directory, p.package.file));
    assert.equal(raw.length, p.package.bytes);
    assert.equal(digest(raw), p.package.sha256);
    const child = JSON.parse(raw);
    assert.equal(child.report.recording.participantId, p.id);
    assert.equal(child.report.recording.recordingId, manifest.recordingId);
    for (const s of child.report.segments) {
      const key = [p.id, s.trackId, s.epochId, s.sequence].join("/");
      assert(!expected.has(key));
      const track = child.report.tracks.find(
        (t) => t.trackId === s.trackId && t.epochId === s.epochId,
      );
      assert(track);
      const clock = child.metadata.find(
        (m) => m.path === `clocks/${s.clockMappingId}.json`,
      )?.parsed?.data;
      expected.set(key, { s, track, clock });
    }
  }
  assert.equal(e.segments.length, expected.size);
  const keys = [],
    domains = new Map();
  let mapped = 0;
  const issues = new Set([
    "invalidLocalRange",
    "missingOrInvalidClock",
    "clockConflict",
    "unknownEpoch",
    "insufficientSamples",
    "uncertainClock",
    "unsupportedDrift",
    "outsideProjectionWindow",
    "invalidProjection",
  ]);
  for (const row of e.segments) {
    const key = [
      row.participantId,
      row.trackId,
      row.epochId,
      row.sequence,
    ].join("/");
    const source = expected.get(key);
    assert(source, key);
    expected.delete(key);
    keys.push([row.participantId, row.trackId, row.epochId, row.sequence]);
    const { s, track, clock } = source;
    assert.equal(row.clockMappingId, s.clockMappingId);
    assert.equal(row.mediaStartUs, s.mediaStartUs);
    assert.equal(row.mediaDurationUs, s.mediaDurationUs);
    if (row.local) {
      near(row.local.startMs, track.localStartMs + s.mediaStartUs / 1000);
      near(row.local.endMs, row.local.startMs + s.mediaDurationUs / 1000);
    }
    if (!row.estimate) {
      assert(issues.has(row.issue));
      continue;
    }
    assert.equal(row.issue, undefined);
    assert(row.local);
    assert.deepEqual(clock, track.clock);
    const m = row.estimate;
    assert.equal(m.epoch, clock.epoch);
    assert.equal(m.drift, clock.drift);
    assert.equal(m.samples, clock.samples);
    assert.equal(m.uncertaintyMs, clock.uncertaintyMs);
    assert.equal(m.referenceLocalMs, clock.localMs);
    assert(
      clock.samples >= 3 &&
        clock.uncertaintyMs <= 50 &&
        clock.drift >= 0.999 &&
        clock.drift <= 1.001,
    );
    const distance = Math.max(
      Math.abs(row.local.startMs - clock.localMs),
      Math.abs(row.local.endMs - clock.localMs),
    );
    assert(distance <= 15000);
    near(m.projectionDistanceMs, distance);
    near(
      m.startMs,
      clock.localMs +
        clock.offsetMs +
        (row.local.startMs - clock.localMs) * clock.drift,
    );
    near(
      m.endMs,
      clock.localMs +
        clock.offsetMs +
        (row.local.endMs - clock.localMs) * clock.drift,
    );
    assert(m.endMs > m.startMs && m.startMs >= 0);
    let domain = domains.get(m.epoch);
    if (!domain) {
      domain = {
        epoch: m.epoch,
        participants: new Set(),
        segments: 0,
        startMs: m.startMs,
        endMs: m.endMs,
      };
      domains.set(m.epoch, domain);
    }
    domain.participants.add(row.participantId);
    domain.segments++;
    domain.startMs = Math.min(domain.startMs, m.startMs);
    domain.endMs = Math.max(domain.endMs, m.endMs);
    web.push({ clock, local: row.local, estimate: m });
    mapped++;
  }
  assert.deepEqual(
    keys,
    [...keys].sort((a, b) => {
      for (let i = 0; i < 3; i++)
        if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
      return a[3] - b[3];
    }),
  );
  assert.equal(expected.size, 0);
  assert.equal(e.mappedSegments, mapped);
  assert.equal(e.unmappedSegments, e.segments.length - mapped);
  const all = e.segments.length > 0 && mapped === e.segments.length;
  assert.equal(e.allSegmentsMapped, all);
  assert.equal(e.singleDomain, all && domains.size === 1);
  assert.deepEqual(
    e.domains,
    [...domains.values()]
      .sort((a, b) =>
        Buffer.compare(Buffer.from(a.epoch), Buffer.from(b.epoch)),
      )
      .map((d) => ({ ...d, participants: [...d.participants].sort() })),
  );
  if (browser) {
    const values = await browser.act(
      `const {SessionClock}=await import('/src/core/clock.ts');return ${JSON.stringify(web)}.map(e=>{const clock=new SessionClock();clock.last=e.clock;return {start:clock.toSession(e.local.startMs),end:clock.toSession(e.local.endMs),inverse:clock.toLocal(e.estimate.startMs)};});`,
    );
    values.forEach((v, i) => {
      near(v.start, web[i].estimate.startMs);
      near(v.end, web[i].estimate.endMs);
      near(v.inverse, web[i].local.startMs);
    });
  }
  return {
    mappedSegments: mapped,
    unmappedSegments: e.unmappedSegments,
    clockDomains: e.domains.length,
    webClockMethodsVerified: Boolean(browser),
  };
}

export async function sessionClockCases({
  Probe,
  root,
  browser,
  cases,
  fixture,
  audio,
  pcm,
  files,
  launch,
  extension,
  decodedWav,
}) {
  const source = join(root, "session-clock-source"),
    target = join(root, "session-clock-export");
  const data = [fixture(), fixture(), fixture()],
    recording = data[0].recording;
  const ids = [recording.participantId, randomUUID(), randomUUID()];
  for (let i = 0; i < 3; i++) {
    const d = data[i];
    d.recording = {
      ...recording,
      participantId: ids[i],
      participantName: i ? "Gleicher Gastname" : "Host",
      trackIds: [d.audio.trackId],
    };
    const t = d.audio;
    t.clock.epoch = i === 2 ? "offline" : "epoch-a";
    if (i === 0) {
      t.localStartMs = 500;
      t.clock.localMs = 1000;
      t.clock.offsetMs = 200;
      t.clock.drift = 1.0001;
    }
    if (i === 1) {
      t.clock.localMs = 2000;
      t.clock.offsetMs = -299.95;
      t.clock.drift = 0.9999;
    }
    const probe = new Probe(source);
    await probe.wait("ready");
    await probe.request(
      { type: "init", recording: d.recording, tracks: [t] },
      "initialized",
    );
    if (i === 0) {
      for (let sequence = 0; sequence < 12; sequence++)
        await audio(
          probe,
          t,
          sequence,
          48000 + sequence * 4000,
          pcm(4000, sequence * 4000),
        );
    } else await audio(probe, t, 0, i === 1 ? 96000 : 0, pcm(48000));
    await probe.close();
  }
  const state = {
    roomId: recording.roomId,
    name: "Clock-Zuordnung ÄΩ 😀",
    archiveDestinationId: ids[0],
    peers: ids.map((id, i) => ({
      id,
      name: i ? "Gleicher Gastname" : "Host",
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
      participants: ids,
      ready: [],
    },
  };
  const probe = new Probe(source);
  await probe.wait("ready");
  await probe.request(
    { type: "session.remember", state, own: ids[0] },
    "session.remember",
  );
  await probe.close();
  await mkdir(target);
  const sourceBefore = await files(source);
  async function cli(succeeds = true) {
    const child = launch(
      resolve(`target/debug/examples/session_export${extension}`),
      [source, target, recording.recordingId],
      process.env,
      true,
    );
    let output = "";
    child.stdout.on("data", (b) => {
      output += b;
      assert(output.length <= 256 * 1024);
    });
    child.stdin.end();
    const [code] = await once(child, "close");
    if (!succeeds) {
      assert.notEqual(code, 0);
      return;
    }
    assert.equal(code, 0, child.errors);
    return JSON.parse(output);
  }
  async function snapshot(directory) {
    const out = [];
    for (const e of await readdir(directory, { withFileTypes: true })) {
      const path = join(directory, e.name);
      if (e.isDirectory()) out.push(...(await snapshot(path)));
      else if (!e.name.endsWith(".lock"))
        out.push([path, await readFile(path), (await stat(path)).mtimeMs]);
    }
    return out.sort((a, b) => a[0].localeCompare(b[0]));
  }
  const first = await cli(),
    verified = await verifySessionClockEvidence({ ...first, browser });
  assert.deepEqual(verified, {
    mappedSegments: 13,
    unmappedSegments: 1,
    clockDomains: 1,
    webClockMethodsVerified: true,
  });
  const e = first.manifest.clockEvidence;
  for (const [id, start, end] of [
    [ids[0], 1700.05, 2700.15],
    [ids[1], 1700.05, 2699.95],
  ]) {
    const rows = e.segments.filter((s) => s.participantId === id);
    near(rows[0].estimate.startMs, start);
    near(rows.at(-1).estimate.endMs, end);
  }
  assert.equal(
    e.segments.find((s) => s.participantId === ids[2]).issue,
    "unknownEpoch",
  );
  let frames = 0;
  for (const p of first.manifest.participants) {
    const child = JSON.parse(
      await readFile(join(first.directory, p.package.file), "utf8"),
    );
    const base = join(first.directory, p.package.file.split("/")[0]);
    for (const f of child.media) {
      const raw = await readFile(join(base, f.file));
      assert.equal(raw.length, f.bytes);
      assert.equal(digest(raw), f.sha256);
      const decoded = await decodedWav(raw);
      assert.equal(decoded.frames, 48000);
      assert.equal(decoded.hash, digest(pcm(48000)));
      frames += decoded.frames;
    }
  }
  assert.equal(frames, 144000);
  const oldFiles = await snapshot(first.directory);
  assert.deepEqual(await cli(), first);
  assert.deepEqual(await snapshot(first.directory), oldFiles);
  assert.deepEqual(await files(source), sourceBefore);
  cases.push({
    case: "session segment estimates agree with real Web clock across local origins and drift",
    sourceDirectory: source,
    exportDirectory: first.directory,
    ...verified,
    audioFrames: frames,
    exactF32Payload: true,
    knownAffineEndpointsVerified: true,
    offlineClockExplicit: true,
    repeatPreservedBytesAndMtime: true,
    sourcePreserved: true,
    timelineAligned: false,
    retirementAllowed: false,
  });

  const guestBase = join(source, "local", recording.recordingId, ids[1]),
    t = data[1].audio;
  t.clock.epoch = "epoch-b";
  const clockPath = join(guestBase, "clocks", t.clock.id + ".json"),
    epochPath = join(guestBase, "tracks", t.trackId, t.epochId, "epoch.json");
  const epoch = JSON.parse(await readFile(epochPath, "utf8"));
  epoch.clock = t.clock;
  await writeFile(clockPath, JSON.stringify(t.clock));
  await writeFile(epochPath, JSON.stringify(epoch));
  const changedSource = await files(source),
    next = await cli(),
    split = await verifySessionClockEvidence({ ...next, browser });
  assert.equal(split.clockDomains, 2);
  assert.equal(split.mappedSegments, 13);
  assert.equal(split.unmappedSegments, 1);
  assert.equal(next.manifest.clockEvidence.singleDomain, false);
  assert.notEqual(next.directory, first.directory);
  assert.deepEqual(await snapshot(first.directory), oldFiles);
  const marker = join(next.directory, "session-export.json"),
    changed = next.manifest;
  changed.clockEvidence.segments.find((s) => s.estimate).estimate.startMs += 1;
  const raw = Buffer.from(JSON.stringify(changed));
  await writeFile(marker, raw);
  await cli(false);
  assert.deepEqual(await readFile(marker), raw);
  assert.deepEqual(await files(source), changedSource);
  assert.deepEqual(await snapshot(first.directory), oldFiles);
  cases.push({
    case: "session clock epoch change creates separate domains and preserves old snapshot and conflicting marker",
    sourceDirectory: source,
    oldDirectory: first.directory,
    exportDirectory: next.directory,
    ...split,
    newFingerprint: true,
    noEpochBridge: true,
    previousSnapshotBytesAndMtimePreserved: true,
    validJsonEvidenceMarkerConflictPreserved: true,
    sourcePreserved: true,
    timelineAligned: false,
    retirementAllowed: false,
  });
}
