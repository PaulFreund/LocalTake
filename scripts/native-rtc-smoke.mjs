// Mixed transport probe: current Vue LiveMesh + Rust WebRTC, owned loopback
// coordinator, browser fake audio/camera and a generated canvas screen. No real
// capture, original recording, file receipt, public STUN/TURN or user profile.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, createHmac, randomBytes, randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdir, mkdtemp, readFile } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { WebSocket as SignalSocket } from "ws";
import { TestBrowser } from "./browser-test-driver.mjs";

const root = await mkdtemp(join(tmpdir(), "localtake-native-rtc-"));
const children = new Set();
const suffix = process.platform === "win32" ? ".exe" : "";
const cases = [];
let browser, socket, probe;
function launch(file, args, env = process.env, input = false) {
  const child = spawn(file, args, {
    env,
    windowsHide: true,
    stdio: [input ? "pipe" : "ignore", input ? "pipe" : "ignore", "pipe"],
  });
  children.add(child);
  child.on("exit", () => children.delete(child));
  child.errors = "";
  child.stderr.on(
    "data",
    (b) => (child.errors = (child.errors + b).slice(-2000)),
  );
  child.on("error", () => {});
  return child;
}
async function stop(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const exited = once(child, "exit");
  child.kill();
  await exited;
}
async function port() {
  const server = createServer();
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  const n = server.address().port;
  await new Promise((resolve) => server.close(resolve));
  return n;
}
async function wait(predicate, label, timeout = 45000) {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    if (await predicate()) return;
    await delay(100);
  }
  throw new Error(label);
}
async function ready(url, child) {
  await wait(async () => {
    assert.equal(child.exitCode, null, "Owned fixture service exited");
    try {
      return (await fetch(url, { signal: AbortSignal.timeout(1000) })).ok;
    } catch {
      return false;
    }
  }, "Owned fixture readiness deadline");
}
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
function binary(index) {
  const bytes = Buffer.alloc(16384, index);
  bytes.writeUInt32BE(index, 0);
  return bytes;
}
function topology(direction, message) {
  const candidate = message.candidate?.candidate;
  if (candidate) {
    const parts = candidate.split(/\s+/);
    console.log(
      JSON.stringify({
        direction,
        candidate: parts[7],
        protocol: parts[2],
        addressKind: parts[4]?.endsWith(".local")
          ? "mdns"
          : parts[4]?.startsWith("127.")
            ? "loopback"
            : "other",
        mid: message.candidate.sdpMid,
        ufrag: !!message.candidate.usernameFragment,
      }),
    );
  } else if (message.description)
    console.log(
      JSON.stringify({
        direction,
        description: message.description.type,
        slots: message.description.sdp
          .split(/\r?\n/)
          .filter((l) => l.startsWith("m="))
          .map((l) => l.split(" ")[0]),
      }),
    );
}

class Probe {
  constructor(offerer, codec, signal) {
    this.child = launch(
      resolve(`target/debug/examples/rtc_probe${suffix}`),
      [],
      process.env,
      true,
    );
    this.child.stdin.on("error", () => {});
    this.latest = null;
    this.open = new Set();
    this.echoes = [];
    this.closed = false;
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      const message = JSON.parse(line);
      if (message.event === "signal") signal(message);
      else if (message.event === "media") {
        this.latest = message.slots;
        if (!this.firstMedia && message.slots.some(Boolean)) {
          this.firstMedia = true;
          console.log(JSON.stringify({ firstNativeMedia: message.slots }));
        }
      } else if (message.event === "channel") this.open.add(message.label);
      else if (message.event === "echo") this.echoes.push(message);
      else if (message.event === "error") this.failure = message.reason;
      else if (message.event === "state")
        console.log("Rust transport: " + message.state);
      else if (message.event === "closed")
        this.closed = message.workers === 0 && message.driverClosed === true;
    });
    this.send({ type: "init", offerer, codec });
  }
  send(command) {
    this.child.stdin.write(JSON.stringify(command) + "\n");
  }
  healthy() {
    assert.equal(
      this.child.exitCode,
      null,
      "Rust probe exited: " + (this.failure || this.child.errors),
    );
  }
  async close() {
    const exited = once(this.child, "exit");
    this.send({ type: "close" });
    const [code] = await Promise.race([
      exited,
      delay(10000).then(() => {
        throw new Error("Rust close deadline");
      }),
    ]);
    assert.equal(code, 0, "Rust probe shutdown: " + this.child.errors);
    assert(this.closed, "Owned workers were joined");
  }
}

