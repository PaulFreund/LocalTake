// Bind actual native/Web snapshots to retained originals. Own fixtures only.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { cp, readFile, readdir, symlink, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { once } from "node:events";
import { allWebFiles } from "./native-web-catalog-cases.mjs";
const hash = (b) => createHash("sha256").update(b).digest("hex");

export async function webOriginalCases({
  fixtures,
  uiFixtures = [],
  Probe,
  root,
  cases,
  launch,
  stop,
  extension,
}) {
  async function command(name, args, succeeds = true) {
    const child = launch(
      resolve(`target/debug/examples/${name}${extension}`),
      args,
      process.env,
      true,
    );
    let output = "";
    child.stdout.on("data", (b) => {
      output += b;
      assert(output.length <= 256 * 1024);
    });
    const closed = once(child, "close");
    child.stdin.end();
    const timeout = setTimeout(() => child.kill(), 60000);
    let code;
    try {
      [code] = await closed;
    } finally {
      clearTimeout(timeout);
    }
    assert.equal(code === 0, succeeds, child.errors);
    if (succeeds) return JSON.parse(output);
    assert.equal(output.trim(), "");
    return child.errors;
  }
  const cli = (
    f,
    source = f.source,
    destination = f.destination,
    r = f.r,
    ok = true,
  ) =>
    command(
      "web_archive_originals_check",
      [
        source,
        destination,
        ...f.path,
        `${f.r.participantId}.archive.json`,
        r.recordingId,
        r.participantId,
      ],
      ok,
    );
  const proofs = [];
  for (const f of fixtures) {
    const beforeSource = await allWebFiles(f.source),
      beforeWeb = await allWebFiles(f.destination);
    const probe = new Probe(f.source);
    await probe.wait("ready");
    const result = await probe.request(
      {
        type: "web.archive.originals.check",
        recordingId: f.r.recordingId,
        participantId: f.r.participantId,
        webDirectory: f.destination,
        path: f.path,
        catalogFile: `${f.r.participantId}.archive.json`,
      },
      "web.archive.originals.check",
    );
    assert(!result.error, result.error);
    await probe.close();
    const proof = await cli(f);
    assert.deepEqual(proof, result.check);
    assert.deepEqual(await cli(f), proof);
    assert(proof.originalFileHashesVerified && proof.sourceInventoryMatches);
    assert.equal(proof.sourceComplete, f.published.sourceComplete);
    assert.equal(proof.originalMediaFiles, f.catalog.inventory.segments.length);
    assert.equal(proof.originalFiles, f.catalog.originals.length);
    assert.equal(
      proof.originalMetadataFiles + proof.originalMediaFiles,
      proof.originalFiles,
    );
    for (const k of [
      "coverageVerified",
      "deliveryVerified",
      "retirementAllowed",
    ])
      assert.equal(proof[k], false);
    assert.deepEqual(proof.archive, f.published.check);
    let originalBytes = 0;
    for (const d of f.catalog.originals) {
      const bytes = await readFile(
        join(
          f.source,
          "local",
          f.r.recordingId,
          f.r.participantId,
          ...d.path.split("/"),
        ),
      );
      assert.equal(bytes.length, d.bytes);
      assert.equal(hash(bytes), d.hash);
      originalBytes += bytes.length;
    }
    assert.equal(proof.originalBytes, originalBytes);
    assert.deepEqual(await allWebFiles(f.source), beforeSource);
    assert.deepEqual(await allWebFiles(f.destination), beforeWeb);
    cases.push({
      case: `native Web original binding checks full ${f.published.sourceComplete ? "complete audio" : "partial audio and AVC"} snapshot read-only`,
      source: f.source,
      destination: f.destination,
      path: f.path,
      proof,
      independentOriginalDescriptors: f.catalog.originals.length,
      sourceAndWebBytesAndMtimePreserved: true,
      repeatedByApiAndCli: true,
    });
    proofs.push(proof);
  }
  const f = fixtures[0],
    beforeSource = await allWebFiles(f.source),
    beforeWeb = await allWebFiles(f.destination);
  const rejected = [];
  for (const mode of [
    "omitted descriptor",
    "duplicate descriptor",
    "substituted original hash",
    "changed raw media",
    "wrong full recording ID",
  ]) {
    let source = f.source,
      destination = f.destination,
      r = f.r;
    if (mode.includes("descriptor") || mode === "substituted original hash") {
      destination = join(root, "web-original-" + mode.replaceAll(" ", "-"));
      await cp(f.destination, destination, { recursive: true });
      const path = join(
          destination,
          ...f.path,
          "metadata",
          f.r.participantId + ".archive.json",
        ),
        c = JSON.parse(await readFile(path, "utf8"));
      if (mode === "omitted descriptor") c.originals.pop();
      else if (mode === "duplicate descriptor")
        c.originals.push(c.originals[0]);
      else c.originals[0].hash = "0".repeat(64);
      await writeFile(path, JSON.stringify(c));
      await command("web_archive_check", [
        destination,
        ...f.path,
        f.r.participantId + ".archive.json",
      ]);
    } else if (mode === "changed raw media") {
      source = join(root, "web-original-changed-source");
      await cp(f.source, source, { recursive: true });
      const s = f.catalog.inventory.segments[0],
        path = join(
          source,
          "local",
          f.r.recordingId,
          f.r.participantId,
          "tracks",
          s.trackId,
          s.epochId,
          s.fileName,
        ),
        bytes = await readFile(path);
      bytes[bytes.length - 1] ^= 1;
      await writeFile(path, bytes);
    } else {
      r = {
        ...f.r,
        recordingId:
          f.r.recordingId.slice(0, -1) +
          (f.r.recordingId.endsWith("0") ? "1" : "0"),
      };
    }
    const before = [await allWebFiles(source), await allWebFiles(destination)];
    await cli(f, source, destination, r, false);
    assert.deepEqual(
      [await allWebFiles(source), await allWebFiles(destination)],
      before,
    );
    rejected.push({ mode, source, destination, noSuccessOrFileChanges: true });
  }
  cases.push({
    case: "native Web original binding refuses incomplete duplicate substituted changed and wrong-identity evidence",
    rejected,
    archiveFileCheckAloneCannotAuthorizeOriginalBinding: true,
  });

  const combined = join(root, "web-original-combined");
  await cp(f.source, combined, { recursive: true });
  await cp(join(f.destination, f.path[0]), join(combined, f.path[0]), {
    recursive: true,
  });
  const combinedBefore = await allWebFiles(combined);
  assert.deepEqual(await cli(f, combined, combined), proofs[0]);
  assert.deepEqual(await allWebFiles(combined), combinedBefore);
  cases.push({
    case: "native Web original binding supports one owned archive containing both originals and Web files",
    source: combined,
    destination: combined,
    path: f.path,
    proof: proofs[0],
    bytesAndMtimePreserved: true,
  });

  for (const stage of [
    "webOriginalSourceVerified",
    "webOriginalCatalogBound",
  ]) {
    const probe = new Probe(f.source, {
      ...process.env,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: stage,
    });
    await probe.wait("ready");
    const after = probe.send({
      type: "web.archive.originals.check",
      recordingId: f.r.recordingId,
      participantId: f.r.participantId,
      webDirectory: f.destination,
      path: f.path,
      catalogFile: f.r.participantId + ".archive.json",
    });
    const boundary = await probe.wait(
      (e) => e.event === "stage" && e.stage === stage && e.paused,
      after,
    );
    assert.equal(boundary.paused, true);
    await cli(f, f.source, f.destination, f.r, false);
    await command(
      "web_archive_check",
      [f.destination, ...f.path, f.r.participantId + ".archive.json"],
      false,
    );
    await stop(probe.child);
    assert.deepEqual(await cli(f), proofs[0]);
    assert.deepEqual(await allWebFiles(f.source), beforeSource);
    assert.deepEqual(await allWebFiles(f.destination), beforeWeb);
    cases.push({
      case:
        "native Web original binding holds both owners until actual process termination at " +
        stage,
      source: f.source,
      destination: f.destination,
      path: f.path,
      proof: proofs[0],
      bothRootsBusy: true,
      noSuccessBeforeActualReturn: true,
      reopenedAndRechecked: true,
      sourceAndWebBytesAndMtimePreserved: true,
    });
  }

  const redirected = join(root, "web-original-source-junction"),
    base = join(f.source, "local", f.r.recordingId, f.r.participantId),
    tracks = join(base, "tracks");
  await cp(f.source, redirected, {
    recursive: true,
    filter: (p) => resolve(p) !== resolve(tracks),
  });
  const redirectedTracks = join(
    redirected,
    "local",
    f.r.recordingId,
    f.r.participantId,
    "tracks",
  );
  await symlink(
    tracks,
    redirectedTracks,
    process.platform === "win32" ? "junction" : "dir",
  );
  const externalBefore = await allWebFiles(tracks);
  await cli(f, redirected, f.destination, f.r, false);
  assert.deepEqual(await allWebFiles(tracks), externalBefore);
  assert.deepEqual(await allWebFiles(f.source), beforeSource);
  assert.deepEqual(await allWebFiles(f.destination), beforeWeb);
  assert(
    (
      await readdir(
        join(redirected, "local", f.r.recordingId, f.r.participantId),
      )
    ).includes("tracks"),
  );
  cases.push({
    case: "native Web original binding rejects actual source tracks junction without touching external originals",
    source: redirected,
    destination: f.destination,
    externalTracks: tracks,
    noSuccess: true,
    externalOriginalsPreserved: true,
  });
  for (let index = 0; index < uiFixtures.length; index++) {
    const fixture = uiFixtures[index];
    const child = launch(
      resolve(`target/debug/examples/web_original_ui_smoke${extension}`),
      [root, fixture.sourceDirectory, fixture.destination],
      { ...process.env, SLINT_BACKEND: "winit-software" },
      true,
    );
    let output = "";
    child.stdout.on("data", (b) => {
      output += b;
      assert(output.length <= 256 * 1024);
    });
    const closed = once(child, "close");
    child.stdin.end();
    const deadline = setTimeout(() => child.kill(), 120000);
    let code;
    try {
      [code] = await closed;
    } finally {
      clearTimeout(deadline);
    }
    assert.equal(code, 0, child.errors);
    assert(
      output.includes(
        "Owned Web original actor joined; source/Web/profile owners released.",
      ),
    );
    const ui = JSON.parse(
      output
        .split(/\r?\n/)
        .find((l) => l.startsWith("{") && l.includes('"passed":true')),
    );
    for (const key of [
      "passed",
      "fullIdentityPathAndScopeRendered",
      "repeatPreservedBytesAndMtime",
      "sourceAndWebBytesAndMtimePreserved",
      "descriptorConflictPreserved",
      "previousResultCleared",
      "recoveredAfterConflict",
      "rootChangeClearedResultAndSelection",
      "combinedBytesAndMtimePreserved",
      "defaultSelectionBlank",
      "synchronousUiBusyGuards",
    ])
      assert.equal(ui[key], true, key);
    assert.deepEqual(ui.check.archive, fixture.check);
    assert.equal(ui.check.sourceFingerprint, proofs[index].sourceFingerprint);
    const spec = {
      ...fixtures[index],
      source: ui.sourceDirectory,
      destination: ui.destination,
      path: ui.check.archive.path,
    };
    assert.deepEqual(await cli(spec), ui.check);
    assert.deepEqual(
      await cli(spec, ui.combinedDirectory, ui.combinedDirectory),
      ui.combinedCheck,
    );
    await command("web_archive_check", [
      ui.conflictDirectory,
      ...ui.check.archive.path,
      ui.check.archive.catalogFile,
    ]);
    assert.deepEqual(
      (await allWebFiles(ui.sourceDirectory)).map(([p, b]) => [p, b]),
      (await allWebFiles(fixture.sourceDirectory)).map(([p, b]) => [p, b]),
    );
    const suffix = ui.check.sourceComplete
      ? "complete audio"
      : "partial audio and AVC";
    cases.push({
      case: `Slint Web original binding ${suffix} uses selected source target and UTC path`,
      source: ui.sourceDirectory,
      destination: ui.destination,
      path: ui.check.archive.path,
      proof: ui.check,
      conflictDirectory: ui.conflictDirectory,
      fullIdentityPathAndScopeRendered: true,
      repeatedAndRecovered: true,
      missingDescriptorRefusedWhileFileCheckPasses: true,
      changedCatalogPreserved: true,
      sourceAndWebBytesAndMtimePreserved: true,
      synchronousUiBusyGuards: true,
      defaultSelectionBlank: true,
      busyObserved: ui.busyObserved,
      actorJoinedAndOwnersReleased: true,
    });
    cases.push({
      case: `Slint Web original binding ${suffix} switches to same owned root and clears old result selection`,
      source: ui.combinedDirectory,
      destination: ui.combinedDirectory,
      path: ui.combinedCheck.archive.path,
      proof: ui.combinedCheck,
      rootChangeClearedResultAndSelection: true,
      combinedBytesAndMtimePreserved: true,
      actorJoinedAndOwnersReleased: true,
    });
  }
}
