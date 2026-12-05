import assert from "node:assert/strict";
import { mkdtemp, mkdir } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { TestBrowser } from "./browser-test-driver.mjs";

const url = process.argv[2];
const root = await mkdtemp(join(tmpdir(), "localtake-persistence-"));
const host = new TestBrowser(join(root, "host")),
  guest = new TestBrowser(join(root, "guest"));
for (const browser of [host, guest]) await mkdir(browser.profile);
const summary = [];
const restore = async (browser, link, identity) => {
  await browser.open(link);
  await browser.wait(
    "s.room.connected && !!s.store && !s.busy",
    "Persistent room and storage restored",
  );
  assert.deepEqual(
    await browser.read(
      "({roomId:s.room.credentials.roomId,participantId:s.room.credentials.participantId,folder:s.store.root.name})",
    ),
    identity,
  );
};
const prepare = async (browser, probe = true) => {
  await browser.act(`await s.ensureDefaultSources(); await s.capture.synthetic();
    for (const kind of ['audio','video']) {const keep=s.capture.sources.find(x=>x.kind===kind&&x.synthetic);for(const source of s.capture.sources.filter(x=>x.kind===kind&&x!==keep))s.capture.remove(source.id);}
    s.invalidate();s.syncDialog=false;s.changed();`);
  if (probe)
    await browser.wait(
      "s.probePassed && !s.probing && (s.armed||(s.arm(true),s.armed)) && !s.busy",
      "Synthetic sources ready",
    );
};
const start = async () => {
  await prepare(host);
  await prepare(guest);
  await host.wait(
    "s.room.state?.peers.length===2 && s.room.state.peers.every(p=>p.ready) && !s.startBlocked",
    "Both roles ready",
  );
  await host.act("await s.record();");
  for (const browser of [host, guest])
    await browser.wait(
      "s.recording?.status.sources.length===2 && s.recording.status.sources.every(t=>t.segments>0)",
      "Committed segments in each track",
    );
  return host.read("s.recording.meta.recordingId");
};
const snapshot = async (browser) =>
  browser.read(
    "({owner:s.room.credentials.participantId,segments:(await s.store.scan(s.recording.meta.recordingId,s.room.credentials.participantId)).segments.map(t=>({trackId:t.trackId,epochId:t.epochId,sequence:t.sequence,sha256:t.sha256}))})",
  );
