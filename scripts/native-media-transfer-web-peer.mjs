import assert from "node:assert/strict";
import path from "node:path";

export async function lateTransferConsent({
  browser,
  caseRoot,
  marker,
  save,
  wait,
  previousLink,
  nativeId,
  webId,
  recordingId,
  partialBefore,
  readPartial,
}) {
  assert.equal(
    partialBefore.filter((f) => f.path.endsWith(".segment.json")).length,
    1,
  );
  const requested = await marker(caseRoot, "media-capability-requested.json");
  assert.equal(requested.previousLink, previousLink);
  assert.equal(requested.recordingId, recordingId);
  assert.equal(requested.nativeParticipantId, nativeId);
  assert(
    requested.privateCoreAdapterOptIn && requested.normalUiPolicyUnchanged,
  );
  let observed;
  await wait(async () => {
    observed =
      await browser.act(`const r=[...s.mesh.remotes.values()][0];if(!r)return null;
      const stats=await r.pc.getStats(),slots=r.pc.getTransceivers().map(t=>({kind:t.receiver.track.kind,mid:t.mid,direction:t.currentDirection}));
      return {link:r.linkId,control:r.control?.readyState,files:r.files?.readyState,slots,
        inbound:[...stats.values()].filter(x=>x.type==='inbound-rtp').map(x=>({kind:x.kind,mid:x.mid,frames:x.framesDecoded??0,width:x.frameWidth,height:x.frameHeight,packets:x.packetsReceived??0,samples:x.totalSamplesReceived??0,energy:x.totalAudioEnergy??0,codec:stats.get(x.codecId)?.mimeType})),
        participantId:s.room.credentials?.participantId,roomId:s.room.credentials?.roomId,
        connected:s.room.connected,recording:s.recording?.meta.recordingId??null,
        held:wire.held,paused:wire.pause,finalAck:wire.incoming.concat(wire.outgoing).filter(m=>m.type==='complete').length};`);
    if (
      !observed ||
      observed.link === previousLink ||
      observed.control !== "open" ||
      observed.files !== "open"
    )
      return false;
    const video = (index) =>
      observed.inbound.find((s) => s.mid === observed.slots[index]?.mid);
    const sound = observed.inbound.find((s) => s.kind === "audio");
    return (
      video(1)?.frames >= 5 &&
      video(2)?.frames >= 5 &&
      sound?.packets >= 5 &&
      sound.samples > 4800 &&
      sound.energy > 1e-6
    );
  }, "Automatic late media RTC refresh and actual H264/Opus decode while Original transfer remains partial");
  const ready = await marker(caseRoot, "media-capability-ready.json");
  assert.equal(ready.link, observed.link);
  assert(
    ready.savedOriginalAndProfileBytesExact &&
      ready.identityLeaseHeld &&
      ready.sameFinishedTake,
  );
  assert.deepEqual(
    observed.slots.map((s) => s.kind),
    ["audio", "video", "video"],
  );
  for (const index of [1, 2])
    assert.equal(
      observed.inbound
        .find((s) => s.mid === observed.slots[index].mid)
        .codec.toLowerCase(),
      "video/h264",
    );
  assert.equal(
    observed.inbound.find((s) => s.kind === "audio").codec.toLowerCase(),
    "audio/opus",
  );
  assert(observed.connected && observed.held && observed.paused);
  assert.equal(observed.participantId, webId);
  assert.equal(observed.recording, null);
  assert.equal(observed.finalAck, 0);
  const partialAfter = await readPartial();
  assert.deepEqual(
    partialAfter,
    partialBefore,
    "Durably received partial files stay byte-identical across capability refresh",
  );
  const proof = {
    ...observed,
    previousLink,
    recordingId,
    partialBefore,
    partialAfter,
    automaticRtcRefresh: true,
    manualRtcInterventionForLateConsent: false,
    firstCommittedSegmentRetained: true,
    noFinalAckWhileHeld: true,
    realH264AndOpusDecoded: true,
    normalUiPolicyUnchanged: true,
  };
  save(path.join(caseRoot, "media-capability-web-ready.json"), proof);
  return proof;
}
