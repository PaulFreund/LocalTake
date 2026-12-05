import assert from "node:assert/strict";

// Invoked by studio-smoke.mjs [local dev URL] recovery. All media are synthetic
// and all file handles belong to disposable browser contexts, never user media.
export async function recoveryCases(api) {
  let { host, guest } = api;
  const { pages, createPage, send, evaluate, wait, bindStudio, delay } = api;
  const identity = async (page) =>
    evaluate(
      page,
      "({roomId:s.room.credentials.roomId,participantId:s.room.credentials.participantId})",
    );
  const originalHost = await identity(host),
    originalGuest = await identity(guest);
  const reopen = async (page) => {
    const link = await evaluate(page, "location.href");
    const { contextId, targetId } = pages.get(page);
    await send("Target.closeTarget", { targetId });
    const next = await createPage({
      contextId,
      pageUrl: link,
      expectStorage: false,
    });
    await wait(
      next,
      "s.room.connected && !!s.store && !s.busy",
      "Closed tab restores identity and archive",
    );
    return next;
  };
  const prepare = async (page, probe = true) => {
    await send("Page.bringToFront", {}, page);
    await send("Emulation.setFocusEmulationEnabled", { enabled: true }, page);
    await evaluate(
      page,
      `await s.ensureDefaultSources(); await s.capture.synthetic();
      for(const kind of ['audio','video']) {
        const keep=s.capture.sources.find(x=>x.kind===kind&&x.synthetic);
        for(const source of s.capture.sources.filter(x=>x.kind===kind&&x!==keep)) s.capture.remove(source.id);
      }
      s.invalidate(); s.syncDialog=false; s.changed(); true`,
    );
    if (probe)
      await wait(
        page,
        "s.probePassed && !s.probing && (s.armed||(s.arm(true),s.armed))",
        "Reopened synthetic sources ready",
      );
  };
  const start = async () => {
    await prepare(host);
    await prepare(guest);
    await wait(
      host,
      "s.room.state.peers.length===2 && s.room.state.peers.every(p=>p.ready) && !s.startBlocked",
      "Both peers ready for another take",
    );
    await evaluate(host, "await s.record(); true");
    for (const page of [host, guest])
      await wait(
        page,
        "s.recording?.status.sources.length===2 && s.recording.status.sources.every(t=>t.segments>0)",
        "Both sources have durable segments",
      );
    return evaluate(host, "s.recording.meta.recordingId");
  };
  const segments = (page) =>
    evaluate(
      page,
      "(await s.store.scan(s.recording.meta.recordingId,s.room.credentials.participantId)).segments.map(t=>({trackId:t.trackId,epochId:t.epochId,sequence:t.sequence,sha256:t.sha256}))",
    );
  const resumeButton =
    "[...document.querySelectorAll('button')].find(button=>button.textContent.trim()==='Aufnahme fortsetzen')";
  const resumeLocal = async (page, id) => {
    assert.equal(
      await evaluate(page, "!s.recording && !!s.interruptedTake"),
      true,
    );
    await prepare(page, false);
    await wait(
      page,
      `!!(${resumeButton}) && !(${resumeButton}).disabled`,
      "Continuation available after choosing sources",
    );
    await evaluate(page, `(${resumeButton}).click(); true`);
    await wait(
      page,
      `s.recording?.meta.recordingId===${JSON.stringify(id)} && s.recording.status.sources.length===2 && s.recording.status.sources.every(t=>t.segments>0)`,
      "Reopened recorder commits new originals to the active take",
    );
    return evaluate(page, "s.recording.status.sources.map(t=>t.trackId)");
  };
  const settled = (id) =>
    wait(
      host,
      `!s.recording && !s.groupRecording && !s.uploadPending && !s.exportPending && !s.archiveWriting && s.library.filter(i=>i.recording.recordingId===${JSON.stringify(id)}).length===2 && !s.busy`,
      "Recovered take collected at host",
    );
  const verify = async (id, owner, durable, resumedTracks = []) => {
    const inventories = await evaluate(
      host,
      `s.library.filter(i=>i.recording.recordingId===${JSON.stringify(id)}).map(i=>({participantId:i.recording.participantId,complete:i.complete,segments:i.segments.map(t=>({trackId:t.trackId,epochId:t.epochId,sequence:t.sequence,sha256:t.sha256}))}))`,
    );
    assert.equal(inventories.length, 2);
    const partial = inventories.find(
      (i) => i.participantId === owner.participantId,
    );
    assert.equal(partial.complete, false, "Reload must remain visibly partial");
    for (const segment of durable)
      assert(
        partial.segments.some(
          (s) => JSON.stringify(s) === JSON.stringify(segment),
        ),
        "A durable segment or its identity changed",
      );
    for (const track of resumedTracks) {
      assert(!durable.some((segment) => segment.trackId === track));
      assert(partial.segments.some((segment) => segment.trackId === track));
    }
    assert.equal(
      inventories.find((i) => i.participantId !== owner.participantId).complete,
      true,
    );
    await evaluate(
      host,
      `await s.exportAll({recordingId:${JSON.stringify(id)}}); await s.exportAll({recordingId:${JSON.stringify(id)}}); true`,
    );
    const catalogs = await evaluate(
      host,
      `(await s.store.catalogs()).filter(c=>c.inventory.recording.recordingId===${JSON.stringify(id)}).map(c=>({path:c.path.join('/'),fingerprint:c.fingerprint}))`,
    );
    assert.equal(catalogs.length, 2);
    assert.equal(
      new Set(catalogs.map((c) => c.path)).size,
      1,
      "Repeated export duplicated the take folder",
    );
  };

  if (process.env.LOCALTAKE_SMOKE_ONLY_RESTART === "1") {
    await restartCoordinator();
    return { host, guest };
  }
  let id = await start();
  const duplicate = await createPage({
    contextId: pages.get(host).contextId,
    pageUrl: await evaluate(host, "location.href"),
    expectStorage: false,
  });
  await wait(
    duplicate,
    "/anderen Tab/.test(s.error)",
    "Duplicate identity is rejected",
  );
  assert.equal(await evaluate(host, "s.room.connected && !!s.recording"), true);
  await send("Target.closeTarget", { targetId: pages.get(duplicate).targetId });
  const guestSegments = await segments(guest);
  guest = await reopen(guest);
  assert.deepEqual(await identity(guest), originalGuest);
  const resumedGuest = await resumeLocal(guest, id);
  await evaluate(host, "await s.record(); true");
  await settled(id);
  await verify(id, originalGuest, guestSegments, resumedGuest);
  console.log(
    "Recovery: duplicate identity blocked; guest continues the same take after reopening and transfers old and new segments",
  );

  id = await start();
  const hostSegments = await segments(host);
  host = await reopen(host);
  assert.deepEqual(await identity(host), originalHost);
  const resumedHost = await resumeLocal(host, id);
  await evaluate(host, "await s.record(); true");
  await settled(id);
  await verify(id, originalHost, hostSegments, resumedHost);
  console.log(
    "Recovery: reopened host continues the same take, stops both peers and retains old and new originals",
  );

  id = await start();
  const cancelledSegments = await segments(guest);
  guest = await reopen(guest);
  await prepare(guest, false);
  await wait(
    guest,
    `!!(${resumeButton}) && !(${resumeButton}).disabled`,
    "Interrupted guest can attempt continuation",
  );
  await evaluate(
    guest,
    `
    const read=s.store.unfinishedRecording.bind(s.store);
    s.store.unfinishedRecording=async(...args)=>{
      await new Promise(resolve=>globalThis.releaseInterruptedRead=resolve);
      return read(...args);
    };
    (${resumeButton}).click(); true`,
  );
  await wait(
    guest,
    "!!globalThis.releaseInterruptedRead",
    "Continuation has opened its archive",
  );
  await evaluate(host, "await s.record(); true");
  await wait(
    guest,
    "s.room.state.take.phase!=='recording'",
    "Stop supersedes continuation",
  );
  await evaluate(
    guest,
    "delete s.store.unfinishedRecording; globalThis.releaseInterruptedRead(); true",
  );
  await settled(id);
  await verify(id, originalGuest, cancelledSegments);
  assert.deepEqual(
    await evaluate(
      guest,
      `(await s.store.scan(${JSON.stringify(id)},s.room.credentials.participantId)).recording.trackIds`,
    ),
    [...new Set(cancelledSegments.map((segment) => segment.trackId))],
    "A stopped take must never enroll fresh tracks after pending I/O",
  );
  console.log(
    "Recovery: confirmed stop cancels pending continuation and preserves the original inventory",
  );

  id = await start();
  await evaluate(
    guest,
    "globalThis.recoveryRecorder=s.recording; s.room.lastReplyAt=performance.now()-21_000; s.room.resume(); true",
  );
  await wait(
    guest,
    "s.room.connected && s.recording===recoveryRecorder",
    "Silent transport reconnect keeps the same recorder",
  );
  await delay(2500);
  await evaluate(host, "await s.record(); true");
  await settled(id);
  assert.equal(
    await evaluate(
      host,
      `s.library.filter(i=>i.recording.recordingId===${JSON.stringify(id)}).every(i=>i.complete)`,
    ),
    true,
  );
  host = await reopen(host);
  guest = await reopen(guest);
  assert.deepEqual(await identity(host), originalHost);
  assert.deepEqual(await identity(guest), originalGuest);
  await wait(
    host,
    "s.sessions.length===5 && s.sessions.every(t=>t.participants.length===2)",
    "All historical session participants survive reopen",
  );
  console.log(
    "Recovery: signaling replacement keeps live recording; both roles reopen all five takes with stable identities",
  );
  if (process.env.LOCALTAKE_SMOKE_RESTART_COORDINATOR === "1")
    await restartCoordinator();
  return { host, guest };

  async function restartCoordinator() {
    const durable = process.env.LOCALTAKE_SMOKE_DURABLE_RESTART === "1";
    const takeId = await start();
    const hostBefore = await segments(host),
      guestBefore = await segments(guest);
    if (durable) {
      for (const page of [host, guest])
        await evaluate(
          page,
          "globalThis.recoveryRecorder=s.recording; globalThis.recoveryConnection=s.room.state.peers.find(p=>p.id===s.room.credentials.participantId).connectionId; true",
        );
    }
    console.log("RECOVERY_RESTART_COORDINATOR");
    if (durable) {
      for (const page of [host, guest])
        await wait(
          page,
          `s.room.connected && s.recording===recoveryRecorder && s.room.state.take?.id===${JSON.stringify(takeId)} && s.room.state.take.phase==='recording' && s.room.state.peers.find(p=>p.id===s.room.credentials.participantId)?.connectionId!==recoveryConnection`,
          "Coordinator restart preserves the active recorder and take",
        );
      for (const [page, before] of [
        [host, hostBefore],
        [guest, guestBefore],
      ])
        await wait(
          page,
          `(await s.store.scan(s.recording.meta.recordingId,s.room.credentials.participantId)).segments.length>${before.length}`,
          "Recorder commits more segments after coordinator restart",
        );
      await evaluate(host, "await s.record(); true");
    } else {
      for (const page of [host, guest])
        await wait(
          page,
          `s.room.connected && !s.recording && !s.pendingStart && s.lastRecording?.meta.recordingId===${JSON.stringify(takeId)} && s.room.state.take===null`,
          "Orphaned recorder finalizes after coordinator restart",
        );
    }
    await settled(takeId);
    assert.deepEqual(await identity(host), originalHost);
    assert.deepEqual(await identity(guest), originalGuest);
    const inventories = await evaluate(
      host,
      `s.library.filter(i=>i.recording.recordingId===${JSON.stringify(takeId)}).map(i=>({id:i.recording.participantId,complete:i.complete,segments:i.segments.map(t=>({trackId:t.trackId,epochId:t.epochId,sequence:t.sequence,sha256:t.sha256}))}))`,
    );
    for (const [owner, before] of [
      [originalHost, hostBefore],
      [originalGuest, guestBefore],
    ]) {
      const recovered = inventories.find((i) => i.id === owner.participantId);
      assert(recovered, "Restart changed the original participant identity");
      if (durable) assert.equal(recovered.complete, true);
      for (const segment of before)
        assert(
          recovered.segments.some(
            (s) => JSON.stringify(s) === JSON.stringify(segment),
          ),
          "Restart lost a committed segment",
        );
    }
    console.log(
      durable
        ? "Recovery: both active recorders continue across a coordinator process restart and deliver complete originals with unchanged segment hashes"
        : "Recovery: real isolated coordinator restart finalizes both orphaned recorders and collects their original take with unchanged segment hashes",
    );
  }
}
