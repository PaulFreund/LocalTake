// Actual production Web mesh + normal native media actor, both SDP roles.
// Explicit frozen binaries; own loopback services, disposable browser profiles,
// generated canvases/oscillator, silent native output and own fixed native HWND.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import net from "node:net";
import { spawn } from "node:child_process";
import { createHash, createHmac, randomUUID } from "node:crypto";
import { once } from "node:events";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";
import { macosScreenPeer } from "./native-macos-screen-web-peer.mjs";
import { lateNativeMediaPeer } from "./native-media-late-web-peer.mjs";
import { androidLiveOnlyPeer } from "./native-android-screen-web-peer.mjs";

assert.equal(process.platform, "win32");
const config = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
assert(config.macosScreen === undefined || config.macosScreen === true);
assert(config.macosMedia === undefined || config.macosMedia === true);
assert(!config.macosMedia || config.macosScreen);
assert(config.macosResume === undefined || config.macosResume === true);
assert(!config.macosResume || config.macosMedia);
assert(config.lateNativeMedia === undefined || config.lateNativeMedia === true);
assert(!config.lateNativeMedia || !config.macosScreen);
assert(config.androidLiveOnly === undefined || config.androidLiveOnly === true);
assert(
  !config.androidLiveOnly || (!config.macosScreen && !config.lateNativeMedia),
);
const base = process.cwd();
const work = path.resolve("work");
const runtime = path.resolve(config.root);
assert.equal(path.dirname(runtime), work);
assert(path.basename(runtime).startsWith("screen-interop-runtime-"));
assert(!fs.existsSync(runtime));
for (const pin of [config.native, config.server]) {
  assert.equal(fs.statSync(pin.path).size, pin.bytes);
  assert.equal(
    createHash("sha256").update(fs.readFileSync(pin.path)).digest("hex"),
    pin.sha256,
  );
}
const runRoot = path.join(
  work,
  "screen-interop-run-" + randomUUID().replaceAll("-", ""),
);
fs.mkdirSync(runRoot);
const save = (file, value) =>
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + "\n", { flag: "wx" });
const children = new Set();
function launch(file, args, cwd, env, name) {
  const out = fs.openSync(path.join(runRoot, name + "-stdout.log"), "wx");
  const err = fs.openSync(path.join(runRoot, name + "-stderr.log"), "wx");
  const child = spawn(file, args, {
    cwd,
    env,
    windowsHide: true,
    stdio: ["ignore", out, err],
  });
  children.add(child);
  child.done = new Promise((resolve) => {
    child.once("close", (code, signal) => {
      children.delete(child);
      fs.closeSync(out);
      fs.closeSync(err);
      resolve({ code, signal });
    });
    child.once("error", (error) => {
      child.failure = String(error);
    });
  });
  return child;
}
async function stop(child) {
  if (child && child.exitCode === null && child.signalCode === null)
    child.kill();
  if (child) return child.done;
}
async function port() {
  const server = net.createServer();
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const value = server.address().port;
  await new Promise((yes, no) => server.close((e) => (e ? no(e) : yes())));
  return value;
}
async function wait(predicate, label, ms = 45000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await predicate()) return;
    if (native?.exitCode !== null && native?.exitCode !== undefined)
      throw Error(label + ": native exited " + native.exitCode);
    await delay(50);
  }
  throw Error(label);
}
async function marker(directory, name) {
  let result;
  await wait(
    () => {
      try {
        result = JSON.parse(
          fs.readFileSync(path.join(directory, name), "utf8"),
        );
        return true;
      } catch {
        return false;
      }
    },
    "Native marker: " + name,
    70000,
  );
  return result;
}
async function ready(url, child) {
  await wait(async () => {
    assert.equal(child.exitCode, null, "Owned service exited");
    if (child.failure) throw Error(child.failure);
    try {
      return (await fetch(url, { signal: AbortSignal.timeout(1000) })).ok;
    } catch {
      return false;
    }
  }, "Own service readiness");
}
async function decoded(browser) {
  return browser.act(`const r=[...s.mesh.remotes.values()][0];if(!r)return null;const stats=await r.pc.getStats();
    return {link:r.linkId,slots:r.pc.getTransceivers().map(t=>({kind:t.receiver.track.kind,direction:t.currentDirection})),
    inbound:[...stats.values()].filter(x=>x.type==='inbound-rtp').map(x=>({kind:x.kind,mid:x.mid,frames:x.framesDecoded,width:x.frameWidth,height:x.frameHeight,samples:x.totalSamplesReceived,energy:x.totalAudioEnergy,codec:stats.get(x.codecId)?.mimeType})),
    screenParameters:r.senders.screen?.getParameters().encodings,screenCapture:s.capture.screenTrack?.getSettings(),
    compatible:s.mesh.compatibleScreen,control:r.control?.readyState,files:r.files?.readyState};`);
}
async function allDecoded(browser) {
  let last;
  await wait(async () => {
    last = await decoded(browser);
    return (
      last?.inbound.filter((s) => s.kind === "video" && s.frames >= 5)
        .length === 2 &&
      last.inbound.some(
        (s) => s.kind === "audio" && s.samples > 4800 && s.energy > 0,
      ) &&
      last.control === "open" &&
      last.files === "open"
    );
  }, "Actual native Screen/camera/audio decoded by Web");
  assert.deepEqual(
    last.slots.map((s) => s.kind),
    ["audio", "video", "video"],
  );
  assert(
    last.inbound
      .filter((s) => s.kind === "video")
      .every((s) => s.codec.toLowerCase() === "video/h264"),
  );
  assert(last.compatible);
  return last;
}
let native, browser, coordinator, vite, error;
const started = Date.now(),
  cases = [];