async function decoded() {
  return browser.act(`const remote=[...s.mesh.remotes.values()][0];if(!remote)return [];
    const report=await remote.pc.getStats();return [...report.values()].filter(x=>x.type==='inbound-rtp').map(x=>({kind:x.kind,mid:x.mid,bytes:x.bytesReceived,frames:x.framesDecoded,samples:x.totalSamplesReceived,energy:x.totalAudioEnergy,codec:report.get(x.codecId)?.mimeType}));`);
}
async function checkMedia(codec) {
  let last;
  await wait(async () => {
    probe.healthy();
    const slots = probe.latest;
    const stats = await decoded();
    last = { receivedByRust: slots, decodedByWeb: stats };
    return (
      slots?.every((x) => x?.packets > 20) &&
      stats.filter((x) => x.kind === "video" && x.frames > 5).length === 2 &&
      stats.some((x) => x.kind === "audio" && x.samples > 4800 && x.energy > 0)
    );
  }, "Three media slots must arrive in Rust and decode after Rust reflection").catch(
    (error) => {
      console.log(JSON.stringify({ failedMedia: last }));
      throw error;
    },
  );
  const stats = await decoded();
  assert.equal(stats.filter((x) => x.kind === "video").length, 2);
  assert(
    stats
      .filter((x) => x.kind === "video")
      .every((x) => x.codec.toLowerCase() === `video/${codec.toLowerCase()}`),
  );
  assert.equal(probe.latest[0].clockRate, 48000);
  assert.equal(probe.latest[1].clockRate, 90000);
  assert.equal(probe.latest[2].clockRate, 90000);
  const dimensions = await browser.read(
    "rtcSinks.map(v=>({width:v.videoWidth,height:v.videoHeight}))",
  );
  assert(
    Math.abs(dimensions[0].width / dimensions[0].height - 16 / 9) < 0.05,
    "Camera remains in the camera slot",
  );
  assert(
    Math.abs(dimensions[1].width / dimensions[1].height - 1.6) < 0.02,
    "Generated screen remains in the screen slot",
  );
  assert.deepEqual(await browser.read("rtcSinkErrors"), []);
  return { receivedByRust: probe.latest, decodedByWeb: stats, dimensions };
}
async function checkChannels() {
  await wait(() => {
    probe.healthy();
    return probe.open.size === 2;
  }, "Both native reliable channels open");
  await browser.wait(
    "[...s.mesh.remotes.values()].every(r=>r.control?.readyState==='open'&&r.files?.readyState==='open')",
    "Both Web channels open",
  );
  await browser.act(`globalThis.rtcReceived={control:[],files:[]};
    const remote=[...s.mesh.remotes.values()][0];
    remote.control.addEventListener('message',e=>rtcReceived.control.push(e.data));
    remote.files.addEventListener('message',async e=>{const index=rtcReceived.files.length;rtcReceived.files.push(null);const h=await crypto.subtle.digest('SHA-256',e.data);rtcReceived.files[index]=[...new Uint8Array(h)].map(b=>b.toString(16).padStart(2,'0')).join('');});`);
  const webText = JSON.stringify({
    type: "cancel",
    id: randomUUID(),
    reason: "synthetic web transport probe",
  });
  const nativeText = JSON.stringify({
    type: "cancel",
    id: randomUUID(),
    reason: "synthetic native transport probe",
  });
  await browser.act(`const r=[...s.mesh.remotes.values()][0];r.control.send(${JSON.stringify(webText)});
    for(let i=0;i<32;i++){const b=new Uint8Array(16384).fill(i);new DataView(b.buffer).setUint32(0,i);r.files.send(b);}`);
  probe.send({ type: "send", label: "localtake-control", text: nativeText });
  for (let i = 32; i < 64; i++)
    probe.send({
      type: "send",
      label: "localtake-files",
      data: binary(i).toString("base64"),
    });
  await browser.wait(
    "rtcReceived.control.length===2&&rtcReceived.files.length===64&&rtcReceived.files.every(Boolean)",
    "All ordered control and binary messages survive both directions",
  );
  const received = await browser.read("rtcReceived");
  assert.deepEqual(new Set(received.control), new Set([webText, nativeText]));
  // Each reliable sender preserves order; the two directions may interleave.
  const hashIndex = new Map(
    Array.from({ length: 64 }, (_, i) => [digest(binary(i)), i]),
  );
  const indices = received.files.map((h) => hashIndex.get(h));
  assert(indices.every((i) => i !== undefined));
  assert.deepEqual(
    indices.filter((i) => i < 32),
    Array.from({ length: 32 }, (_, i) => i),
  );
  assert.deepEqual(
    indices.filter((i) => i >= 32),
    Array.from({ length: 32 }, (_, i) => i + 32),
  );
  await wait(
    () => probe.echoes.length === 33,
    "Rust consumed every Web message",
  );
  assert.deepEqual(
    probe.echoes
      .filter((e) => e.label === "localtake-files")
      .map((e) => e.sha256),
    Array.from({ length: 32 }, (_, i) => digest(binary(i))),
  );
  return {
    textMessages: 2,
    binaryMessages: 64,
    chunkBytes: 16384,
    bytesReceivedByWeb: 1048576,
    orderedAndSha256Verified: true,
  };
}