const continueCapture = async (browser, id) => {
  assert.equal(await browser.read("!s.recording && !!s.interruptedTake"), true);
  await prepare(browser, false);
  await browser.wait(
    "!s.resumeBlocked",
    "Sources and room clock ready after browser restart",
  );
  await browser.act("await s.resumeRecording();");
  await browser.wait(
    `s.recording?.meta.recordingId===${JSON.stringify(id)} && s.recording.status.sources.length===2 && s.recording.status.sources.every(t=>t.segments>0)`,
    "Same take has fresh committed tracks after the process restart",
  );
  return snapshot(browser);
};
const collected = async (id) => {
  await host.wait(
    `!s.recording && !s.groupRecording && !s.busy && !s.uploadPending && !s.exportPending && !s.archiveWriting && s.library.filter(i=>i.recording.recordingId===${JSON.stringify(id)}).length===2`,
    "Both original inventories collected",
    90_000,
  );
};
const verify = async (id, expected, partialOwners) => {
  const inventories = await host.read(
    `s.library.filter(i=>i.recording.recordingId===${JSON.stringify(id)}).map(i=>({owner:i.recording.participantId,complete:i.complete,segments:i.segments.map(t=>({trackId:t.trackId,epochId:t.epochId,sequence:t.sequence,sha256:t.sha256}))}))`,
  );
  assert.equal(inventories.length, 2);
  assert.equal(new Set(inventories.map((i) => i.owner)).size, 2);
  for (const before of expected) {
    const inventory = inventories.find((i) => i.owner === before.owner);
    assert(inventory, "Participant identity changed");
    assert.equal(
      inventory.complete,
      !partialOwners.includes(before.owner),
      "Wrong interrupted/completed classification",
    );
    for (const segment of before.segments)
      assert(
        inventory.segments.some(
          (s) => JSON.stringify(s) === JSON.stringify(segment),
        ),
        "A committed segment or identity changed",
      );
  }
  await host.act(
    `await s.exportAll({recordingId:${JSON.stringify(id)}});await s.exportAll({recordingId:${JSON.stringify(id)}});`,
  );
  const paths = await host.read(
    `(await s.store.catalogs()).filter(c=>c.inventory.recording.recordingId===${JSON.stringify(id)}).map(c=>c.path.join('/'))`,
  );
  assert.equal(paths.length, 2);
  assert.equal(new Set(paths).size, 1);
};
const holdClose = async (browser, condition) =>
  browser.act(`globalThis.closeHeld=false;
  globalThis.heldCloseCount=0;globalThis.closeHeldAt=0;const waiting=[];
  const create=FileSystemFileHandle.prototype.createWritable;
  globalThis.releaseHeldClose=()=>{FileSystemFileHandle.prototype.createWritable=create;for(const release of waiting)release();};
  FileSystemFileHandle.prototype.createWritable=async function(...args){const stream=await create.apply(this,args);if(${condition}){const close=stream.close.bind(stream);stream.close=async()=>{if(!globalThis.closeHeld)globalThis.closeHeldAt=performance.now();globalThis.closeHeld=true;globalThis.heldCloseCount++;await new Promise(resolve=>waiting.push(resolve));await close();};}return stream;};`);
