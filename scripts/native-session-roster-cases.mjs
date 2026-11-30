// Run inside the existing isolated originals harness and real Web schema.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFile, writeFile, stat, readdir } from "node:fs/promises";
import { join, resolve } from "node:path";
import { once } from "node:events";

export async function sessionRosterCases({
  Probe,
  root,
  browser,
  cases,
  stop,
}) {
  const host = randomUUID(),
    guests = [randomUUID(), randomUUID()];
  const state = {
    roomId: randomUUID(),
    name: "Synthetisches Roster ÄΩ 😀",
    quality: "1080",
    archiveDestinationId: host,
    peers: [host, ...guests].map((id, i) => ({
      id,
      name: i ? "Gleicher Gastname" : "Host ÄΩ 😀",
      role: i ? "guest" : "host",
      connected: true,
      ready: false,
      archiveReady: false,
      recording: null,
    })),
    take: {
      id: randomUUID(),
      createdAt: new Date().toISOString(),
      commandId: randomUUID(),
      phase: "preparing",
      participants: [host, ...guests],
      ready: [],
    },
  };
  const directory = join(root, "session-roster"),
    path = join(directory, "local", state.take.id, "session.json");
  let probe = new Probe(directory);
  await probe.wait("ready");
  const command = { type: "session.remember", state, own: host };
  const manifest = (await probe.request(command, "session.remember")).manifest;
  assert.equal(manifest.participants.length, 3);
  assert.equal(manifest.durationMs, undefined);
  assert(
    manifest.participants.every(
      (p) => p.state === undefined && p.bytes === undefined,
    ),
  );
  const protocolUrl = `/@fs/${resolve("packages/protocol/src/index.ts").replaceAll("\\", "/")}`;
  const schema = await browser.act(
    `const {sessionManifestSchema}=await import(${JSON.stringify(protocolUrl)});return sessionManifestSchema.parse(${JSON.stringify(manifest)});`,
  );
  assert.deepEqual(schema, manifest);
  assert.deepEqual(
    (await probe.request({ type: "catalog" }, "catalog")).entries,
    [],
  );
  assert.equal(
    (await probe.request({ type: "sessions" }, "sessions")).entries.length,
    1,
  );
  const before = await readFile(path),
    mtime = (await stat(path)).mtimeMs;
  const changed = structuredClone(state);
  changed.peers[1].name = "Neuer Anzeigename";
  changed.peers.pop();
  changed.take.phase = "done";
  changed.take.startAt = 100;
  changed.take.stopAt = 200;
  changed.take.participants.reverse();
  assert.deepEqual(
    (await probe.request({ ...command, state: changed }, "session.remember"))
      .manifest,
    manifest,
  );
  await probe.close();
  probe = new Probe(directory);
  await probe.wait("ready");
  assert.deepEqual(
    (await probe.request(command, "session.remember")).manifest,
    manifest,
  );
  assert.deepEqual(await readFile(path), before);
  assert.equal((await stat(path)).mtimeMs, mtime);
  await probe.close();
  cases.push({
    case: "session roster preserves expected members without media across restart and progress",
    participants: 3,
    mediaParticipants: 0,
    webSchemaValidated: true,
    initialNamesPreserved: true,
    repeatPreservedBytesAndMtime: true,
  });

  const guestDirectory = join(root, "session-roster-guest");
  probe = new Probe(guestDirectory);
  await probe.wait("ready");
  assert.equal(
    (await probe.request({ ...command, own: guests[0] }, "session.remember"))
      .manifest,
    null,
  );
  assert.deepEqual(
    (await probe.request({ type: "sessions" }, "sessions")).entries,
    [],
  );
  await probe.close();
  assert.deepEqual(
    (await readdir(guestDirectory)).filter((n) => n !== "archive.lock"),
    [],
  );
  cases.push({
    case: "guest snapshot cannot author host roster",
    noRosterOrMediaCreated: true,
  });

  for (const stage of ["sessionFileSynced", "sessionPublished"]) {
    const destination = join(root, stage);
    probe = new Probe(destination, {
      ...process.env,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: stage,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_COUNT: "1",
    });
    await probe.wait("ready");
    probe.send(command);
    await probe.wait(
      (v) => v.event === "stage" && v.stage === stage && v.paused,
    );
    await stop(probe.child);
    const marker = join(destination, "local", state.take.id, "session.json");
    const exists = await stat(marker).then(
      () => true,
      (e) => {
        if (e.code === "ENOENT") return false;
        throw e;
      },
    );
    assert.equal(exists, stage === "sessionPublished");
    probe = new Probe(destination);
    await probe.wait("ready");
    assert.deepEqual(
      (await probe.request(command, "session.remember")).manifest,
      manifest,
    );
    assert.equal(
      (await probe.request({ type: "sessions" }, "sessions")).entries.length,
      1,
    );
    await probe.close();
    assert.deepEqual(JSON.parse(await readFile(marker, "utf8")), manifest);
    cases.push({
      case: `session roster process terminated at ${stage}`,
      resumed: true,
      canonicalRosters: 1,
      participants: 3,
      markerOnlyAfterCommit: exists,
    });
  }
  for (const variant of ["membership", "corrupt", "empty", "oversized"]) {
    const destination = join(root, "roster-conflict-" + variant);
    probe = new Probe(destination);
    await probe.wait("ready");
    await probe.request(command, "session.remember");
    await probe.close();
    const marker = join(destination, "local", state.take.id, "session.json");
    const conflict = structuredClone(command);
    if (variant === "membership") conflict.state.take.participants.pop();
    else
      await writeFile(
        marker,
        variant === "corrupt"
          ? "{broken"
          : variant === "empty"
            ? ""
            : " ".repeat(65537),
      );
    const preserved = await readFile(marker);
    probe = new Probe(destination);
    await probe.wait("ready");
    const closed = once(probe.child, "exit");
    probe.send(conflict);
    const [code] = await closed;
    assert.notEqual(code, 0);
    assert.deepEqual(await readFile(marker), preserved);
    probe = new Probe(destination);
    await probe.wait("ready");
    const entries = (await probe.request({ type: "sessions" }, "sessions"))
      .entries;
    assert.equal(entries.length, 1);
    if (variant !== "membership")
      assert(entries[0].issue && !entries[0].manifest);
    await probe.close();
  }
  cases.push({
    case: "session roster conflicts and invalid evidence preserved and catalogued",
    membershipConflictPreserved: true,
    corruptEmptyOversizedPreserved: true,
    invalidRosterVisible: true,
  });
}