try {
  const serverPort = await port(),
    clientPort = await port();
  const origin = `http://127.0.0.1:${clientPort}`;
  const env = {
    ...process.env,
    HOST: "127.0.0.1",
    PORT: String(serverPort),
    NODE_ENV: "development",
    PUBLIC_ORIGIN: origin,
    ROOM_SIGNING_SECRET: randomBytes(32).toString("hex"),
    TURN_ENABLED: "false",
    TURN_URLS: "",
    TURN_SHARED_SECRET: "",
    TELEMETRY_DIR: "",
    CLIENT_DIR: resolve("dist/client"),
  };
  const coordinator = launch(
    resolve(`target/debug/localtake-server${suffix}`),
    [],
    env,
  );
  await ready(`http://127.0.0.1:${serverPort}/healthz`, coordinator);
  const vite = launch(
    process.execPath,
    [
      "node_modules/vite/bin/vite.js",
      "--config",
      "apps/client/vite.config.ts",
      "--host",
      "127.0.0.1",
      "--port",
      String(clientPort),
      "--strictPort",
    ],
    env,
  );
  await ready(origin, vite);
  const codecs = process.env.LOCALTAKE_RTC_CODEC
    ? [process.env.LOCALTAKE_RTC_CODEC]
    : ["VP8", "H264"];
  const roles = process.env.LOCALTAKE_RTC_OFFERER
    ? [process.env.LOCALTAKE_RTC_OFFERER === "native"]
    : [true, false];
  assert(codecs.every((c) => ["VP8", "H264"].includes(c)));
  assert(
    !process.env.LOCALTAKE_RTC_OFFERER ||
      ["native", "web"].includes(process.env.LOCALTAKE_RTC_OFFERER),
  );
  for (const codec of codecs)
    for (const offerer of roles) {
      const profile = join(
        root,
        `${codec}-${offerer ? "native-offer" : "web-offer"}`,
      );
      await mkdir(profile);
      console.log(`Testing ${codec}, ${offerer ? "native" : "web"} offerer`);
      browser = new TestBrowser(profile);
      await browser.start();
      await browser.open(origin);
      await browser.act(`s.name='Synthetic Web Host';s.roomName='Synthetic Rust media';
      const add=RTCPeerConnection.prototype.addTransceiver;RTCPeerConnection.prototype.addTransceiver=function(kind,init){const t=add.call(this,kind,init);
      if(kind==='video'){const codecs=RTCRtpReceiver.getCapabilities('video').codecs.filter(c=>c.mimeType.toLowerCase()===${JSON.stringify(`video/${codec.toLowerCase()}`)});t.setCodecPreferences(codecs);}return t;};
      for(const source of s.capture.sources.filter(x=>x.kind==='audio'))s.capture.remove(source.id);
      const context=await s.capture.audioContext(),osc=context.createOscillator(),audio=context.createMediaStreamDestination();
      osc.frequency.value=660;osc.connect(audio);osc.start();const audioTrack=audio.stream.getAudioTracks()[0];
      await s.capture.register({id:crypto.randomUUID(),label:'Synthetic 660 Hz audio',kind:'audio',stream:audio.stream,track:audioTrack,settings:audioTrack.getSettings(),synthetic:true,cleanup:()=>osc.stop()});
      if(!s.capture.sources.some(x=>x.kind==='video'))await s.capture.addDefault('video','720');
      await s.createRoom();`);
      await browser.wait("s.room.connected", "Actual Web host creates room");
      await browser.act(`const canvas=document.createElement('canvas');canvas.width=320;canvas.height=200;const ctx=canvas.getContext('2d');let frame=0;
      const timer=setInterval(()=>{ctx.fillStyle=frame++%2?'#009966':'#CC4400';ctx.fillRect(0,0,320,200);},125);
      const stream=canvas.captureStream(8),track=stream.getVideoTracks()[0];
      await s.capture.register({id:crypto.randomUUID(),label:'Synthetic canvas screen',kind:'screen',stream,track,settings:track.getSettings(),synthetic:true,cleanup:()=>clearInterval(timer)});`);
      console.log("Web room created with three synthetic sources");
      const credentials = await browser.read("s.room.credentials");
      const response = await fetch(origin + "/api/rooms/join", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          name: "Synthetic Native Transport",
          inviteToken: credentials.inviteToken,
        }),
      });
      assert(response.ok, "Synthetic guest credential allocation");
      const native = await response.json();
      // Only this fixture's freshly spawned coordinator/key is used. Select a
      // deterministic synthetic v4 guest ID so UUID randomness cannot skip an
      // offer role. HTTP create/join/persistence are covered by control-smoke.
      native.participantId = offerer
        ? "00000000-0000-4000-8000-000000000001"
        : "ffffffff-ffff-4fff-bfff-ffffffffffff";
      assert.equal(native.participantId < credentials.participantId, offerer);
      const claims = JSON.parse(
        Buffer.from(native.token.split(".")[0], "base64url"),
      );
      claims.participantId = native.participantId;
      const payload = Buffer.from(JSON.stringify(claims)).toString("base64url");
      native.token =
        payload +
        "." +
        createHmac("sha256", env.ROOM_SIGNING_SECRET)
          .update(payload)
          .digest("base64url");
      let linkId = offerer ? randomUUID() : null,
        welcomed = false;
      const outbound = [];
      function sendSignal(message) {
        topology("native", message);
        const value = {
          type: "peer.signal",
          to: credentials.participantId,
          linkId,
          ...(message.description
            ? { description: message.description }
            : { candidate: message.candidate }),
        };
        if (welcomed && linkId) socket.send(JSON.stringify(value));
        else outbound.push(message);
      }
      probe = new Probe(offerer, codec, sendSignal);
      socket = new SignalSocket(`ws://127.0.0.1:${serverPort}/ws`, { origin });
      socket.on("error", () => {});
      socket.on("message", (raw) => {
        const message = JSON.parse(raw);
        if (message.type === "welcome") {
          welcomed = true;
          socket.send(
            JSON.stringify({
              type: "ready",
              ready: false,
              archiveReady: false,
              reason: "Synthetic transport probe, no original storage",
            }),
          );
          socket.send(
            JSON.stringify({
              type: "media",
              media: {
                micMuted: false,
                camMuted: false,
                sharing: true,
                livePaused: false,
              },
            }),
          );
          for (const pending of outbound.splice(0)) sendSignal(pending);
        } else if (
          message.type === "peer.signal" &&
          message.from === credentials.participantId
        ) {
          topology("web", message);
          if (!linkId && message.description?.type === "offer")
            linkId = message.linkId;
          if (message.linkId !== linkId) return;
          if (message.description || message.candidate)
            probe.send({
              type: "signal",
              description: message.description,
              candidate: message.candidate,
            });
        }
      });
      await once(socket, "open");
      console.log("Owned native signaling socket opened");
      socket.send(
        JSON.stringify({
          type: "auth",
          version: 1,
          token: native.token,
          name: "Synthetic Native Transport",
        }),
      );
      await wait(async () => {
        probe.healthy();
        return browser.read(
          "[...s.mesh.remotes.values()].some(r=>r.connection==='connected')",
        );
      }, "Mixed Web/Rust peer connection");
      console.log(
        JSON.stringify({
          webSenders: await browser.read(
            "[...s.mesh.remotes.values()][0].pc.getSenders().map(x=>({kind:x.track?.kind,enabled:x.track?.enabled,state:x.track?.readyState}))",
          ),
        }),
      );
      await browser.act(`const r=[...s.mesh.remotes.values()][0];globalThis.rtcSinkErrors=[];globalThis.rtcSinks=[];
        for(const stream of [r.stream,r.screen]){const video=document.createElement('video');rtcSinks.push(video);video.muted=true;video.autoplay=true;video.width=160;video.height=90;video.srcObject=stream;document.body.append(video);void video.play().catch(e=>rtcSinkErrors.push(e.name));}
        const audio=document.createElement('audio');audio.volume=0;audio.srcObject=new MediaStream(r.stream.getAudioTracks());document.body.append(audio);void audio.play().catch(e=>rtcSinkErrors.push(e.name));`);
      const media = await checkMedia(codec);
      const channels = await checkChannels();
      const failureCount = browser.failures.length;
      assert.deepEqual(browser.failures, []);
      await probe.close();
      probe = null;
      socket.close();
      await once(socket, "close");
      socket = null;
      await browser.wait(
        "s.mesh.remotes.size===0",
        "Web retires all native tracks/channels",
      );
      cases.push({
        browser: browser.version,
        codec,
        offerer: offerer ? "native" : "web",
        media,
        channels,
        unhandledOrCsp: failureCount,
        cleanShutdown: true,
      });
      console.log(JSON.stringify(cases.at(-1)));
      await browser.stop();
      browser = null;
    }
  const source = createHash("sha256");
  for (const file of [
    "packages/native-core/src/rtc.rs",
    "packages/native-core/examples/rtc_probe.rs",
    "scripts/native-rtc-smoke.mjs",
  ]) {
    source.update(file);
    source.update(await readFile(file));
  }
  console.log(
    JSON.stringify({
      sourceSha256: source.digest("hex"),
      cases: cases.length,
      scope:
        "Encoded RTP reflection and SCTP transport only; no native encoder/decoder/capture, original storage/ACK, TURN proof or full native app integration",
    }),
  );
} finally {
  socket?.terminate();
  await browser?.stop().catch(() => {});
  await Promise.allSettled([...children].map(stop));
  console.log("Disposable synthetic profiles retained: " + root);
}