try {
  for (const [browser, name] of [
    [host, "PersistHost"],
    [guest, "PersistGuest"],
  ]) {
    await browser.start();
    await browser.open(url);
    await browser.act(
      `s.setName(${JSON.stringify(name)});await s.diagnosticStorage();`,
    );
    await prepare(browser);
  }
  await host.act("s.roomName='Persistence-Test';await s.createRoom();");
  await host.wait("s.room.connected", "Host joined");
  const invitation = await host.read("s.room.credentials.inviteToken");
  await guest.act(`s.invite=${JSON.stringify(invitation)};await s.joinRoom();`);
  await guest.wait("s.room.connected", "Guest joined");
  await host.act("await s.setQuality('720');");
  const links = new Map(),
    identities = new Map();
  for (const browser of [host, guest]) {
    links.set(browser, await browser.read("location.href"));
    identities.set(
      browser,
      await browser.read(
        "({roomId:s.room.credentials.roomId,participantId:s.room.credentials.participantId,folder:s.store.root.name})",
      ),
    );
  }
  if (process.argv[3] === "source-lifecycle") {
    const { sourceLifecycleCases } =
      await import("./source-lifecycle-cases.mjs");
    await sourceLifecycleCases({
      host,
      guest,
      start,
      snapshot,
      collected,
      verify,
      summary,
    });
  } else if (process.argv[3] === "source-changes") {
    const { sourceChanges } = await import("./source-lifecycle-cases.mjs");
    await sourceChanges({
      host,
      guest,
      start,
      snapshot,
      collected,
      verify,
      summary,
    });
  } else if (process.argv[3] === "permissions") {
    const revoke = (browser) =>
      browser.act(`globalThis.folderPermission='granted';globalThis.deniedStorageCalls=0;
      s.storageKind='folder';
      s.store.root.queryPermission=async()=>globalThis.folderPermission;
      s.store.root.requestPermission=async()=>globalThis.folderPermission;
      globalThis.folderMethods={};
      for(const key of ['getDirectoryHandle','getFileHandle','values','entries']){
        const native=FileSystemDirectoryHandle.prototype[key];globalThis.folderMethods[key]=native;
        FileSystemDirectoryHandle.prototype[key]=function(...args){
          if(globalThis.folderPermission!=='granted'){
            globalThis.deniedStorageCalls++;throw new DOMException('Synthetic permission revoked','NotAllowedError');
          }
          return native.apply(this,args);
        };
      }
      globalThis.folderPermission='denied';s.lastPermissionCheck=0;s.lastHousekeepingAt=0;
      if(globalThis.canTransfer)s.transfer.canTransfer=globalThis.canTransfer;
      await s.maintain();`);
    const regrant = (browser) =>
      browser.act(`for(const [key,native] of Object.entries(globalThis.folderMethods))FileSystemDirectoryHandle.prototype[key]=native;
      globalThis.folderPermission='granted';await s.reconnectFolder();`);
    const id = await start();
    const before = [await snapshot(host), await snapshot(guest)];
    await guest.act(`globalThis.canTransfer=s.transfer.canTransfer;
      s.transfer.canTransfer=()=>false;`);
    await host.act("await s.record();");
    await guest.wait(
      "!s.recording && s.sync.status.pending>0 && !s.busy",
      "Originals wait before folder permission loss",
    );
    await revoke(guest);
    await guest.wait(
      "!!s.directoryToReconnect && !s.storageWritable && !s.armed",
      "Permission loss requires explicit regrant",
    );
    await guest.wait(
      "s.room.state.peers.find(p=>p.id===s.room.credentials.participantId)?.archiveReady===false",
      "Permission loss advertised to peers",
    );
    for (let repeat = 0; repeat < 3; repeat++)
      await guest.act("await s.maintain();");
    assert.equal(
      await guest.read("globalThis.deniedStorageCalls"),
      0,
      "Background work touched the folder after observed permission loss",
    );
    const denied = await guest.act(
      "try{await s.reconnectFolder();return false;}catch{return !!s.directoryToReconnect&&!s.storageWritable;}",
    );
    assert.equal(denied, true, "Denied regrant silently replaced the folder");
    await guest.call(
      "Page.setWebLifecycleState",
      { state: "frozen" },
      guest.session,
    );
    await new Promise((resolve) => setTimeout(resolve, 25_000));
    await guest.call(
      "Page.setWebLifecycleState",
      { state: "active" },
      guest.session,
    );
    await guest.wait(
      "s.room.connected",
      "Room reconnects after renderer freeze",
    );
    await regrant(guest);
    assert.deepEqual(
      await guest.read(
        "({roomId:s.room.credentials.roomId,participantId:s.room.credentials.participantId,folder:s.store.root.name})",
      ),
      identities.get(guest),
    );
    await collected(id);
    await verify(id, before, []);
    summary.push(
      "simulated folder permission revocation while guest upload waits; no denied background I/O; renderer frozen for 25 seconds then resumed; explicit denied/granted regrant preserves identity and segment hashes, then original transfer and repeated export",
    );
    console.log(summary.at(-1));
    await revoke(host);
    await host.wait(
      "!!s.directoryToReconnect&&!s.storageWritable",
      "Host permission loss observed",
    );
    await guest.act(
      "s.setName('Renamed guest');await s.room.join(s.room.credentials,s.name);",
    );
    await host.wait(
      "s.room.state.peers.some(p=>p.name==='Renamed guest')",
      "Participant change while host folder is unavailable",
    );
    await host.act("await s.manifestWrites;await s.maintain();");
    assert.equal(
      await host.read("globalThis.deniedStorageCalls"),
      0,
      "Host manifest wrote into a revoked folder",
    );
    await regrant(host);
    await host.act(`const original=s.store.writeSession;globalThis.manifestAttempts=0;
      s.store.writeSession=async function(...args){if(++globalThis.manifestAttempts===1)throw new DOMException('Synthetic quota failure','QuotaExceededError');return original.apply(this,args);};
      s.manifestKeys.delete(${JSON.stringify(id)});s.recordManifest(s.room.state);await s.manifestWrites;
      s.recordManifest(s.room.state);await s.manifestWrites;s.store.writeSession=original;`);
    assert.equal(
      await host.read("globalThis.manifestAttempts"),
      2,
      "Failed manifest write prevented an identical retry",
    );
    assert.equal(
      await host.read(
        `(await s.store.sessions()).find(m=>m.recordingId===${JSON.stringify(id)}).participants.some(p=>p.name==='Renamed guest')`,
      ),
      true,
    );
    await verify(id, before, []);
    summary.push(
      "host permission loss defers participant manifests; regrant and one failed manifest write recover the same participant overview, original hashes and repeated export",
    );
    console.log(summary.at(-1));
  } else if (process.argv[3] === "storage-stall") {
    for (const phase of ["receive", "export"]) {
      const id = await start();
      const before = [await snapshot(host), await snapshot(guest)];
      const guestId = identities.get(guest).participantId;
      await holdClose(
        host,
        phase === "receive"
          ? "/^\\d+_\\d+us\\.wav$/.test(this.name)"
          : "/\\.(mp4|wav)$/.test(this.name)&&!/^\\d+_/.test(this.name)",
      );
      await host.act("void s.record();");
      await host.wait(
        "globalThis.closeHeld",
        "Native close held for inactivity test",
      );
      await host.wait(
        "!!s.store.pendingError && !s.busy && !s.archiveWriting",
        "Stalled operation returns control to the UI",
        60_000,
      );
      assert(
        await host.read("performance.now()-globalThis.closeHeldAt>=27_000"),
        "Inactivity deadline was unexpectedly shortened",
      );
      await host.wait(
        "s.room.state.peers.find(p=>p.id===s.room.credentials.participantId)?.ready===false && s.room.state.peers.find(p=>p.id===s.room.credentials.participantId)?.archiveReady===false",
        "Blocked storage advertised to peers",
      );
      const locks = await host.read(
        "(await navigator.locks.query()).held.map(l=>l.name)",
      );
      if (phase === "export")
        assert(
          locks.includes(`localtake-export-${id}`),
          "Export lock released before native close settled",
        );
      const owners =
        phase === "receive"
          ? [guestId]
          : await host.read(
              `s.library.filter(i=>i.recording.recordingId===${JSON.stringify(id)}).map(i=>i.recording.participantId)`,
            );
      assert(owners.length > 0, "No original inventory participates in export");
      for (const owner of owners)
        assert(
          locks.includes(`localtake-original-${id}-${owner}`),
          `Original lease released before native close settled: ${JSON.stringify({ owner, owners, locks })}`,
        );
      const oldTransfers = await host.read(
        `[...s.transfer.transfers.values()].filter(t=>t.recording.recordingId===${JSON.stringify(id)}).map(t=>({id:t.id,state:t.state}))`,
      );
      const closes = await host.read("globalThis.heldCloseCount");
      for (let retry = 0; retry < 3; retry++) {
        if (phase === "receive") {
          const transferId = await guest.act(
            `const inventory=s.library.find(i=>i.recording.recordingId===${JSON.stringify(id)});return (await s.transfer.offer(${JSON.stringify(identities.get(host).participantId)},inventory,s.store)).id;`,
          );
          await host.wait(
            `s.transfer.transfers.get(${JSON.stringify(transferId)})?.state==='offered'`,
            "Explicit retry offered",
          );
          const failure = await host.act(
            `try{await s.transfer.accept(${JSON.stringify(transferId)},s.store);return 'unexpected success';}catch(error){return error.name;}`,
          );
          assert.equal(failure, "StorageTimeoutError");
        } else {
          const failure = await host.act(
            `try{await s.exportAll({recordingId:${JSON.stringify(id)}});return 'unexpected success';}catch(error){return error.name;}`,
          );
          assert.equal(failure, "StorageTimeoutError");
        }
        assert.equal(
          await host.read("globalThis.heldCloseCount"),
          closes,
          "Retry started another native writer behind the held close",
        );
      }
      await host.act("globalThis.releaseHeldClose();");
      await host.wait("!s.store.pendingError", "Late native close settles");
      if (phase === "receive") {
        for (const transfer of oldTransfers.filter((t) => t.state === "error"))
          assert.equal(
            await host.read(
              `s.transfer.transfers.get(${JSON.stringify(transfer.id)})?.state`,
            ),
            "error",
            "Late native close completed a cancelled transfer",
          );
      } else {
        assert.equal(
          await host.read(
            `(await s.store.catalogs()).filter(c=>c.inventory.recording.recordingId===${JSON.stringify(id)}).length`,
          ),
          0,
          "Late close committed a cancelled export",
        );
        await host.act("s.retryArchive();");
      }
      await collected(id);
      await verify(id, before, []);
      summary.push(
        `${phase} native close held past the real 30-second inactivity deadline; UI/peer readiness recover, locks retained, three retries start no writer, late close stays cancelled, verified retry collects unchanged segments`,
      );
      console.log(summary.at(-1));
    }
  } else if (process.argv[3] === "metadata") {
    for (const area of ["clocks", "events"])
      for (const browser of [host, guest]) {
        const id = await start();
        const before = [await snapshot(host), await snapshot(guest)];
        await browser.act(`globalThis.uncommittedAuxiliaryPath=null;
          const get=FileSystemDirectoryHandle.prototype.getFileHandle;
          FileSystemDirectoryHandle.prototype.getFileHandle=async function(name,options){
            if(this.name===${JSON.stringify(area)}&&options?.create&&!globalThis.uncommittedAuxiliaryPath)
              globalThis.uncommittedAuxiliaryPath=${JSON.stringify(area + "/")}+name;
            return get.call(this,name,options);
          };`);
        await holdClose(
          browser,
          "this.name===globalThis.uncommittedAuxiliaryPath?.split('/')[1]",
        );
        await browser.act(
          area === "clocks"
            ? "void s.store.clock(s.recording.meta,s.recording.clock.snapshot());"
            : "void s.recording.event('recovery-probe',{synthetic:true});",
        );
        await browser.wait(
          "globalThis.closeHeld",
          "Auxiliary native close intercepted",
        );
        const path = await browser.read("globalThis.uncommittedAuxiliaryPath");
        const owner = identities.get(browser).participantId;
        assert.match(path, /^(clocks|events)\/[a-f0-9-]{36}\.json$/);
        await browser.reload();
        await browser.wait(
          "s.room.connected && !!s.store && !s.busy",
          "Restore while auxiliary metadata is uncommitted",
        );
        await host.act("if(s.groupActive)await s.record();");
        await collected(id);
        await verify(id, before, [owner]);
        for (const reader of new Set([browser, host])) {
          const evidence = await reader.read(
            `new TextDecoder().decode(await s.store.fileBytes({recordingId:${JSON.stringify(id)},participantId:${JSON.stringify(owner)}},${JSON.stringify(path)}))`,
          );
          assert.equal(
            evidence,
            "",
            "Empty auxiliary evidence was replaced or removed",
          );
        }
        const timeline = await host.read(`(async()=>{
          const catalog=(await s.store.catalogs()).find(c=>c.inventory.recording.recordingId===${JSON.stringify(id)}&&c.inventory.recording.participantId===${JSON.stringify(owner)});
          let folder=s.store.root;
          for(const part of [...catalog.path,'metadata'])folder=await folder.getDirectoryHandle(part);
          return JSON.parse(await(await(await folder.getFileHandle(${JSON.stringify(owner + ".timeline.json")})).getFile()).text());
        })()`);
        assert.equal(timeline.complete, false);
        assert(timeline.auxiliaryIssues.some((i) => i.path === path));
        summary.push(
          `reload with uncommitted ${area} metadata on ${browser === host ? "host" : "guest"}; media recovered, empty evidence preserved, repeated partial export`,
        );
        console.log(summary.at(-1));
      }
  } else if (process.argv[3] === "export-metadata") {
    for (const suffix of [".timeline.json", ".export.json"]) {
      const id = await start();
      const before = [await snapshot(host), await snapshot(guest)];
      await holdClose(host, `this.name.endsWith(${JSON.stringify(suffix)})`);
      await host.act("void s.record();");
      await host.wait(
        "globalThis.closeHeld && s.archiveWriting",
        "Export JSON native close intercepted",
      );
      await host.reload();
      await host.wait(
        "s.room.connected && !!s.store",
        "Restore with interrupted export JSON",
      );
      await collected(id);
      await verify(id, before, []);
      summary.push(
        `reload while ${suffix} close is uncommitted; automatic and repeated export recover in the same take folder`,
      );
      console.log(summary.at(-1));
      if (suffix === ".export.json") {
        await host.act(`const catalogs=(await s.store.catalogs()).filter(c=>c.inventory.recording.recordingId===${JSON.stringify(id)});
          for(const catalog of catalogs){
            try{await s.store.participant(catalog.inventory.recording.recordingId,catalog.inventory.recording.participantId);throw new Error('Raw originals unexpectedly remain');}
            catch(error){if(error.name!=='NotFoundError')throw error;}
            let folder=s.store.root;
            for(const part of [...catalog.path,'metadata'])folder=await folder.getDirectoryHandle(part);
            const writable=await(await folder.getFileHandle(catalog.inventory.recording.participantId+'.export.json')).createWritable();
            await writable.write(new Uint8Array());await writable.close();
          }`);
        await host.stop();
        await host.start();
        await restore(host, links.get(host), identities.get(host));
        await verify(id, before, []);
        summary.push(
          "browser restart with empty export markers after raw segments retired; verified archives repair markers without recreating originals",
        );
        console.log(summary.at(-1));
      }
    }
  } else if (process.argv[3] === "guest-export") {
    const id = await start();
    const before = [await snapshot(host), await snapshot(guest)];
    await guest.act("s.transfer.bytesPerSecond=()=>1;");
    await host.act("await s.record();");
    await host.stop();
    await guest.wait(
      "!s.recording && s.sync.status.pending>0",
      "Guest waits for offline host",
    );
    await guest.act(`await s.exportAll({recordingId:${JSON.stringify(id)}});`);
    assert.equal(
      await guest.read(
        `(await s.store.scan(${JSON.stringify(id)},s.room.credentials.participantId)).complete`,
      ),
      true,
      "Guest export removed pending originals",
    );
    await guest.stop();
    await guest.start();
    await restore(guest, links.get(guest), identities.get(guest));
    await guest.wait(
      "s.sync.status.pending>0",
      "Local guest export remains queued after restart",
    );
    await host.start();
    await restore(host, links.get(host), identities.get(host));
    await collected(id);
    await verify(id, before, []);
    await guest.wait(
      "s.sync.status.pending===0 && s.library.length===1 && !!s.library[0].archive && !!s.library[0].transferredTo",
      "Local export and host receipt share one inventory",
    );
    await guest.act(`await s.exportAll({recordingId:${JSON.stringify(id)}});`);
    summary.push(
      "offline guest exports, restarts, transfers original segments to returning host, and re-exports its local archive after receipt",
    );
    console.log(summary.at(-1));
  } else {
    let id, before;
    if (process.argv[3] !== "finalization") {
      // Both full browser processes end and restart with the same disk profiles.
      for (const browser of [guest, host]) {
        await browser.stop();
        await browser.start();
        await restore(browser, links.get(browser), identities.get(browser));
      }
      summary.push("graceful browser restart in preparation, both roles");
      console.log(summary.at(-1));

      id = await start();
      before = [await snapshot(host), await snapshot(guest)];
      assert.equal(await host.read("s.mark(0)"), true);
      const markerFile = async (browser) =>
        browser.act(`
        const marker=s.room.state.take.markers[0];
        const base=await s.store.participant(${JSON.stringify(id)},s.room.credentials.participantId);
        const events=await base.getDirectoryHandle('events');
        return (await (await events.getFileHandle(marker.id+'.json')).getFile()).text();`);
      const markers = new Map();
      for (const browser of [guest, host]) {
        await browser.wait(
          "s.room.state.take.markers?.length===1",
          "Marker observed before restart",
        );
        await browser.wait(
          "s.recording.metadataJobs.size===0",
          "Marker committed before restart",
        );
        markers.set(browser, await markerFile(browser));
      }
      for (const browser of [guest, host]) {
        await browser.stop(true);
        await browser.start();
        await restore(browser, links.get(browser), identities.get(browser));
        const continued = await continueCapture(browser, id);
        const prior = before.find((entry) => entry.owner === continued.owner);
        assert(
          continued.segments.some(
            (segment) =>
              !prior.segments.some((old) => old.trackId === segment.trackId),
          ),
        );
        before.push(continued);
        assert.equal(await markerFile(browser), markers.get(browser));
      }
      await host.act("if(s.groupActive)await s.record();");
      await collected(id);
      await verify(
        id,
        before,
        before.map((i) => i.owner),
      );
      for (const browser of [host, guest]) {
        await browser.stop();
        await browser.start();
        await restore(browser, links.get(browser), identities.get(browser));
      }
      await host.wait(
        "s.library.length===2 && s.sessions.length===1",
        "Acknowledged historical take persists",
      );
      await guest.wait(
        "s.sync.status.pending===0",
        "Acknowledged guest does not resend after browser restart",
      );
      summary.push(
        "hard browser process kill and explicit continuation of the same take in both roles; unchanged markers and earlier segments, fresh tracks, acknowledged restart and repeated export",
      );
      console.log(summary.at(-1));

      id = await start();
      before = [await snapshot(host), await snapshot(guest)];
      for (const browser of [guest, host]) {
        await browser.rendererCrash();
        await restore(browser, links.get(browser), identities.get(browser));
      }
      await host.act("if(s.groupActive)await s.record();");
      await collected(id);
      await verify(
        id,
        before,
        before.map((i) => i.owner),
      );
      summary.push("actual renderer crash during recording, both roles");
      console.log(summary.at(-1));
    }
    for (const browser of [host, guest]) {
      id = await start();
      before = [await snapshot(host), await snapshot(guest)];
      await holdClose(browser, "this.name==='completion.json'");
      await host.act("void s.record();");
      await browser.wait(
        "globalThis.closeHeld",
        "Final completion-file close intercepted",
      );
      await browser.reload();
      await browser.wait(
        "s.room.connected && !!s.store && !s.busy",
        "Restore after finalization reload",
      );
      await collected(id);
      await verify(id, before, [identities.get(browser).participantId]);
      summary.push(
        `reload while ${browser === host ? "host" : "guest"} completion file is uncommitted`,
      );
      console.log(summary.at(-1));
    }

    id = await start();
    before = [await snapshot(host), await snapshot(guest)];
    await holdClose(
      host,
      "/\\.(mp4|wav)$/.test(this.name)&&!/^\\d+_/.test(this.name)",
    );
    await host.act("void s.record();");
    await host.wait(
      "globalThis.closeHeld && s.archiveWriting",
      "Export close intercepted before catalog commit",
    );
    await host.reload();
    await host.wait("s.room.connected && !!s.store", "Restore during export");
    await collected(id);
    await verify(id, before, []);
    summary.push(
      "reload while exported media close is uncommitted, then automatic and repeated export",
    );
    console.log(summary.at(-1));
  }
  assert.deepEqual(host.failures, []);
  assert.deepEqual(guest.failures, []);
  console.log(
    JSON.stringify({
      browser: host.version,
      cases: summary,
      unhandledOrCsp: 0,
      profiles:
        "disposable persistent disk profiles; OPFS diagnostic media only",
    }),
  );
} finally {
  await Promise.allSettled([host.stop(), guest.stop()]);
  console.log("Disposable test profiles retained for inspection: " + root);
}
