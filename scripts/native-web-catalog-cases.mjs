// Actual Web producer/reader and native metadata discovery; synthetic roots only.
import assert from "node:assert/strict";
import { randomUUID, createHash } from "node:crypto";
import {
  mkdir,
  readFile,
  readdir,
  stat,
  writeFile,
  cp,
  symlink,
  rename,
} from "node:fs/promises";
import { join, resolve, sep } from "node:path";
import { once } from "node:events";
const digest = (b) => createHash("sha256").update(b).digest("hex");
export async function allWebFiles(root, relative = "") {
  const out = [];
  for (const e of await readdir(join(root, relative), {
    withFileTypes: true,
  })) {
    const path = relative ? relative + "/" + e.name : e.name;
    assert(!e.isSymbolicLink(), "only ordinary synthetic fixture files");
    if (e.isDirectory()) out.push(...(await allWebFiles(root, path)));
    else if (e.isFile() && !e.name.endsWith(".lock"))
      out.push([
        path,
        (await readFile(join(root, path))).toString("base64"),
        (await stat(join(root, path))).mtimeMs,
      ]);
  }
  return out.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
}
export async function webCatalogCases({
  Probe,
  root,
  browser,
  cases,
  fixture,
  audio,
  pcm,
  files,
  decodedWav,
  launch,
  extension,
  uiEnabled,
}) {
  async function cliCheck(directory, path, catalogFile, succeeds = true) {
    const child = launch(
      resolve(`target/debug/examples/web_archive_check${extension}`),
      [directory, ...path, catalogFile],
      process.env,
      true,
    );
    let output = "";
    child.stdout.on("data", (b) => {
      output += b;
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
    if (succeeds) {
      assert.equal(code, 0, child.errors);
      return JSON.parse(output);
    }
    assert.notEqual(code, 0);
    assert.equal(output.trim(), "");
    return child.errors;
  }
  const source = join(root, "web-catalog-original-source"),
    directory = join(root, "web-catalog-source"),
    data = fixture();
  data.recording.trackIds = [data.audio.trackId];
  data.recording.participantName = "Web-Gast ÄΩ 😀";
  data.recording.sessionName = "Web-Archiv ÄΩ 😀";
  let probe = new Probe(source);
  await probe.wait("ready");
  await probe.request(
    { type: "init", recording: data.recording, tracks: [data.audio] },
    "initialized",
  );
  const segment = await audio(probe, data.audio, 0, 0, pcm());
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
  await probe.close();
  const original = await files(source);
  const browserData = await browser.act(`
    const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('native-web-catalog-${randomUUID()}',{create:true});
    for(const[path,encoded]of ${JSON.stringify(original)}){const parts=path.split('/');let parent=root;for(const p of parts.slice(0,-1))parent=await parent.getDirectoryHandle(p,{create:true});const stream=await(await parent.getFileHandle(parts.at(-1),{create:true})).createWritable();await stream.write(Uint8Array.from(atob(encoded),c=>c.charCodeAt(0)));await stream.close();}
    const {LocalStore,inventoryFingerprint}=await import('/src/storage/store.ts');const {exportSession}=await import('/src/export/exporter.ts');const store=new LocalStore(root);
    const inventory=await store.scan(${JSON.stringify(data.recording.recordingId)},${JSON.stringify(data.recording.participantId)});if(!inventory.complete)throw new Error(JSON.stringify(inventory.issues));
    await exportSession(store,[inventory],root,()=>{},false);let catalogs=await store.catalogs(true);if(catalogs.length!==1)throw new Error(JSON.stringify(store.scanIssues));
    const archive=catalogs[0],destinationId=${JSON.stringify(randomUUID())};await store.saveCatalog({formatVersion:1,type:'transfer',path:archive.path,inventory,fingerprint:await inventoryFingerprint(inventory),destinationId,files:[],originals:[]});
    catalogs=await store.catalogs(true);if(catalogs.length!==2)throw new Error('Web producer catalog count');
    let take=root;for(const part of archive.path)take=await take.getDirectoryHandle(part);
    const output=[];async function walk(parent,prefix){for await(const e of parent.values()){const path=prefix+'/'+e.name;if(e.kind==='directory')await walk(e,path);else{const bytes=new Uint8Array(await(await e.getFile()).arrayBuffer());const chunks=[];for(let at=0;at<bytes.length;at+=32768)chunks.push(String.fromCharCode(...bytes.subarray(at,at+32768)));output.push([path,btoa(chunks.join(''))]);}}}
    await walk(take,archive.path.join('/'));globalThis.nativeWebCatalogFixture={root,store,archive};return {catalogs,files:output,destinationId,scanIssues:store.scanIssues};
  `);
  assert.equal(browserData.catalogs.length, 2);
  assert.deepEqual(browserData.scanIssues, []);
  await mkdir(directory);
  for (const [path, encoded] of browserData.files) {
    const parts = path.split("/");
    assert(
      parts.every((p) => p && p !== "." && p !== ".." && !/[\\:]/.test(p)),
    );
    const target = resolve(directory, ...parts);
    assert(target.startsWith(resolve(directory) + sep));
    await mkdir(join(target, ".."), { recursive: true });
    await writeFile(target, Buffer.from(encoded, "base64"));
  }
  const archive = browserData.catalogs.find((c) => c.type === "archive"),
    metadata = join(directory, ...archive.path, "metadata"),
    badId = randomUUID();
  const bad = structuredClone(archive);
  await writeFile(join(metadata, badId + ".archive.json"), JSON.stringify(bad));
  const before = await allWebFiles(directory);
  probe = new Probe(directory);
  await probe.wait("ready");
  const catalog = (await probe.request({ type: "web.catalog" }, "web.catalog"))
    .catalog;
  assert.equal(catalog.entries.length, 3);
  assert.equal(catalog.entries.filter((e) => e.recording).length, 2);
  assert.equal(catalog.entries.filter((e) => e.issue).length, 1);
  assert.equal(catalog.integrityVerified, false);
  assert.equal(catalog.fingerprintsVerified, false);
  assert.equal(catalog.limited, false);
  assert.deepEqual(catalog.issues, []);
  assert.deepEqual(
    (await probe.request({ type: "catalog" }, "catalog")).entries,
    [],
  );
  assert.deepEqual(
    (await probe.request({ type: "sessions" }, "sessions")).entries,
    [],
  );
  const archiveName = data.recording.participantId + ".archive.json";
  const checked = (
    await probe.request(
      {
        type: "web.archive.check",
        path: archive.path,
        catalogFile: archiveName,
      },
      "web.archive.check",
    )
  ).check;
  assert.equal(checked.listedFileHashesVerified, true);
  assert.equal(checked.inventoryFingerprintVerified, true);
  assert.equal(checked.fingerprintProfile, "json-canonical-ordinal-v1");
  for (const key of [
    "coverageVerified",
    "originalsVerified",
    "deliveryVerified",
    "retirementAllowed",
  ])
    assert.equal(checked[key], false, key);
  assert.equal(checked.recordingId, data.recording.recordingId);
  assert.equal(checked.participantId, data.recording.participantId);
  assert.equal(checked.declaredComplete, true);
  assert.equal(checked.mediaFiles, archive.files.length);
  assert.equal(checked.metadataFiles, archive.metadataFiles.length);
  assert.equal(
    checked.catalogSha256,
    digest(await readFile(join(metadata, archiveName))),
  );
  assert.equal(
    (await probe.request({ type: "web.catalog" }, "web.catalog")).catalog
      .integrityVerified,
    false,
  );
  await probe.close();
  assert.deepEqual(
    await cliCheck(directory, archive.path, archiveName),
    checked,
  );
  assert.deepEqual(await allWebFiles(directory), before);
  cases.push({
    case: "native Web archive inventory fingerprint and listed-file check match actual Web producer and CLI",
    directory,
    path: archive.path,
    catalogFile: archiveName,
    check: checked,
    cliMatchesApi: true,
    discoveryRemainsMetadataOnly: true,
    repeatPreservedBytesAndMtime: true,
  });

  const vectorData = JSON.parse(
    await readFile(
      "packages/native-core/testdata/web-fingerprint-vectors.json",
      "utf8",
    ),
  );
  const browserVectors = await browser.act(`
    const {inventoryFingerprint}=await import('/src/storage/store.ts');
    return await Promise.all(${JSON.stringify(vectorData.vectors)}.map(async v=>{
      const i=JSON.parse(v.raw).inventory;
      return {name:v.name,sha256:await inventoryFingerprint(i)};
    }));
  `);
  assert.deepEqual(
    browserVectors,
    vectorData.vectors.map(({ name, sha256 }) => ({ name, sha256 })),
  );
  cases.push({
    case: "Web inventory JSON.stringify vectors agree in actual browser and independent Node fixture",
    vectors: browserVectors,
    node: vectorData.producer,
    passed: true,
  });

  const variant = structuredClone(archive);
  variant.inventory.recording = Object.fromEntries(
    Object.entries(variant.inventory.recording).reverse(),
  );
  Object.assign(variant.inventory.tracks[0].settings, {
    z: 0,
    small: 1e-7,
    large: 1e21,
    10: 10,
    2: 2,
    "01": 1,
    text: "ÄΩ 😀\n\t",
  });
  variant.fingerprint = await browser.act(
    `const {inventoryFingerprint}=await import('/src/storage/store.ts');return await inventoryFingerprint(${JSON.stringify(variant.inventory)},${JSON.stringify(variant.fingerprintProfile)});`,
  );
  const variantDirectory = join(root, "web-fingerprint-property-order");
  await cp(directory, variantDirectory, { recursive: true });
  await writeFile(
    join(variantDirectory, ...archive.path, "metadata", archiveName),
    JSON.stringify(variant),
  );
  const variantBefore = await allWebFiles(variantDirectory);
  const variantCheck = await cliCheck(
    variantDirectory,
    archive.path,
    archiveName,
  );
  assert.equal(variantCheck.inventoryFingerprintVerified, true);
  assert.equal(variantCheck.declaredInventoryFingerprint, variant.fingerprint);
  assert.equal(variantCheck.coverageVerified, false);
  assert.equal(variantCheck.retirementAllowed, false);
  assert.deepEqual(await allWebFiles(variantDirectory), variantBefore);
  cases.push({
    case: "native Web fingerprint accepts actual browser hash with reordered recording and numeric settings keys",
    directory: variantDirectory,
    check: variantCheck,
    sourceBytesAndMtimePreserved: true,
  });

  // Leave media/metadata byte-for-byte correct, change only the inventory or its
  // stored hash in separate disposable copies. No repair or source promotion.
  for (const mode of ["stored-hash", "inventory-name", "recording-order"]) {
    const negative = join(root, "web-fingerprint-" + mode);
    await cp(directory, negative, { recursive: true });
    const negativeCatalog = join(
      negative,
      ...archive.path,
      "metadata",
      archiveName,
    );
    const changed = JSON.parse(await readFile(negativeCatalog, "utf8"));
    if (mode === "stored-hash") changed.fingerprint = "b".repeat(64);
    else if (mode === "inventory-name")
      changed.inventory.recording.participantName += " changed";
    else {
      delete changed.fingerprintProfile;
      changed.fingerprint = await browser.act(
        `const {inventoryFingerprint}=await import('/src/storage/store.ts');return await inventoryFingerprint(${JSON.stringify(archive.inventory)});`,
      );
      changed.inventory.recording = Object.fromEntries(
        Object.entries(changed.inventory.recording).reverse(),
      );
    }
    await writeFile(negativeCatalog, JSON.stringify(changed));
    const negativeBefore = await allWebFiles(negative);
    const negativeProbe = new Probe(negative);
    await negativeProbe.wait("ready");
    const failure = await negativeProbe.request(
      {
        type: "web.archive.check",
        path: archive.path,
        catalogFile: archiveName,
      },
      "web.archive.check",
    );
    assert.equal(failure.error, "Fingerprint");
    assert.equal(failure.check, undefined);
    const stillVisible = (
      await negativeProbe.request({ type: "web.catalog" }, "web.catalog")
    ).catalog;
    assert.equal(stillVisible.fingerprintsVerified, false);
    assert.equal(stillVisible.integrityVerified, false);
    assert.deepEqual(
      (await negativeProbe.request({ type: "catalog" }, "catalog")).entries,
      [],
    );
    await negativeProbe.close();
    await cliCheck(negative, archive.path, archiveName, false);
    assert.deepEqual(await allWebFiles(negative), negativeBefore);
    cases.push({
      case:
        "native Web fingerprint rejects " +
        mode +
        " with otherwise matching file hashes",
      directory: negative,
      error: failure.error,
      cliNoSuccess: true,
      discoveryUnverified: true,
      sourceBytesAndMtimePreserved: true,
    });
  }

  const canonicalVectors = JSON.parse(
    await readFile(
      "packages/native-core/testdata/web-canonical-fingerprint-vectors.json",
      "utf8",
    ),
  );
  const canonicalBrowser = await browser.act(`
    const {inventoryFingerprint,canonicalInventoryProfile}=await import('/src/storage/store.ts');
    const cy=new Intl.Collator('cy'),english=new Intl.Collator('en-US');
    const results=[];
    for(const v of ${JSON.stringify(canonicalVectors.vectors)}) {
      const i=JSON.parse(v.raw).inventory, original=String.prototype.localeCompare;
      let cyHash,enHash;
      try { String.prototype.localeCompare=function(other){return cy.compare(String(this),other)};cyHash=await inventoryFingerprint(i,canonicalInventoryProfile);
        String.prototype.localeCompare=function(other){return english.compare(String(this),other)};enHash=await inventoryFingerprint(i,canonicalInventoryProfile);
      } finally { String.prototype.localeCompare=original; }
      results.push({name:v.name,sha256:cyHash,englishSha256:enHash});
    }
    return {profile:canonicalInventoryProfile,results,welshOrder:${JSON.stringify(canonicalVectors.ordinalOrder)}.slice().sort(cy.compare),englishOrder:${JSON.stringify(canonicalVectors.ordinalOrder)}.slice().sort(english.compare)};
  `);
  assert.deepEqual(
    canonicalBrowser.results,
    canonicalVectors.vectors.map(({ name, sha256 }) => ({
      name,
      sha256,
      englishSha256: sha256,
    })),
  );
  assert.notDeepEqual(
    canonicalBrowser.welshOrder,
    canonicalBrowser.englishOrder,
  );
  cases.push({
    case: "explicit canonical inventory profile matches Node in actual browser under Welsh and English comparators",
    ...canonicalBrowser,
    passed: true,
  });

  const canonicalRead = await browser.act(`
    const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('canonical-catalog-${randomUUID()}',{create:true});
    for(const[path,encoded]of ${JSON.stringify(browserData.files)}) {let parent=root;const parts=path.split('/');for(const part of parts.slice(0,-1))parent=await parent.getDirectoryHandle(part,{create:true});const stream=await(await parent.getFileHandle(parts.at(-1),{create:true})).createWritable();await stream.write(Uint8Array.from(atob(encoded),c=>c.charCodeAt(0)));await stream.close();}
    const {LocalStore}=await import('/src/storage/store.ts'),store=new LocalStore(root),catalog=${JSON.stringify(variant)};
    const original=String.prototype.localeCompare,cy=new Intl.Collator('cy');let catalogs;
    try{String.prototype.localeCompare=function(other){return cy.compare(String(this),other)};await store.saveCatalog(catalog);catalogs=await store.catalogs(true);}finally{String.prototype.localeCompare=original;}
    const archive=catalogs.find(c=>c.type==='archive');if(!archive||archive.fingerprint!==catalog.fingerprint||store.scanIssues.length)throw new Error(JSON.stringify(store.scanIssues));
    globalThis.nativeCanonicalCatalogFixture={root,store,archive};
    return {profile:archive.fingerprintProfile,fingerprint:archive.fingerprint,filesVerified:true,scanIssues:store.scanIssues};
  `);
  assert.equal(canonicalRead.profile, archive.fingerprintProfile);
  assert.equal(canonicalRead.fingerprint, variant.fingerprint);
  assert(canonicalRead.filesVerified);
  assert.deepEqual(canonicalRead.scanIssues, []);
  cases.push({
    case: "profiled Web catalog save and verified reader preserve hash across schema property normalization and Welsh collation",
    ...canonicalRead,
    passed: true,
  });

  const unknownDirectory = join(root, "web-fingerprint-unknown-profile");
  await cp(directory, unknownDirectory, { recursive: true });
  const unknownCatalog = structuredClone(archive);
  unknownCatalog.fingerprintProfile = "future-profile";
  await writeFile(
    join(unknownDirectory, ...archive.path, "metadata", archiveName),
    JSON.stringify(unknownCatalog),
  );
  const unknownBefore = await allWebFiles(unknownDirectory),
    unknownProbe = new Probe(unknownDirectory);
  await unknownProbe.wait("ready");
  const unknownFailure = await unknownProbe.request(
    { type: "web.archive.check", path: archive.path, catalogFile: archiveName },
    "web.archive.check",
  );
  assert.equal(unknownFailure.error, "Invalid");
  const unknownDiscovery = (
    await unknownProbe.request({ type: "web.catalog" }, "web.catalog")
  ).catalog;
  assert.equal(unknownDiscovery.fingerprintsVerified, false);
  assert(
    unknownDiscovery.entries.find((e) => e.catalogFile === archiveName).issue,
  );
  await unknownProbe.close();
  await cliCheck(unknownDirectory, archive.path, archiveName, false);
  assert.deepEqual(await allWebFiles(unknownDirectory), unknownBefore);
  const unknownWeb = await browser.act(
    `const {root,store,archive}=globalThis.nativeCanonicalCatalogFixture;const metadata=await root.getDirectoryHandle(archive.path[0]).then(r=>r.getDirectoryHandle(archive.path[1])).then(t=>t.getDirectoryHandle('metadata'));const name=archive.inventory.recording.participantId+'.archive.json',stream=await(await metadata.getFileHandle(name)).createWritable();await stream.write(JSON.stringify({...archive,fingerprintProfile:'future-profile'}));await stream.close();const catalogs=await store.catalogs(true);if(catalogs.some(c=>c.type==='archive')||!store.scanIssues.length)throw new Error('unknown profile accepted');return {rejected:true,issues:store.scanIssues.length};`,
  );
  assert(unknownWeb.rejected && unknownWeb.issues > 0);
  cases.push({
    case: "unknown inventory profile remains visible and unconfirmed in native API CLI and Web reader",
    directory: unknownDirectory,
    error: unknownFailure.error,
    webRejected: true,
    sourceBytesAndMtimePreserved: true,
  });
  for (const entry of catalog.entries.filter((e) => e.recording)) {
    assert.equal(entry.recording.recordingId, data.recording.recordingId);
    assert.equal(entry.participantId, data.recording.participantId);
    assert.equal(entry.declaredComplete, true);
    assert.deepEqual(entry.path, archive.path);
    const declaration = browserData.catalogs.find((c) => c.type === entry.kind);
    assert(declaration);
    assert.equal(entry.declaredFingerprint, declaration.fingerprint);
  }
  const nativeArchive = catalog.entries.find(
    (e) => e.kind === "archive" && e.recording,
  );
  assert.equal(nativeArchive.declaredMediaFiles, archive.files.length);
  assert.equal(
    nativeArchive.declaredMediaBytes,
    archive.files.reduce((n, f) => n + f.bytes, 0),
  );
  assert.equal(
    catalog.entries.find((e) => e.kind === "transfer").destinationId,
    browserData.destinationId,
  );
  let frames = 0;
  for (const f of archive.files) {
    const raw = await readFile(join(directory, ...archive.path, f.name));
    assert.equal(raw.length, f.bytes);
    assert.equal(digest(raw), f.chunks[0]);
    const decoded = await decodedWav(raw);
    assert.equal(decoded.frames, 96000);
    assert.equal(decoded.hash, digest(pcm()));
    frames += decoded.frames;
  }
  assert.equal(frames, 96000);
  assert.deepEqual(await allWebFiles(directory), before);
  assert.deepEqual(await files(source), original);
  cases.push({
    case: "real Web archive and transfer catalog metadata discovered natively without original promotion",
    sourceDirectory: directory,
    nativeOriginalSource: source,
    recordingId: data.recording.recordingId,
    participantId: data.recording.participantId,
    path: archive.path,
    webProducerAndVerifiedReader: true,
    transferSerializerOnly: true,
    entries: 3,
    readable: 2,
    unreadable: 1,
    integrityVerified: false,
    fingerprintsVerified: false,
    originalEntries: 0,
    sessionEntries: 0,
    audioFrames: frames,
    exactF32Payload: true,
    sourceBytesAndMtimePreserved: true,
  });

  if (uiEnabled) {
    const child = launch(
      resolve(`target/debug/examples/web_catalog_ui_smoke${extension}`),
      [root, directory],
      process.env,
      true,
    );
    let output = "";
    child.stdout.on("data", (b) => {
      output += b;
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
        "Owned Web catalog actor joined; archive/profile leases released.",
      ),
    );
    const ui = JSON.parse(
      output
        .split(/\r?\n/)
        .find((l) => l.startsWith("{") && l.includes('"passed":true')),
    );
    for (const key of [
      "passed",
      "fullIdentityAndDeclaredStatusRendered",
      "integrityAndFingerprintUnverified",
      "noOriginalOrSessionSelection",
      "refreshCallbackPassed",
      "disableCleared",
      "reopenPassed",
      "sourceBytesAndMtimePreserved",
      "fileCheckPassed",
      "fileCheckRepeatPreservedBytesAndMtime",
      "fileCheckFullIdentityRendered",
      "fileCheckUnverifiedScopeRendered",
      "fileCheckErrorClearedPreviousResult",
      "fileCheckMutatedSourcePreserved",
      "fileCheckArchiveChoiceCleared",
    ])
      assert.equal(ui[key], true, key);
    assert.equal(ui.physicalDevicesOpened, false);
    assert.equal(ui.networkOpened, false);
    assert.deepEqual(
      (await allWebFiles(ui.sourceDirectory)).map(([p, b]) => [p, b]),
      before.map(([p, b]) => [p, b]),
    );
    assert.deepEqual(await allWebFiles(directory), before);
    cases.push({
      case: "Slint Web-only catalog display refresh disable reopen without original selection",
      ...ui,
      ownerJoinAndLeaseRelease: true,
      fixtureBytesAndMtimePreserved: true,
    });
    assert.deepEqual(ui.fileCheckResult, checked);
    cases.push({
      case: "Slint Web archive file check uses owned actor and leaves original selections empty",
      passed: true,
      sourceDirectory: ui.sourceDirectory,
      check: ui.fileCheckResult,
      ownerJoinAndLeaseRelease: true,
      fullIdentityAndScopeRendered: true,
      repeatPreservedBytesAndMtime: true,
      noOriginalOrSessionSelection: true,
      busyObserved: ui.fileCheckBusyObserved,
    });
    cases.push({
      case: "Slint Web archive file check preserves invalid metadata and clears stale result across archive choice",
      passed: true,
      sourceDirectory: ui.mutatedSourceDirectory,
      errorPreserved: true,
      previousResultCleared: true,
      archiveChoiceClearedSelection: true,
      ownerJoinAndLeaseRelease: true,
    });
  }

  const mutated = join(root, "web-catalog-mutated-media");
  await cp(directory, mutated, {
    recursive: true,
    filter: (p) => !p.endsWith(".lock"),
  });
  const media = join(mutated, ...archive.path, archive.files[0].name),
    bytes = await readFile(media);
  bytes[bytes.length - 1] ^= 1;
  await writeFile(media, bytes);
  const changed = await allWebFiles(mutated);
  probe = new Probe(mutated);
  await probe.wait("ready");
  const unverified = (
    await probe.request({ type: "web.catalog" }, "web.catalog")
  ).catalog;
  assert.equal(
    (
      await probe.request(
        {
          type: "web.archive.check",
          path: archive.path,
          catalogFile: archiveName,
        },
        "web.archive.check",
      )
    ).error,
    "Checksum",
  );
  await probe.close();
  assert(
    (await cliCheck(mutated, archive.path, archiveName, false)).includes(
      "Checksum",
    ),
  );
  assert.equal(unverified.entries.filter((e) => e.recording).length, 2);
  assert.equal(unverified.integrityVerified, false);
  assert.equal(unverified.fingerprintsVerified, false);
  assert.deepEqual(await allWebFiles(mutated), changed);
  const webChanged = await browser.act(
    `const f=globalThis.nativeWebCatalogFixture;let take=f.root;for(const p of f.archive.path)take=await take.getDirectoryHandle(p);const handle=await take.getFileHandle(f.archive.files[0].name);const bytes=new Uint8Array(await(await handle.getFile()).arrayBuffer());bytes[bytes.length-1]^=1;const stream=await handle.createWritable();await stream.write(bytes);await stream.close();f.store.scanIssues.length=0;const checked=await f.store.catalogs(true),issues=[...f.store.scanIssues],metadata=await f.store.catalogs(false);return {checked:checked.map(c=>c.type),metadata:metadata.map(c=>c.type),issues};`,
  );
  assert.deepEqual(webChanged.checked, ["transfer"]);
  assert.deepEqual(webChanged.metadata.sort(), ["archive", "transfer"]);
  assert(webChanged.issues.length > 0);
  cases.push({
    case: "native Web catalog metadata does not claim integrity for modified media",
    directory: mutated,
    readableDeclarations: 2,
    integrityVerified: false,
    fingerprintsVerified: false,
    realWebVerifiedReaderRejectsArchive: true,
    realWebMetadataReaderRetainsDeclarations: true,
    sourcePreservedAfterDefinedFixtureMutation: true,
  });
  cases.push({
    case: "native Web archive explicit file check rejects modified media and CLI emits no success",
    directory: mutated,
    error: "Checksum",
    cliRejectedWithoutReport: true,
    changedMediaPreserved: true,
    discoveryRemainsMetadataOnly: true,
  });

  const changedMetadata = join(root, "web-catalog-mutated-metadata");
  await cp(directory, changedMetadata, {
    recursive: true,
    filter: (p) => !p.endsWith(".lock"),
  });
  const metadataTarget = join(
    changedMetadata,
    ...archive.path,
    "metadata",
    archive.metadataFiles[0].file,
  );
  const changedMetadataBytes = await readFile(metadataTarget);
  changedMetadataBytes[0] ^= 1;
  await writeFile(metadataTarget, changedMetadataBytes);
  const metadataBefore = await allWebFiles(changedMetadata);
  probe = new Probe(changedMetadata);
  await probe.wait("ready");
  assert.equal(
    (
      await probe.request(
        {
          type: "web.archive.check",
          path: archive.path,
          catalogFile: archiveName,
        },
        "web.archive.check",
      )
    ).error,
    "Checksum",
  );
  assert.equal(
    (
      await probe.request({ type: "web.catalog" }, "web.catalog")
    ).catalog.entries.filter((e) => e.recording).length,
    2,
  );
  await probe.close();
  assert.deepEqual(await allWebFiles(changedMetadata), metadataBefore);
  cases.push({
    case: "native Web archive file check rejects changed copied metadata without repair",
    directory: changedMetadata,
    file: archive.metadataFiles[0].file,
    error: "Checksum",
    changedMetadataPreserved: true,
    discoveryRemainsMetadataOnly: true,
  });

  const redirectedMetadata = join(root, "web-catalog-redirected-metadata"),
    metadataCanary = join(root, "web-catalog-metadata-canary");
  await cp(directory, redirectedMetadata, {
    recursive: true,
    filter: (p) => !p.endsWith(".lock"),
  });
  await cp(metadata, metadataCanary, { recursive: true });
  const redirectedTake = join(redirectedMetadata, ...archive.path);
  await rename(
    join(redirectedTake, "metadata"),
    join(redirectedTake, "metadata-preserved"),
  );
  await symlink(
    metadataCanary,
    join(redirectedTake, "metadata"),
    process.platform === "win32" ? "junction" : "dir",
  );
  const metadataCanaryBefore = await allWebFiles(metadataCanary);
  probe = new Probe(redirectedMetadata);
  await probe.wait("ready");
  assert.equal(
    (
      await probe.request(
        {
          type: "web.archive.check",
          path: archive.path,
          catalogFile: archiveName,
        },
        "web.archive.check",
      )
    ).error,
    "Storage",
  );
  assert(
    (await probe.request({ type: "web.catalog" }, "web.catalog")).catalog.issues
      .length > 0,
  );
  await probe.close();
  assert.deepEqual(await allWebFiles(metadataCanary), metadataCanaryBefore);
  assert.deepEqual(
    (await allWebFiles(join(redirectedTake, "metadata-preserved"))).map(
      ([p, b]) => [p, b],
    ),
    (await allWebFiles(metadata)).map(([p, b]) => [p, b]),
  );
  assert.deepEqual(await allWebFiles(directory), before);
  cases.push({
    case: "native Web archive check refuses real metadata-directory junction and preserves canary",
    directory: redirectedMetadata,
    canary: metadataCanary,
    error: "Storage",
    metadataJunctionRefused: true,
    outsideCanaryBytesAndMtimePreserved: true,
    originalMetadataRetained: true,
  });

  const mixed = join(root, "web-catalog-mixed");
  await cp(source, mixed, {
    recursive: true,
    filter: (p) => !p.endsWith(".lock"),
  });
  await cp(join(directory, archive.path[0]), join(mixed, archive.path[0]), {
    recursive: true,
  });
  const canary = join(root, "web-catalog-outside-canary");
  await mkdir(canary);
  await cp(
    join(directory, archive.path[0], archive.path[1]),
    join(canary, archive.path[1]),
    { recursive: true },
  );
  const outside = await allWebFiles(canary);
  await symlink(
    canary,
    join(mixed, "redirected-web-room"),
    process.platform === "win32" ? "junction" : "dir",
  );
  probe = new Probe(mixed);
  await probe.wait("ready");
  const isolated = (await probe.request({ type: "web.catalog" }, "web.catalog"))
    .catalog;
  assert.equal(isolated.entries.length, 3);
  assert(isolated.issues.some((s) => s.includes("redirected-web-room")));
  assert.equal(
    (await probe.request({ type: "catalog" }, "catalog")).entries.length,
    1,
  );
  const native = (
    await probe.request(
      {
        type: "report",
        recordingId: data.recording.recordingId,
        participantId: data.recording.participantId,
      },
      "report",
    )
  ).report;
  assert.equal(native.complete, true);
  await probe.close();
  assert.deepEqual(await allWebFiles(canary), outside);
  assert.deepEqual(await allWebFiles(directory), before);
  assert.deepEqual(await files(source), original);
  cases.push({
    case: "redirected Web catalog directory is isolated from healthy native originals",
    directory: mixed,
    webEntries: 3,
    redirectedDirectoryNotFollowed: true,
    webIssuesVisible: true,
    nativeOriginalEntries: 1,
    nativeSourceComplete: true,
    outsideCanaryPreserved: true,
    sourcePreserved: true,
  });
}