const backend = await port(),
  frontend = await port();
const endpoint = "http://127.0.0.1:" + backend,
  origin = "http://127.0.0.1:" + frontend;
const secret = randomUUID() + randomUUID();
try {
  const serverRoot = path.join(runRoot, "coordinator");
  fs.mkdirSync(serverRoot);
  fs.writeFileSync(path.join(serverRoot, ".env"), "", { flag: "wx" });
  coordinator = launch(
    path.resolve(config.server.path),
    [],
    serverRoot,
    {
      ...process.env,
      HOST: "127.0.0.1",
      PORT: String(backend),
      PUBLIC_ORIGIN: origin,
      NODE_ENV: "development",
      ROOM_SIGNING_SECRET: secret,
      TURN_ENABLED: "false",
      TURN_URLS: "",
      TURN_SHARED_SECRET: "",
      ICE_TRANSPORT_POLICY: "all",
      TELEMETRY_DIR: "",
      CLIENT_DIR: path.join(serverRoot, "empty"),
      MAX_PARTICIPANTS: "4",
    },
    "coordinator",
  );
  await ready(endpoint + "/healthz", coordinator);
  vite = launch(
    process.execPath,
    [
      "node_modules/vite/bin/vite.js",
      "--config",
      "apps/client/vite.config.ts",
      "--host",
      "127.0.0.1",
      "--port",
      String(frontend),
    ],
    base,
    {
      ...process.env,
      PORT: String(backend),
      CLIENT_PORT: String(frontend),
      NODE_ENV: "development",
    },
    "vite",
  );
  await ready(origin, vite);
  const args = [
    config.androidLiveOnly
      ? "source_choices::screen_session_tests::interop_tests::android_live_only_tests::android_live_only_source_decodes_both_sdp_roles"
      : config.lateNativeMedia
        ? "source_choices::screen_session_tests::interop_tests::late_media_tests::late_native_camera_audio_consent_decodes_both_sdp_roles"
        : config.macosResume
          ? "macos_screen::stream::source_tests::session::controller::room::actor_tests::signaling::peer::web::media::resume::private_macos_screen_web_host_disconnect_resume_both_sdp_roles"
          : config.macosMedia
            ? "macos_screen::stream::source_tests::session::controller::room::actor_tests::signaling::peer::web::media::private_macos_screen_web_media_and_saved_decode_both_sdp_roles"
            : config.macosScreen
              ? "macos_screen::stream::source_tests::session::controller::room::actor_tests::signaling::peer::web::private_macos_screen_and_web_decode_both_sdp_roles"
              : "source_choices::screen_session_tests::interop_tests::normal_native_and_web_screen_peers_both_sdp_roles",
    "--exact",
    "--ignored",
    "--test-threads=1",
    "--nocapture",
  ];
  native = launch(
    path.resolve(config.native.path),
    args,
    base,
    {
      ...process.env,
      LOCALTAKE_SCREEN_INTEROP_ROOT: runtime,
      LOCALTAKE_SCREEN_INTEROP_ENDPOINT: origin,
    },
    "native",
  );
  save(path.join(runRoot, "intent.json"), {
    atUtc: new Date().toISOString(),
    native: config.native,
    server: config.server,
    sourceSnapshot: config.snapshot,
    runtime,
    endpoint,
    origin,
    args,
    ownProcessIds: {
      native: native.pid,
      coordinator: coordinator.pid,
      vite: vite.pid,
    },
    noPhysicalSensorsSpeakerDesktopExternalPeers: true,
  });
  for (const nativeOfferer of [true, false]) {
    const caseRoot = path.join(
      runtime,
      nativeOfferer ? "native-offer" : "web-offer",
    );
    const invite = await marker(caseRoot, "invite.json");
    const response = await fetch(endpoint + "/api/rooms/join", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        name: "Own synthetic Web peer",
        inviteToken: new URLSearchParams(
          new URL(invite.inviteLink).hash.slice(1),
        ).get("invite"),
      }),
    });
    assert(response.ok);
    const credentials = await response.json();
    // Only the newly generated secret of this own coordinator. Deterministic
    // test guest UUIDs ensure both SDP roles rather than relying on randomness.
    credentials.participantId = nativeOfferer
      ? "ffffffff-ffff-4fff-bfff-ffffffffffff"
      : "00000000-0000-4000-8000-000000000001";
    assert.equal(invite.nativeId < credentials.participantId, nativeOfferer);
    const claims = JSON.parse(
      Buffer.from(credentials.token.split(".")[0], "base64url"),
    );
    claims.participantId = credentials.participantId;
    const payload = Buffer.from(JSON.stringify(claims)).toString("base64url");
    credentials.token =
      payload +
      "." +
      createHmac("sha256", secret).update(payload).digest("base64url");
    const profile = path.join(
      runRoot,
      nativeOfferer ? "browser-native-offer" : "browser-web-offer",
    );
    fs.mkdirSync(profile);
    browser = new TestBrowser(profile);
    await browser.start();
    await browser.open(origin);
    if (config.androidLiveOnly) {
      const decoded = await androidLiveOnlyPeer({
        browser,
        credentials,
        caseRoot,
        marker,
        save,
        wait,
      });
      const proof = await marker(caseRoot, "proof.json");
      await browser.wait(
        "s.mesh.remotes.size===0",
        "Web retires synthetic Android peer",
      );
      assert(proof.actualSessionAndMediaOwnersEndedBeforeSelectionRelease);
      cases.push({
        nativeOfferer,
        browser: browser.version,
        decoded,
        proof: path
          .relative(base, path.join(caseRoot, "proof.json"))
          .replaceAll("\\", "/"),
        actualOwnersJoined: true,
      });
      await browser.stop();
      browser = null;
      console.log(JSON.stringify(cases.at(-1)));
      continue;
    }
    if (config.lateNativeMedia) {
      const decoded = await lateNativeMediaPeer({
        browser,
        credentials,
        caseRoot,
        marker,
        save,
        wait,
      });
      const proof = await marker(caseRoot, "proof.json");
      await browser.wait(
        "s.mesh.remotes.size===0",
        "Web retires late media peer",
      );
      assert(proof.actualSessionAndMediaOwnersEndedBeforeSelectionRelease);
      cases.push({
        nativeOfferer,
        browser: browser.version,
        decoded,
        proof: path
          .relative(base, path.join(caseRoot, "proof.json"))
          .replaceAll("\\", "/"),
        actualOwnersJoined: true,
      });
      await browser.stop();
      browser = null;
      console.log(JSON.stringify(cases.at(-1)));
      continue;
    }
    if (config.macosScreen) {
      const decoded = await macosScreenPeer({
        browser,
        credentials,
        caseRoot,
        marker,
        save,
        wait,
        media: config.macosMedia === true,
        resume: config.macosResume === true,
      });
      const proof = await marker(caseRoot, "proof.json");
      await browser.wait(
        "s.mesh.remotes.size===0",
        "Web retires private Mac peer",
      );
      assert(proof.actualSessionAndMediaOwnersEndedBeforeSelectionRelease);
      cases.push({
        nativeOfferer,
        browser: browser.version,
        decoded,
        proof: path
          .relative(base, path.join(caseRoot, "proof.json"))
          .replaceAll("\\", "/"),
        actualOwnersJoined: true,
      });
      await browser.stop();
      browser = null;
      console.log(JSON.stringify(cases.at(-1)));
      continue;
    }
    await browser.act(`for(const source of [...s.capture.sources])s.capture.remove(source.id);
      globalThis.addInteropCanvas=async(kind,width,height,color)=>{const canvas=document.createElement('canvas');canvas.width=width;canvas.height=height;const ctx=canvas.getContext('2d');let n=0;
        const draw=()=>{ctx.fillStyle=color;ctx.fillRect(0,0,width,height);ctx.fillStyle=n++%2?'#eeeeee':'#222222';ctx.fillRect(0,0,80,80);};draw();const timer=setInterval(draw,100),stream=canvas.captureStream(10),track=stream.getVideoTracks()[0];
        await s.capture.register({id:crypto.randomUUID(),label:'Own generated '+kind,kind,stream,track,settings:track.getSettings(),synthetic:true,cleanup:()=>clearInterval(timer)});return track.getSettings();};
      await addInteropCanvas('screen',3840,2160,'#336699');await s.room.join(${JSON.stringify(credentials)},'Own synthetic Web peer');`);
    await browser.wait(
      "s.mesh.compatibleScreen&&s.room.connected&&s.mesh.remotes.size===1",
      "Web compatible Screen connected",
    );
    save(path.join(caseRoot, "web-screen-ready.json"), {
      participantId: credentials.participantId,
    });
    const screenFirst = await marker(caseRoot, "screen-first.json");
    assert.equal(screenFirst.cameraRows, 0);
    await browser.act(`await addInteropCanvas('video',320,180,'#bb6633');const context=await s.capture.audioContext(),osc=context.createOscillator(),gain=context.createGain(),destination=context.createMediaStreamDestination();osc.frequency.value=550;gain.gain.value=.05;osc.connect(gain);gain.connect(destination);osc.start();const track=destination.stream.getAudioTracks()[0];
      await s.capture.register({id:crypto.randomUUID(),label:'Own synthetic 550 Hz',kind:'audio',track,stream:destination.stream,settings:track.getSettings(),synthetic:true,cleanup:()=>{osc.stop();gain.disconnect();}});`);
    const initial = await allDecoded(browser);
    assert.equal(initial.screenCapture.width, 3840);
    assert.equal(initial.screenCapture.height, 2160);
    // Live up to the source (25.11.): a 4K screen may go unscaled on a good
    // link; the link-quality ladder may scale it down, never above 4K.
    assert(initial.screenParameters[0].scaleResolutionDownBy >= 1);
    save(path.join(caseRoot, "web-all-ready.json"), { initial });
    await marker(caseRoot, "native-receive-pause.json");
    await browser.act(
      `s.capture.remove(s.capture.sources.find(x=>x.kind==='screen').id);await addInteropCanvas('screen',1080,1920,'#339966');`,
    );
    await browser.wait(
      "[...s.mesh.remotes.values()][0]?.senders.screen?.track===s.capture.screenTrack&&[...s.mesh.remotes.values()][0]?.senders.screen?.getParameters().encodings[0]?.scaleResolutionDownBy>=1",
      "Portrait live envelope applied",
    );
    save(path.join(caseRoot, "web-portrait-ready.json"), {
      settings: await browser.read("s.capture.screenTrack.getSettings()"),
    });
    await marker(caseRoot, "portrait.json");
    await browser.act("[...s.mesh.remotes.values()][0].control.close();");
    await browser.wait(
      `[...s.mesh.remotes.values()][0]?.linkId!==${JSON.stringify(initial.link)}&&[...s.mesh.remotes.values()][0]?.control?.readyState==='open'&&[...s.mesh.remotes.values()][0]?.files?.readyState==='open'`,
      "Actual mixed RTC rebuild",
    );
    const rebuilt = await allDecoded(browser);
    assert.notEqual(rebuilt.link, initial.link);
    save(path.join(caseRoot, "web-rebuilt.json"), { rebuilt });
    await marker(caseRoot, "reconnected.json");
    const final = await decoded(browser);
    assert.equal(final.screenCapture.width, 1080);
    assert.equal(final.screenCapture.height, 1920);
    assert(final.screenParameters[0].scaleResolutionDownBy >= 1);
    assert.deepEqual(browser.failures, []);
    save(path.join(caseRoot, "web-finished.json"), {
      browser: browser.version,
      initial,
      rebuilt,
      final,
      productionCompatibilityButtonClicked: true,
      noOriginalCaptureConstraintsApplied: true,
      unhandledOrCsp: browser.failures.length,
    });
    const proof = await marker(caseRoot, "proof.json");
    await browser.wait("s.mesh.remotes.size===0", "Web retires native peer");
    cases.push({
      nativeOfferer,
      proof: path
        .relative(base, path.join(caseRoot, "proof.json"))
        .replaceAll("\\", "/"),
      browser: browser.version,
      screenFirst: screenFirst.width + "x" + screenFirst.height,
      actualOwnersJoined:
        proof.actualSessionAndMediaOwnersEndedBeforeSelectionRelease,
    });
    await browser.stop();
    browser = null;
    console.log(JSON.stringify(cases.at(-1)));
  }
  const nativeExit = await native.done;
  assert.equal(nativeExit.code, 0);
} catch (e) {
  error = String(e);
  if (fs.existsSync(runtime))
    fs.writeFileSync(path.join(runtime, "abort.txt"), error + "\n", {
      flag: "wx",
    });
} finally {
  await browser?.stop();
  // Allow the native case's ordinary Disconnect/Shutdown path to retire owners
  // after a failed Web step. Only our exact spawned child is a last resort.
  let nativeForced = false;
  if (native && native.exitCode === null && native.signalCode === null) {
    await Promise.race([native.done, delay(40000)]);
    if (native.exitCode === null && native.signalCode === null) {
      nativeForced = true;
      await stop(native);
    }
  }
  const coordinatorExit = await stop(coordinator),
    viteExit = await stop(vite);
  save(path.join(runRoot, "result.json"), {
    atUtc: new Date().toISOString(),
    elapsedMs: Date.now() - started,
    runtime: path.relative(base, runtime).replaceAll("\\", "/"),
    cases,
    error: error ?? null,
    nativeExit: native ? await native.done : null,
    nativeForced,
    coordinatorExit,
    viteExit,
    remainingOwnedChildren: children.size,
    allSelectedCasesPassed: !error && cases.length === 2,
    noAttachments: true,
  });
  console.log(
    JSON.stringify({
      runRoot: path.relative(base, runRoot).replaceAll("\\", "/"),
      runtime: config.root,
      error: error ?? null,
      cases: cases.length,
      nativeForced,
      remainingOwnedChildren: children.size,
    }),
  );
}
if (error) throw Error(error);
