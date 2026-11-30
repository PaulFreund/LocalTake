// Native producer -> actual Web catalog/library/export reader. Own fixtures only.
import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import {
  cp,
  mkdir,
  readFile,
  readdir,
  stat,
  symlink,
  writeFile,
} from "node:fs/promises";
import { join, resolve } from "node:path";
import { once } from "node:events";
import { allWebFiles } from "./native-web-catalog-cases.mjs";
import { webOriginalCases } from "./native-web-original-cases.mjs";

const hash = (b) => createHash("sha256").update(b).digest("hex");
export async function webPublishCases({
  Probe,
  root,
  browser,
  cases,
  fixture,
  audio,
  pcm,
  encoded,
  decodedWav,
  decodedMp4,
  launch,
  stop,
  extension,
  uiEnabled,
}) {
  async function cli(source, destination, path, r, succeeds = true) {
    const child = launch(
      resolve(`target/debug/examples/web_archive_export${extension}`),
      [source, destination, ...path, r.recordingId, r.participantId],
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
    const deadline = setTimeout(() => child.kill(), 60000);
    let code;
    try {
      [code] = await closed;
    } finally {
      clearTimeout(deadline);
    }
    if (succeeds) {
      assert.equal(code, 0, child.errors);
      return JSON.parse(output);
    }
    assert.notEqual(code, 0);
    assert.equal(output.trim(), "");
    return child.errors;
  }
  const fixtures = [],
    uiFixtures = [];
  for (const mixed of [false, true]) {
    const data = fixture(),
      source = join(
        root,
        mixed ? "web-publish-mixed-source" : "web-publish-complete-source",
      );
    data.recording.participantName = "Native Gast ÄΩ 😀";
    data.recording.trackIds = mixed
      ? [data.audio.trackId, data.video.trackId]
      : [data.audio.trackId];
    let probe = new Probe(source);
    await probe.wait("ready");
    await probe.request(
      {
        type: "init",
        recording: data.recording,
        tracks: mixed ? [data.audio, data.video] : [data.audio],
      },
      "initialized",
    );
    const samples = pcm(),
      segment = await audio(probe, data.audio, 0, 0, samples);
    if (mixed) {
      await probe.request(
        {
          type: "video.begin",
          trackId: data.video.trackId,
          sequence: 0,
          mediaStartUs: 0,
          description: encoded.description,
        },
        "video.begin",
      );
      for (const packet of encoded.packets)
        await probe.request(
          { type: "video.packet", ...packet },
          "video.packet",
        );
      await probe.request({ type: "video.finish" }, "committed");
    } else {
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
      assert.equal(
        (await probe.request({ type: "finish", completion }, "finished")).report
          .complete,
        true,
      );
    }
    const before = await allWebFiles(source),
      destination = join(
        root,
        mixed ? "web-publish-mixed" : "web-publish-complete",
      );
    await mkdir(destination);
    const path = [
      "Native-Archiv",
      `Aufnahme-2026-11-04_14-00-00-${data.recording.recordingId.slice(0, 12)}`,
    ];
    const result = await probe.request(
      {
        type: "web.archive.export",
        recordingId: data.recording.recordingId,
        participantId: data.recording.participantId,
        destination,
        path,
      },
      "web.archive.export",
    );
    assert(!result.error, result.error);
    const published = result.export;
    await probe.close();
    assert.equal(published.sourceComplete, !mixed);
    assert.equal(published.retirementAllowed, false);
    const check = published.check;
    assert(
      check.inventoryFingerprintVerified && check.listedFileHashesVerified,
    );
    for (const key of [
      "coverageVerified",
      "originalsVerified",
      "deliveryVerified",
      "retirementAllowed",
    ])
      assert.equal(check[key], false);
    assert.equal(check.fingerprintProfile, "json-canonical-ordinal-v1");
    const originalDestination = await allWebFiles(destination),
      repeated = await cli(source, destination, path, data.recording);
    assert.deepEqual(repeated, published);
    assert.deepEqual(await allWebFiles(destination), originalDestination);
    const catalogPath = join(
        destination,
        ...path,
        "metadata",
        check.catalogFile,
      ),
      catalog = JSON.parse(await readFile(catalogPath, "utf8"));
    assert.equal(hash(await readFile(catalogPath)), check.catalogSha256);
    assert.equal(catalog.files.length, mixed ? 2 : 1);
    const wav = catalog.files.find((f) => f.name.endsWith(".wav")),
      wavBytes = await readFile(join(destination, ...path, wav.name));
    assert.deepEqual(wavBytes.subarray(56), samples);
    const audioDecoded = await decodedWav(wavBytes);
    assert.deepEqual(audioDecoded, {
      frames: 96000,
      channels: 2,
      rate: 48000,
      hash: hash(samples),
    });
    let videoDecoded = null;
    if (mixed) {
      videoDecoded = await decodedMp4(
        await readFile(
          join(
            destination,
            ...path,
            catalog.files.find((f) => f.name.endsWith(".mp4")).name,
          ),
        ),
      );
      assert.equal(videoDecoded.codec, "avc");
      assert.equal(videoDecoded.frames.length, encoded.packets.length);
      assert.deepEqual(
        videoDecoded.packets,
        encoded.packets.map((p) => ({
          time: p.timestampUs,
          duration: p.durationUs,
          key: p.key,
          hash: hash(Buffer.from(p.data, "base64")),
        })),
      );
      for (let i = 0; i < videoDecoded.frames.length; i++) {
        const frame = videoDecoded.frames[i];
        assert.equal(frame.time, encoded.packets[i].timestampUs);
        assert.equal(frame.width, 320);
        assert.equal(frame.height, 180);
        assert(
          i % 2
            ? frame.pixel[2] > frame.pixel[0] + 80
            : frame.pixel[0] > frame.pixel[2] + 80,
        );
      }
    }
    const payload = originalDestination.filter(([p]) =>
      p.startsWith(path.join("/") + "/"),
    );
    const web = await browser.act(`
      const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('native-published-${randomUUID()}',{create:true});
      for(const[path,encoded]of ${JSON.stringify(payload.map(([p, b]) => [p, b]))}){const parts=path.split('/');let parent=root;for(const part of parts.slice(0,-1))parent=await parent.getDirectoryHandle(part,{create:true});const writable=await(await parent.getFileHandle(parts.at(-1),{create:true})).createWritable();await writable.write(Uint8Array.from(atob(encoded),c=>c.charCodeAt(0)));await writable.close();}
      const{LocalStore,inventoryFingerprint}=await import('/src/storage/store.ts');const{exportSession}=await import('/src/export/exporter.ts');
      let store=new LocalStore(root);const first=await store.catalogs(true);if(first.length!==1)throw new Error(JSON.stringify(store.scanIssues));
      const library=await store.list();if(library.length!==1||!library[0].archive)throw new Error('native catalog missing from library');
      const fingerprint=await inventoryFingerprint(first[0].inventory,first[0].fingerprintProfile);if(fingerprint!==first[0].fingerprint)throw new Error('native fingerprint mismatch');
      let rawReads=0;store.segmentBytes=async()=>{rawReads++;throw new Error('native originals not in browser');};
      await exportSession(store,library,root,()=>{},false);store=new LocalStore(root);const reopened=await store.catalogs(true);if(reopened.length!==1)throw new Error(JSON.stringify(store.scanIssues));
      const listed=await store.list();if(listed.length!==1)throw new Error('library duplicated');
      const [room,take]=first[0].path;const takeDir=await(await root.getDirectoryHandle(room)).getDirectoryHandle(take);const metadata=await takeDir.getDirectoryHandle('metadata');
      const timeline=JSON.parse(await(await(await metadata.getFileHandle(${JSON.stringify(data.recording.participantId + ".timeline.json")})).getFile()).text());
      return {catalog:reopened[0],libraryRows:listed.length,rawReads,markerRepaired:!!await metadata.getFileHandle(${JSON.stringify(data.recording.participantId + ".export.json")}),timelineOutputs:timeline.outputs,scanIssues:store.scanIssues,originalsPresent:await root.getDirectoryHandle('local').then(()=>true,e=>{if(e.name==='NotFoundError')return false;throw e;})};
    `);
    assert.equal(web.rawReads, 0);
    assert.equal(web.libraryRows, 1);
    assert.equal(web.originalsPresent, false);
    assert(web.markerRepaired);
    assert.deepEqual(web.scanIssues, []);
    assert.equal(web.catalog.fingerprint, catalog.fingerprint);
    assert.deepEqual(web.catalog.files, catalog.files);
    assert.deepEqual(web.catalog.originals, catalog.originals);
    const metadataOrder = (items) =>
      items
        .slice()
        .sort((a, b) => (a.file < b.file ? -1 : a.file > b.file ? 1 : 0));
    assert.deepEqual(
      metadataOrder(web.catalog.metadataFiles),
      metadataOrder(catalog.metadataFiles),
    );
    assert.equal(web.timelineOutputs.length, catalog.files.length);
    assert.deepEqual(await allWebFiles(source), before);
    probe = new Probe(destination);
    await probe.wait("ready");
    const discovered = (
      await probe.request({ type: "web.catalog" }, "web.catalog")
    ).catalog;
    assert.equal(discovered.entries.length, 1);
    assert.equal(discovered.entries[0].issue, null);
    assert.equal(discovered.integrityVerified, false);
    assert.equal(discovered.fingerprintsVerified, false);
    assert.deepEqual(
      (await probe.request({ type: "catalog" }, "catalog")).entries,
      [],
    );
    await probe.close();
    cases.push({
      case: `native Web archive publication ${mixed ? "partial audio and AVC" : "complete audio"} is verified and reused by actual Web library`,
      source,
      destination,
      path,
      check,
      sourceComplete: published.sourceComplete,
      sourceBytesAndMtimePreserved: true,
      nativeRepeatPreservedBytesAndMtime: true,
      webFingerprintAndDescriptorsMatch: true,
      webReexportWithoutOriginals: true,
      markerRepaired: true,
      audioDecoded,
      videoFrames: videoDecoded?.frames.length ?? 0,
      videoPacketHashesMatch: !!videoDecoded,
      discoveryRemainsUnverified: true,
      rawOriginalsImported: false,
    });
    fixtures.push({
      source,
      destination,
      path,
      r: data.recording,
      published,
      catalog,
    });
  }
  if (uiEnabled)
    for (const f of fixtures) {
      const child = launch(
        resolve(`target/debug/examples/web_publish_ui_smoke${extension}`),
        [root, f.source],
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
          "Owned Web publication actor joined; source/profile owners released.",
        ),
      );
      const ui = JSON.parse(
        output
          .split(/\r?\n/)
          .find((l) => l.startsWith("{") && l.includes('"passed":true')),
      );
      uiFixtures.push(ui);
      for (const k of [
        "passed",
        "fullIdentityAndScopeRendered",
        "repeatPreservedBytesAndMtime",
        "sourceBytesAndMtimePreserved",
        "changedMetadataPreserved",
        "previousResultCleared",
        "recoveredAfterConflict",
        "synchronousUiBusyGuards",
        "defaultSelectionBlank",
      ])
        assert.equal(ui[k], true, k);
      assert.equal(ui.sourceComplete, f.published.sourceComplete);
      assert.equal(
        ui.check.declaredInventoryFingerprint,
        f.published.check.declaredInventoryFingerprint,
      );
      const payload = (await allWebFiles(ui.destination)).filter(([p]) =>
        p.startsWith(ui.check.path.join("/") + "/"),
      );
      const catalog = JSON.parse(
        await readFile(
          join(
            ui.destination,
            ...ui.check.path,
            "metadata",
            ui.check.catalogFile,
          ),
          "utf8",
        ),
      );
      for (const key of ["inventory", "files", "metadataFiles", "originals"])
        assert.deepEqual(catalog[key], f.catalog[key], key);
      const web = await browser.act(`
      const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('slint-published-${randomUUID()}',{create:true});
      for(const[path,encoded]of ${JSON.stringify(payload.map(([p, b]) => [p, b]))}){let parent=root;const parts=path.split('/');for(const part of parts.slice(0,-1))parent=await parent.getDirectoryHandle(part,{create:true});const w=await(await parent.getFileHandle(parts.at(-1),{create:true})).createWritable();await w.write(Uint8Array.from(atob(encoded),c=>c.charCodeAt(0)));await w.close();}
      const{LocalStore}=await import('/src/storage/store.ts');const{exportSession}=await import('/src/export/exporter.ts');const store=new LocalStore(root);let list=await store.list();if(list.length!==1||!list[0].archive)throw new Error(JSON.stringify(store.scanIssues));
      let rawReads=0;store.segmentBytes=async()=>{rawReads++;throw new Error('raw originals absent');};await exportSession(store,list,root,()=>{},false);const reopened=new LocalStore(root),catalogs=await reopened.catalogs(true);list=await reopened.list();return{catalog:catalogs[0],rows:list.length,rawReads,scanIssues:reopened.scanIssues};
    `);
      assert.equal(web.rows, 1);
      assert.equal(web.rawReads, 0);
      assert.deepEqual(web.scanIssues, []);
      assert.equal(web.catalog.fingerprint, catalog.fingerprint);
      assert.deepEqual(web.catalog.files, catalog.files);
      cases.push({
        case: `Slint native Web archive publication ${ui.sourceComplete ? "complete audio" : "partial audio and AVC"} is verified and reused by actual browser`,
        ...ui,
        originalSource: f.source,
        actorJoinedAndOwnersReleased: true,
        uiCatalogMatchesNativeProducer: true,
        webReexportWithoutOriginals: true,
        rawOriginalsImported: false,
      });
    }
  const f = fixtures[0],
    sourceBefore = await allWebFiles(f.source);
  for (const stage of [
    "webArchiveNativeExported",
    "webArchiveMediaPublished",
    "webArchiveMetadataPublished",
    "webArchiveCatalogSynced",
    "webArchiveCatalogPublished",
  ]) {
    const destination = join(root, stage);
    await mkdir(destination);
    const probe = new Probe(f.source, {
      ...process.env,
      LOCALTAKE_ARCHIVE_PROBE_PAUSE_AT: stage,
    });
    await probe.wait("ready");
    const after = probe.send({
      type: "web.archive.export",
      recordingId: f.r.recordingId,
      participantId: f.r.participantId,
      destination,
      path: f.path,
    });
    await probe.wait(
      (v) => v.event === "stage" && v.stage === stage && v.paused,
      after,
    );
    const catalogPath = join(
        destination,
        ...f.path,
        "metadata",
        f.r.participantId + ".archive.json",
      ),
      committed = stage === "webArchiveCatalogPublished";
    assert.equal(
      await stat(catalogPath).then(
        () => true,
        (e) => {
          if (e.code === "ENOENT") return false;
          throw e;
        },
      ),
      committed,
    );
    await stop(probe.child);
    const retained = await allWebFiles(destination);
    const completed = await cli(f.source, destination, f.path, f.r);
    const files = await allWebFiles(destination);
    for (const before of retained)
      assert.deepEqual(
        files.find(([p]) => p === before[0]),
        before,
      );
    assert(
      completed.check.inventoryFingerprintVerified &&
        completed.check.listedFileHashesVerified,
    );
    assert.deepEqual(await allWebFiles(f.source), sourceBefore);
    const catalog = JSON.parse(await readFile(catalogPath, "utf8"));
    assert.equal(
      new Set(catalog.files.map((f) => f.name)).size,
      catalog.files.length,
    );
    assert.equal(catalog.files.length, 1);
    cases.push({
      case: "native Web archive publication process terminated at " + stage,
      destination,
      path: f.path,
      check: completed.check,
      catalogPresentBeforeKill: committed,
      sourceBytesAndMtimePreserved: true,
      retainedFilesPreserved: true,
      continuedByCli: true,
      originalsRetained: true,
      pendingFilesRetained: files
        .filter(([p]) => p.includes(".pending-media-export-"))
        .map(([p]) => p),
    });
  }
  const corrupt = join(root, "web-publish-media-conflict");
  await cp(f.destination, corrupt, { recursive: true });
  const target = join(corrupt, ...f.path, f.catalog.files[0].name),
    bytes = await readFile(target);
  bytes[56] ^= 1;
  await writeFile(target, bytes);
  const changed = await allWebFiles(corrupt);
  await cli(f.source, corrupt, f.path, f.r, false);
  assert.deepEqual(await allWebFiles(corrupt), changed);
  assert.deepEqual(await allWebFiles(f.source), sourceBefore);
  cases.push({
    case: "native Web archive publication refuses altered output without replacing catalog or originals",
    destination: corrupt,
    sourceBytesAndMtimePreserved: true,
    changedDestinationBytesAndMtimePreserved: true,
    cliNoSuccess: true,
  });
  const redirected = join(root, "web-publish-junction"),
    outside = join(root, "web-publish-junction-outside");
  await mkdir(redirected);
  await mkdir(outside);
  await writeFile(join(outside, "canary"), "unchanged");
  await symlink(
    outside,
    join(redirected, f.path[0]),
    process.platform === "win32" ? "junction" : "dir",
  );
  await cli(f.source, redirected, f.path, f.r, false);
  assert.deepEqual(await readdir(outside), ["canary"]);
  assert.equal(await readFile(join(outside, "canary"), "utf8"), "unchanged");
  assert.deepEqual(await allWebFiles(f.source), sourceBefore);
  cases.push({
    case: "native Web archive publication rejects actual room junction and preserves outside canary",
    destination: redirected,
    canaryPreserved: true,
    cliNoSuccess: true,
    sourceBytesAndMtimePreserved: true,
  });
  await webOriginalCases({
    fixtures,
    uiFixtures,
    Probe,
    root,
    cases,
    launch,
    stop,
    extension,
  });
}
