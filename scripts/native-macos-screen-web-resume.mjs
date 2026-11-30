import assert from "node:assert/strict";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { decodeSavedOriginal } from "./native-macos-screen-web-media.mjs";

// The same real Web room remains connected throughout native host retirement
// and Resume; no rejoin, reissued guest identity or direct media feed.
export async function resumeWebPeer({
  browser,
  caseRoot,
  marker,
  save,
  color,
  screenFrames,
  last,
  original,
}) {
  const held = await marker(caseRoot, "host-owners-held.json");
  assert(
    held.actualCameraDecoderHeld &&
      held.actualScreenDecoderHeld &&
      held.actualAudioOutputHeld,
  );
  assert(
    held.identityStillLeased && held.allFeedsClosed && held.staleRowsCleared,
  );
  await browser.wait(
    "s.room.connected&&s.mesh.remotes.size===0",
    "Web observes full native host departure",
  );
  const guest = await browser.act(
    "return {participantId:s.room.credentials.participantId,roomId:s.room.credentials.roomId};",
  );
  save(path.join(caseRoot, "web-host-departed.json"), {
    actualHostDeparture: true,
    guestStayedConnected: true,
    guest,
  });
  const disconnected = await marker(caseRoot, "host-disconnected.json");
  assert(
    disconnected.actualDecoderAndAudioJoins &&
      disconnected.identityReleasedOnlyAfterLastOwner,
  );
  const resumed = await marker(caseRoot, "host-resumed-no-capture.json");
  assert(
    resumed.sameIdentity &&
      resumed.sameSavedOriginal &&
      resumed.captureNotRearmed,
  );
  assert.equal(resumed.freshPlaybackPortCount, 2);
  assert(
    resumed.videoReceiveUsesExistingDefault &&
      resumed.audioOutputRequiresExplicitEnable &&
      resumed.freshPortsInitiallyEmpty,
  );
  await browser.wait(
    "s.room.connected&&s.mesh.remotes.size===1&&[...s.mesh.remotes.values()][0].control?.readyState==='open'&&[...s.mesh.remotes.values()][0].files?.readyState==='open'",
    "Same Web guest links to fully resumed native host",
  );
  const empty = () =>
    browser.act(`const r=[...s.mesh.remotes.values()][0],stats=await r.pc.getStats();
    return {link:r.linkId,slots:r.pc.getTransceivers().map(t=>({kind:t.receiver.track.kind,mid:t.mid})),
      inbound:[...stats.values()].filter(x=>x.type==='inbound-rtp'&&x.kind==='video').map(x=>({mid:x.mid,frames:x.framesDecoded??0}))};`);
  const before = await empty();
  assert.notEqual(before.link, last.link);
  assert.equal(before.link, resumed.newRtcLink);
  assert.equal(screenFrames(before), 0);
  assert(before.inbound.every((r) => r.frames === 0));
  await delay(600);
  const after = await empty();
  assert.equal(after.link, before.link);
  assert.equal(screenFrames(after), 0);
  assert(after.inbound.every((r) => r.frames === 0));
  const sameGuest = await browser.act(
    "return {participantId:s.room.credentials.participantId,roomId:s.room.credentials.roomId};",
  );
  assert.deepEqual(sameGuest, guest);
  save(path.join(caseRoot, "web-resumed-no-screen.json"), {
    before,
    after,
    observedNoImplicitScreenMs: 600,
    sameGuestIdentity: true,
  });
  const receive = await marker(caseRoot, "host-resumed-receive.json");
  assert(receive.screen.width < receive.screen.height);
  assert(receive.nonSilentSamplesToSilentOutput >= 4800);
  await marker(caseRoot, "host-resumed-green-ready.json");
  // The actual Core refreshes its fixed SDP slots after late explicit consent.
  // No Web control close/retry, session rejoin or media feed injection.
  await browser.wait(
    `[...s.mesh.remotes.values()][0]?.linkId!==${JSON.stringify(before.link)}&&[...s.mesh.remotes.values()][0]?.control?.readyState==='open'&&[...s.mesh.remotes.values()][0]?.files?.readyState==='open'`,
    "Automatic Core RTC rebuild after late native Screen consent",
  );
  const green = await color(
    "green after full host Resume and new explicit pick",
    1,
    last,
  );
  assert.notEqual(green.link, before.link);
  save(path.join(caseRoot, "web-resumed-green.json"), green);
  const nativeOriginal = await marker(caseRoot, "host-resumed-original.json");
  assert(
    nativeOriginal.sameActualSavedBytes &&
      nativeOriginal.sameIdentityBytes &&
      nativeOriginal.noNewOriginal,
  );
  const decoded = await decodeSavedOriginal({
    browser,
    caseRoot: path.join(caseRoot, "after-resume"),
    marker,
    save,
  });
  assert.deepEqual(decoded, original);
  assert.deepEqual(browser.failures, []);
  const result = {
    fullHostDisconnectResume: true,
    allActualOwnersJoinedBeforeIdentityRelease: true,
    sameGuestIdentity: true,
    noAutomaticCapture: true,
    noNewOriginal: true,
    newRtcLink: green.link,
    initialResumedRtcLink: before.link,
    automaticCoreRtcRebuildForLateConsent: true,
    manualWebControlCloseForLateConsent: false,
    receivedNativeScreen: green,
    savedReDecoded: decoded,
    freshNativeReceive: receive,
  };
  save(path.join(caseRoot, "web-resumed-original-decoded.json"), result);
  return result;
}
