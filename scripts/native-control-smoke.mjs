// Actual native Rust core + current Vue client + owned coordinator. No real
// camera/microphone, media recording, production service or user profile.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createHash, createHmac, randomBytes, randomUUID } from "node:crypto";
import {
  cp,
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  realpath,
  rename,
  symlink,
  unlink,
  writeFile,
} from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import {
  basename,
  dirname,
  isAbsolute,
  join,
  relative,
  resolve,
} from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";

const root = await mkdtemp(join(tmpdir(), "localtake-native-control-"));
const locks = join(root, "locks");
const profile = join(root, "native");
const children = new Set();
const extension = process.platform === "win32" ? ".exe" : "";
const probeBinary = resolve(`target/debug/examples/room_probe${extension}`);
const serverBinary = resolve(`target/debug/localtake-server${extension}`);
const browser = new TestBrowser(join(root, "web"));
await mkdir(browser.profile);

function launch(file, args, env = process.env, input = false) {
  const child = spawn(file, args, {
    env,
    windowsHide: true,
    stdio: [input ? "pipe" : "ignore", input ? "pipe" : "ignore", "pipe"],
  });
  children.add(child);
  child.once("exit", () => children.delete(child));
  child.errors = "";
  child.stderr.on("data", (chunk) => {
    child.errors = (child.errors + chunk).slice(-2000);
  });
  child.on("error", () => {});
  child.stdin?.on("error", () => {});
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
  const number = server.address().port;
  await new Promise((resolve) => server.close(resolve));
  return number;
}
async function ready(url, child) {
  for (let attempt = 0; attempt < 150; attempt++) {
    assert.equal(child.exitCode, null, "Owned service exited before readiness");
    try {
      if ((await fetch(url, { signal: AbortSignal.timeout(1000) })).ok) return;
    } catch {}
    await delay(200);
  }
  throw new Error("Owned service readiness deadline exceeded");
}
class Native {
  constructor(directory = profile) {
    this.child = launch(probeBinary, [directory, locks], process.env, true);
    this.serial = 0;
    this.latest = null;
    createInterface({ input: this.child.stdout }).on("line", (line) => {
      this.latest = JSON.parse(line);
      this.serial++;
      assert(
        !("inviteLink" in this.latest),
        "Capability URL must not enter diagnostics",
      );
    });
  }
  send(command) {
    const serial = this.serial;
    this.child.stdin.write(JSON.stringify(command) + "\n");
    return serial;
  }
  async wait(predicate, label, after = -1) {
    const until = Date.now() + 45_000;
    while (Date.now() < until) {
      if (this.serial > after && this.latest && predicate(this.latest))
        return this.latest;
      if (this.child.exitCode !== null)
        throw new Error(
          `${label}: native process exited (${this.child.exitCode}): ${this.child.errors}`,
        );
      await delay(100);
    }
    throw new Error(
      `${label}: ${JSON.stringify(this.latest && { connected: this.latest.connected, busy: this.latest.busy, status: this.latest.status, error: this.latest.error })}`,
    );
  }
  async close() {
    const exited = once(this.child, "exit");
    this.child.stdin.end();
    const [code] = await Promise.race([
      exited,
      delay(20_000, undefined, { ref: false }).then(() => {
        throw new Error("Native graceful shutdown deadline exceeded");
      }),
    ]);
    assert.equal(
      code,
      0,
      "Native session/driver shutdown must finish normally",
    );
  }
}
async function saved(directory, key) {
  const path = join(directory, "rooms", key + ".json");
  const bytes = await readFile(path);
  return {
    value: JSON.parse(bytes),
    hash: createHash("sha256").update(bytes).digest("hex"),
  };
}
function invite(saved) {
  const url = new URL(saved.endpoint);
  url.hash = new URLSearchParams({
    room: saved.credentials.roomId,
    invite: saved.credentials.inviteToken,
  }).toString();
  return url.toString();
}
async function direct(native, peerId, label) {
  const current = await native.wait(
    (s) =>
      s.links?.length === 1 && s.links[0].controlOpen && s.links[0].filesOpen,
    label + ": native RTC channels",
  );
  await browser.wait(
    `(()=>{const r=s.mesh.remotes.get(${JSON.stringify(peerId)});return r?.connection==='connected'&&r.control?.readyState==='open'&&r.files?.readyState==='open'})()`,
    label + ": actual Vue RTC channels",
  );
  const web = await browser.read(
    `(()=>{const r=s.mesh.remotes.get(${JSON.stringify(peerId)});return {linkId:r.linkId,connectionId:r.peer.connectionId,directions:r.pc.getTransceivers().map(t=>t.currentDirection)}})()`,
  );
  assert.equal(web.linkId, current.links[0].linkId);
  assert.equal(
    web.connectionId,
    current.participants.find((p) => p.id === peerId).connectionId,
  );
  assert.equal(
    current.links[0].connectionId,
    current.participants.find((p) => p.id !== peerId).connectionId,
  );
  assert.deepEqual(web.directions, ["inactive", "inactive", "inactive"]);
  return current.links[0].linkId;
}
async function declinedOffer(peerId, recordingFields = {}) {
  const id = randomUUID();
  const offer = {
    type: "offer",
    id,
    count: 1,
    total: 1,
    complete: false,
    recording: {
      formatVersion: 1,
      recordingId: randomUUID(),
      participantId: randomUUID(),
      participantName: "Synthetic",
      createdAt: new Date().toISOString(),
      appVersion: "test",
      trackIds: [randomUUID()],
      ...recordingFields,
    },
  };
  await browser.act(`globalThis.nativeReceipts=[];const dc=s.mesh.remotes.get(${JSON.stringify(peerId)}).control;
    dc.addEventListener('message',e=>{const m=JSON.parse(e.data);if(m.id===${JSON.stringify(id)})nativeReceipts.push(m)});
    dc.send(${JSON.stringify(JSON.stringify(offer))});`);
  await browser.wait(
    "nativeReceipts.length>0",
    "unsupported original offer receives an explicit refusal",
  );
  const receipts = await browser.read("nativeReceipts");
  assert.deepEqual(
    receipts.map((m) => m.type),
    ["cancel"],
  );
  assert(receipts[0].reason.length > 0);
}
const archiveDirectory = join(root, "archive");
let originalProof;
async function nativeSource(roomId, participantId) {
  const child = launch(
    resolve(`target/debug/examples/archive_probe${extension}`),
    [archiveDirectory],
    process.env,
    true,
  );
  const events = [];
  createInterface({ input: child.stdout }).on("line", (line) =>
    events.push(JSON.parse(line)),
  );
  async function wait(event, after = 0) {
    const until = Date.now() + 45000;
    while (Date.now() < until) {
      const item = events.slice(after).find((e) => e.event === event);
      if (item) return item;
      if (child.exitCode !== null) throw Error(child.errors);
      await delay(10);
    }
    throw Error("source fixture event deadline: " + event);
  }
  async function request(command, event) {
    const after = events.length;
    child.stdin.write(JSON.stringify(command) + "\n");
    return wait(event, after);
  }
  await wait("ready");
  const now = new Date().toISOString(),
    trackId = randomUUID();
  const recording = {
    formatVersion: 1,
    recordingId: randomUUID(),
    participantId,
    participantName: "Synthetic native source",
    createdAt: now,
    appVersion: "native-room-send",
    trackIds: [trackId],
    roomId,
    purpose: "recording",
  };
  const track = {
    formatVersion: 1,
    trackId,
    epochId: randomUUID(),
    label: "Synthetic native PCM",
    kind: "audio",
    codec: "pcm-f32",
    sampleRate: 48000,
    channels: 2,
    localStartMs: 0,
    clock: {
      id: randomUUID(),
      epoch: "synthetic-native-source",
      localMs: 0,
      offsetMs: 0,
      drift: 1,
      uncertaintyMs: 0.1,
      samples: 8,
    },
    settings: { synthetic: true },
  };
  await request({ type: "init", recording, tracks: [track] }, "initialized");
  const segments = [];
  for (const [sequence, sampleStart, frames] of [
    [0, 0, 48000],
    [1, 48000, 24000],
  ]) {
    await request(
      { type: "audio.begin", trackId, sequence, sampleStart },
      "audio.begin",
    );
    const bytes = Buffer.alloc(frames * 8);
    for (let i = 0; i < frames; i++)
      for (let c = 0; c < 2; c++)
        bytes.writeFloatLE(
          0.125 *
            Math.sin(
              (2 * Math.PI * (c ? 880 : 660) * (sampleStart + i)) / 48000,
            ),
          i * 8 + c * 4,
        );
    for (let offset = 0; offset < bytes.length; offset += 16384)
      await request(
        {
          type: "audio.data",
          data: bytes.subarray(offset, offset + 16384).toString("base64"),
        },
        "audio.data",
      );
    segments.push(
      (await request({ type: "audio.finish" }, "committed")).segment,
    );
  }
  const result = await request(
    {
      type: "finish",
      completion: {
        formatVersion: 1,
        recordingId: recording.recordingId,
        participantId,
        finishedAt: now,
        sources: [
          {
            trackId,
            label: track.label,
            kind: "audio",
            state: "saved",
            savedSeconds: 1.5,
            capturedSeconds: 1.5,
            bytes: segments.reduce((n, s) => n + s.byteLength, 0),
            segments: 2,
          },
        ],
        timing: { startMs: 0, stopMs: 1500 },
      },
    },
    "finished",
  );
  assert.equal(result.report.complete, true);
  const exited = once(child, "exit");
  await request({ type: "close" }, "closed");
  assert.equal((await exited)[0], 0);
  return { recording, segments };
}
async function receiveNativeSource(source) {
  await browser.act(`
    const {LocalStore}=await import('/src/storage/store.ts');const {AutomaticSync}=await import('/src/transfer/sync.ts');
    const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('native-source-target',{create:true});
    const store=new LocalStore(root),self=s.room.credentials.participantId,roomId=s.room.credentials.roomId;
    const state=globalThis.nativeSendWire={store,pause:true,firstMediaStored:false,heldGet:false,offers:[],outgoing:[]};
    const attach=channel=>{
      if(channel.label!=='localtake-control')return;
      channel.addEventListener('message',e=>{const m=JSON.parse(e.data);if(m.type==='offer')state.offers.push(m.id)});
      const send=channel.send.bind(channel);
      channel.send=data=>{const m=JSON.parse(data),transfer=s.transfer.transfers.get(m.id);
        if(m.type==='get'&&state.pause&&state.firstMediaStored){state.heldGet=true;return;}
        send(data);state.outgoing.push(m);
        if(m.type==='stored'&&transfer?.files[m.index]?.path.endsWith('.segment.json'))state.firstMediaStored=true;
      };
    };
    s.mesh.addEventListener('channel',e=>attach(e.detail.channel));
    for(const remote of s.mesh.remotes.values())if(remote.control)attach(remote.control);
    const sync=new AutomaticSync(s.transfer,()=>({roomId,selfId:self,destinationId:self,store,library:[],canWork:true,destinationReady:true}));
    state.sync=sync;state.timer=setInterval(()=>void sync.tick(),250);
    s.room.send({type:'ready',ready:false,archiveReady:true,reason:'Synthetic test archive'});
  `);
}
async function sourceReceipt(source) {
  const directory = join(
    archiveDirectory,
    "local",
    source.recording.recordingId,
    source.recording.participantId,
    "metadata",
    "transfers",
  );
  try {
    return (await readdir(directory)).map((name) => join(directory, name));
  } catch (error) {
    if (error.code === "ENOENT") return [];
    throw error;
  }
}
async function beginOriginalTransfer(hostId) {
  // The actual Vue room/mesh and TransferManager carry every wire message.
  // Only the PCM source and AutomaticSync context are supplied by the fixture;
  // no protocol/byte forwarding through Node or the probe's stdin exists.
  originalProof = await browser.act(`
    const {LocalStore}=await import('/src/storage/store.ts');
    const {encodeWav}=await import('/src/recorder/wav.ts');
    const {AutomaticSync}=await import('/src/transfer/sync.ts');
    const storage=await(await navigator.storage.getDirectory()).getDirectoryHandle('synthetic-native-room-originals',{create:true});
    const store=new LocalStore(storage), self=s.room.credentials.participantId, roomId=s.room.credentials.roomId;
    const recording={formatVersion:1,recordingId:crypto.randomUUID(),participantId:self,participantName:'Synthetic Web source',createdAt:new Date().toISOString(),appVersion:'native-room-smoke',trackIds:[crypto.randomUUID()],roomId,purpose:'recording'};
    const track={formatVersion:1,trackId:recording.trackIds[0],epochId:crypto.randomUUID(),label:'Synthetic PCM',kind:'audio',codec:'pcm-f32',sampleRate:48000,channels:1,localStartMs:0,clock:{id:crypto.randomUUID(),epoch:'synthetic-room-clock',localMs:0,offsetMs:0,drift:1,uncertaintyMs:0.1,samples:8},settings:{synthetic:true}};
    await store.initialize(recording);await store.initializeTrack(recording,track);
    const segments=[];
    for(const [sequence,start,count] of [[0,0,96000],[1,96000,48000]]){
      const pcm=Float32Array.from({length:count},(_,i)=>0.125*Math.sin(2*Math.PI*660*(start+i)/48000));
      const bytes=encodeWav(pcm,48000,1),mediaStartUs=start/48000*1e6;
      segments.push(await store.commit(recording,track,{sequence,fileName:String(sequence).padStart(6,'0')+'_'+String(mediaStartUs).padStart(12,'0')+'us.wav',mediaStartUs,mediaDurationUs:count/48000*1e6,sampleStart:start,sampleCount:count},bytes));
    }
    await store.finish(recording,{formatVersion:1,recordingId:recording.recordingId,participantId:self,finishedAt:new Date().toISOString(),sources:[{trackId:track.trackId,label:track.label,kind:'audio',state:'saved',savedSeconds:3,capturedSeconds:3,bytes:segments.reduce((n,x)=>n+x.byteLength,0),segments:2}],timing:{startMs:0,stopMs:3000}});
    const inventory=await store.scan(recording.recordingId,self);
    if(!inventory.complete)throw Error(JSON.stringify(inventory.issues));
    s.transfer.canTransfer=()=>!(globalThis.originalWire?.pause&&globalThis.originalWire.firstMediaStored);
    const sync=new AutomaticSync(s.transfer,()=>({roomId,selfId:self,destinationId:${JSON.stringify(hostId)},store,library:[inventory],canWork:true,destinationReady:Boolean(s.room.connected&&s.mesh.remotes.get(${JSON.stringify(hostId)})?.peer.archiveReady&&s.mesh.remotes.get(${JSON.stringify(hostId)})?.files?.readyState==='open')}));
    const wire=globalThis.originalWire={store,recording,inventory,sync,receipts:[],pause:true,heldGet:false,firstMediaStored:false};
    const attach=channel=>channel.addEventListener('message',event=>{
      const message=JSON.parse(event.data),transfer=s.transfer.transfers.get(message.id);
      if(message.type==='get'&&wire.pause&&wire.firstMediaStored)wire.heldGet=true;
      if(message.type==='stored'&&transfer?.files[message.index]?.path.endsWith('.wav'))wire.firstMediaStored=true;
      wire.receipts.push(message);
    },{capture:true});
    attach(s.mesh.remotes.get(${JSON.stringify(hostId)}).control);
    s.mesh.addEventListener('channel',event=>{if(event.detail.channel.label==='localtake-control')attach(event.detail.channel)});
    await sync.refresh();await sync.tick();
    wire.timer=setInterval(()=>void sync.tick(),250);
    return {recording,segments,complete:inventory.complete};
  `);
  await browser.wait(
    "originalWire.heldGet",
    "actual RTC pauses after one durable media receipt",
  );
  assert.equal(
    await browser.read("originalWire.receipts.some(m=>m.type==='complete')"),
    false,
  );
  assert.equal(
    await browser.act(
      "return (await originalWire.store.scan(originalWire.recording.recordingId,originalWire.recording.participantId)).segments.length;",
    ),
    2,
  );
}
async function finishOriginalTransfer() {
  await browser.act("originalWire.pause=false;");
  await browser.wait(
    "originalWire.sync.items.length===1&&originalWire.sync.items[0].state==='done'",
    "actual Web AutomaticSync completes after native process restart",
    60000,
  );
  const proof = await browser.act(`
    clearInterval(originalWire.timer);
    let remaining=0;try{remaining=(await originalWire.store.scan(originalWire.recording.recordingId,originalWire.recording.participantId)).segments.length;}catch(error){if(error.name!=='NotFoundError')throw error;}
    const completed=[...s.transfer.transfers.values()].find(t=>t.recording.recordingId===originalWire.recording.recordingId&&t.state==='done');
    const messages=originalWire.receipts.filter(m=>m.id===completed?.id);
    return {remaining,files:completed?.count,get:messages.filter(m=>m.type==='get').map(m=>m.index),stored:messages.filter(m=>m.type==='stored').map(m=>m.index),complete:messages.filter(m=>m.type==='complete').length,receipt:await originalWire.store.transferReceipt(originalWire.inventory,completed.peerId,originalWire.sync.items[0].fingerprint)};
  `);
  assert.equal(
    proof.remaining,
    0,
    "Web originals retire only after final durable ACK",
  );
  assert.equal(proof.complete, 1);
  assert(proof.receipt, "Web destination receipt is durable");
  assert.equal(proof.stored.length, proof.files);
  assert(
    proof.get.length > 0 && proof.get.length < proof.files,
    "Resume must reuse verified files without content resend: " +
      JSON.stringify(proof),
  );
  for (const segment of originalProof.segments) {
    const file = join(
      archiveDirectory,
      "local",
      segment.recordingId,
      segment.participantId,
      "tracks",
      segment.trackId,
      segment.epochId,
      segment.fileName,
    );
    assert.equal(
      createHash("sha256")
        .update(await readFile(file))
        .digest("hex"),
      segment.sha256,
    );
  }
  const receiptsDirectory = join(
    archiveDirectory,
    "local",
    originalProof.recording.recordingId,
    originalProof.recording.participantId,
    "metadata",
    "received",
  );
  const savedReceipts = await readdir(receiptsDirectory);
  assert.equal(savedReceipts.length, 1);
  const savedReceipt = JSON.parse(
    await readFile(join(receiptsDirectory, savedReceipts[0]), "utf8"),
  );
  assert.equal(
    savedReceipt.complete,
    true,
    "Native fresh scan validates actual Web completion",
  );
  assert.equal(
    savedReceipt.destinationId,
    await browser.read("s.room.state.archiveDestinationId"),
  );
  return proof;
}
const cases = [];
try {
  const serverPort = await port(),
    clientPort = await port();
  const origin = `http://127.0.0.1:${clientPort}`;
  const environment = {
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
  let coordinator = launch(serverBinary, [], environment);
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
    environment,
  );
  await ready(origin, vite);
  let native = new Native();
  native.send({
    type: "create",
    server: origin,
    name: "Native Host",
    roomName: "Synthetic native control",
  });
  const created = await native.wait(
    (s) => s.connected && s.clock?.synchronized,
    "native host creates room and measures coordinator time",
  );
  assert.equal(created.clock.epoch, created.serverEpoch);
  assert(created.clock.samples >= 3 && created.clock.uncertaintyMs <= 50);
  console.log(
    JSON.stringify({
      nativeClock: {
        stage: "created",
        samples: created.clock.samples,
        uncertaintyMs: created.clock.uncertaintyMs,
        rttMs: created.clock.rttMs,
      },
    }),
  );
  const hostId = created.participantId,
    roomId = created.active.room_id,
    key = created.active.key;
  const hostSaved = await saved(profile, key);
  assert.equal(hostSaved.value.credentials.participantId, hostId);
  await browser.start();
  await browser.open(invite(hostSaved.value));
  await browser.act("s.name='Web Guest';await s.joinRoom();");
  await browser.wait(
    "s.room.connected && s.room.state.peers.length===2",
    "web joins native host",
  );
  await native.wait(
    (s) => s.participants.length === 2,
    "native sees web guest",
  );
  assert.equal(
    await browser.read(
      `s.room.state.peers.find(p=>p.id===${JSON.stringify(hostId)}).role`,
    ),
    "host",
  );
  assert.deepEqual(
    await browser.read(
      `(()=>{const p=s.room.state.peers.find(p=>p.id===${JSON.stringify(hostId)});return {ready:p.ready,archiveReady:p.archiveReady,media:p.media}})()`,
    ),
    {
      ready: false,
      archiveReady: false,
      media: {
        micMuted: true,
        camMuted: true,
        sharing: false,
        livePaused: true,
      },
    },
  );
  const initialLink = await direct(native, hostId, "native host / Web guest");
  await declinedOffer(hostId);
  native.send({ type: "chat", text: "native to actual Vue client" });
  await browser.wait(
    "s.chat.some(c=>c.text==='native to actual Vue client')",
    "native chat reaches web",
  );
  await browser.act("s.room.send({type:'chat',text:'web to native core'});");
  await native.wait(
    (s) => s.chat.some((c) => c.text === "web to native core"),
    "web chat reaches native",
  );
  native.send({ type: "quality", quality: "720" });
  await browser.wait(
    "s.room.state.quality==='720'",
    "native host quality reaches web",
  );
  cases.push(
    "native host + actual Vue guest: own Rust signaling/authentication, both RTC channels, inactive media, declined original offer without a storage ACK; roles/chat/host quality",
  );

  await mkdir(archiveDirectory);
  const rejectedChoice = native.send({
    type: "archive",
    directory: archiveDirectory,
  });
  await native.wait(
    (s) => s.archive?.error.includes("Raum trennen"),
    "archive choice cannot replace storage during a live room",
    rejectedChoice,
  );
  assert.equal(native.latest.archive.available, false);
  native.send({ type: "disconnect" });
  await native.wait(
    (s) => !s.connected && !s.busy,
    "disconnect before explicit archive selection",
  );
  const selected = native.send({
    type: "archive",
    directory: archiveDirectory,
  });
  await native.wait(
    (s) => s.archive?.available && !s.busy,
    "ordinary local archive write/read check",
    selected,
  );
  native.send({ type: "resume", key });
  await native.wait(
    (s) => s.connected && s.participants.length === 2,
    "native archive host resumes identity",
  );
  await direct(native, hostId, "selected archive host");
  await browser.wait(
    `s.room.state.peers.some(p=>p.id===${JSON.stringify(hostId)}&&p.archiveReady&&!p.ready)`,
    "archive readiness is independent of unavailable capture",
  );
  const webSource = await browser.read("s.room.credentials.participantId");
  await declinedOffer(hostId, {
    roomId: randomUUID(),
    participantId: webSource,
  });
  await declinedOffer(hostId, { roomId, participantId: randomUUID() });
  await declinedOffer(hostId, {
    roomId,
    participantId: webSource,
    purpose: "check",
  });
  assert.deepEqual(
    await readdir(archiveDirectory),
    ["archive.lock"],
    "Rejected offers never publish recording files",
  );
  await beginOriginalTransfer(hostId);
  cases.push(
    "explicit ordinary-directory selection after disconnect; actual authenticated RTC receives Web-generated PCM/12-digit filenames; source retained before final ACK",
  );

  const duplicate = new Native();
  const [duplicateExit] = await once(duplicate.child, "exit");
  assert.notEqual(duplicateExit, 0, "same profile must be exclusive");
  const cloned = join(root, "cloned-profile");
  await mkdir(cloned);
  await cp(join(profile, "rooms"), join(cloned, "rooms"), { recursive: true });
  const clonedClient = new Native(cloned);
  clonedClient.send({ type: "resume", key });
  await clonedClient.wait(
    (s) => !s.busy && s.error.includes("Raumidentität"),
    "shared native identity lock",
  );
  assert.equal(native.latest.connected, true);
  assert.equal(
    await browser.read(
      `s.room.state.peers.filter(p=>p.id===${JSON.stringify(hostId)}&&p.connected).length`,
    ),
    1,
  );
  await stop(clonedClient.child);
  cases.push(
    "same-profile second process rejected; copied identity in another profile rejected without replacing live native peer",
  );

  await stop(native.child); // Windows terminates the exact owned process.
  await browser.wait(
    `!s.room.state.peers.find(p=>p.id===${JSON.stringify(hostId)})?.connected`,
    "web observes native process kill",
  );
  native = new Native();
  await native.wait(
    (s) =>
      s.savedRooms.length === 1 &&
      s.archive?.available &&
      s.archive.entries.length === 1,
    "saved room discovered after process kill",
  );
  native.send({ type: "resume", key });
  const resumed = await native.wait(
    (s) => s.connected && s.participants.length === 2,
    "native process resumes saved room",
  );
  assert.equal(resumed.participantId, hostId);
  assert.equal(resumed.active.room_id, roomId);
  assert.equal((await saved(profile, key)).hash, hostSaved.hash);
  assert.equal(new Set(resumed.participants.map((p) => p.id)).size, 2);
  const resumedLink = await direct(native, hostId, "native hard relaunch");
  assert.notEqual(resumedLink, initialLink);
  const received = await finishOriginalTransfer();
  console.log(
    JSON.stringify({
      actualRtcOriginals: {
        files: received.files,
        requestedAfterRestart: received.get.length,
        reusedAfterRestart: received.files - received.get.length,
        hashesVerified: originalProof.segments.length,
        finalAck: received.complete,
      },
    }),
  );
  cases.push(
    "native hard process stop/relaunch: unchanged credential bytes, room/participant IDs and exactly two peers",
  );

  const epoch = resumed.serverEpoch;
  await stop(coordinator);
  await native.wait(
    (s) => !s.connected && !s.clock.synchronized,
    "native detects coordinator exit and retires its usable time mapping",
  );
  coordinator = launch(serverBinary, [], environment);
  await ready(`http://127.0.0.1:${serverPort}/healthz`, coordinator);
  const restarted = await native.wait(
    (s) =>
      s.connected &&
      s.serverEpoch !== epoch &&
      s.participants.length === 2 &&
      s.clock.synchronized &&
      s.clock.epoch === s.serverEpoch,
    "native reconnects and remeasures the new coordinator epoch",
  );
  await browser.wait(
    "s.room.connected && s.room.state.peers.length===2",
    "web reconnects after coordinator replacement",
  );
  assert.equal(restarted.participantId, hostId);
  assert(restarted.clock.samples >= 3 && restarted.clock.uncertaintyMs <= 50);
  console.log(
    JSON.stringify({
      nativeClock: {
        stage: "new-server-epoch",
        samples: restarted.clock.samples,
        uncertaintyMs: restarted.clock.uncertaintyMs,
        rttMs: restarted.clock.rttMs,
      },
    }),
  );
  assert.equal((await saved(profile, key)).hash, hostSaved.hash);
  const restartedLink = await direct(native, hostId, "coordinator replacement");
  assert.notEqual(restartedLink, resumedLink);
  cases.push(
    "actual coordinator process replacement: Web/native identities preserved; native mapping disabled offline and rebuilt from correlated replies in the new epoch",
  );

  native.send({ type: "disconnect" });
  await native.wait((s) => !s.connected && !s.busy, "native host disconnects");
  assert.deepEqual(native.latest.links, []);
  await browser.act(
    "await s.leave(true);s.name='Web Host';s.roomName='Native guest control';await s.createRoom();",
  );
  await browser.wait(
    "s.room.connected && s.room.state.peers.length===1",
    "web host creates another room",
  );
  const guestLink = await browser.read("s.invitation()");
  native.send({ type: "join", link: guestLink, name: "Native Guest" });
  const joined = await native.wait(
    (s) =>
      s.connected && s.active.room_id !== roomId && s.participants.length === 2,
    "native guest joins web host",
  );
  const guestId = joined.participantId,
    guestKey = joined.active.key;
  const guestSaved = await saved(profile, guestKey);
  await direct(native, guestId, "Web host / native guest");
  await declinedOffer(guestId);
  assert.equal(joined.participants.find((p) => p.id === guestId).role, "guest");
  assert.equal(joined.archive.available, true);
  await browser.wait(
    `s.room.state.peers.some(p=>p.id===${JSON.stringify(guestId)}&&p.archiveReady&&!p.ready)`,
    "configured guest storage is ready for sending; inbound offers are still refused",
  );
  native.send({ type: "chat", text: "native guest to web host" });
  await browser.wait(
    "s.chat.some(c=>c.text==='native guest to web host')",
    "guest chat reaches web host",
  );
  await browser.act(
    "s.room.send({type:'chat',text:'web host to native guest'});",
  );
  await native.wait(
    (s) => s.chat.some((c) => c.text === "web host to native guest"),
    "web host chat reaches guest",
  );
  native.send({ type: "disconnect" });
  await native.wait((s) => !s.connected && !s.busy, "guest disconnects");
  native.send({
    type: "join",
    link: guestLink,
    name: "Do not allocate another guest",
  });
  const rejoined = await native.wait(
    (s) => s.connected && s.participants.length === 2,
    "same invitation reopens saved guest identity",
  );
  assert.equal(rejoined.participantId, guestId);
  assert.equal((await saved(profile, guestKey)).hash, guestSaved.hash);
  assert.equal(rejoined.savedRooms.length, 2);
  await direct(native, guestId, "native guest reopens invitation");
  cases.push(
    "actual Vue host + native guest: bidirectional chat; repeated invitation uses saved guest identity without duplicate peer/file",
  );
  await stop(native.child);
  await browser.wait(
    "s.mesh.remotes.size===0",
    "close native archive before creating synthetic source",
  );
  {
    const source = await nativeSource(rejoined.active.room_id, guestId);
    await receiveNativeSource(source);
    native = new Native();
    native.send({ type: "resume", key: guestKey });
    await native.wait(
      (s) => s.connected && s.archive.available,
      "native source resumes selected archive",
    );
    await direct(native, guestId, "native sender to actual Web host");
    await browser.wait(
      "nativeSendWire.heldGet",
      "pause real outgoing host file request after one native media file",
    );
    const partial = await browser.act(
      `return (await nativeSendWire.store.scan(${JSON.stringify(source.recording.recordingId)},${JSON.stringify(guestId)})).segments.length;`,
    );
    assert.equal(
      partial,
      1,
      "A real partial inventory must precede the process stop",
    );
    assert.deepEqual(
      await sourceReceipt(source),
      [],
      "No native target receipt before final host ACK",
    );
    await stop(native.child);
    await browser.wait(
      "s.mesh.remotes.size===0",
      "Web host observes native sender process kill",
    );
    await browser.act("nativeSendWire.pause=false;");
    native = new Native();
    native.send({ type: "resume", key: guestKey });
    await native.wait(
      (s) => s.connected && s.participantId === guestId,
      "native sender identity survives process stop",
    );
    await direct(native, guestId, "native sender restart");
    await native.wait(
      (s) =>
        s.links.some((l) => l.archiveStatus.includes("Keine ausstehenden")),
      "native source persists final host receipt",
    );
    const received = await browser.act(`
    const inventory=await nativeSendWire.store.scan(${JSON.stringify(source.recording.recordingId)},${JSON.stringify(guestId)});
    const transfer=[...s.transfer.transfers.values()].find(t=>t.recording.recordingId===${JSON.stringify(source.recording.recordingId)}&&t.state==='done');
    const replies=nativeSendWire.outgoing.filter(m=>m.id===transfer?.id);
    return {complete:inventory.complete,hashes:inventory.segments.map(s=>s.sha256).sort(),files:transfer?.count,get:replies.filter(m=>m.type==='get').length,stored:replies.filter(m=>m.type==='stored').length,offers:nativeSendWire.offers.length};
  `);
    assert.equal(received.complete, true);
    assert.deepEqual(
      received.hashes,
      source.segments.map((s) => s.sha256).sort(),
    );
    assert.equal(received.stored, received.files);
    assert(
      received.get > 0 && received.get < received.files,
      JSON.stringify(received),
    );
    const receipts = await sourceReceipt(source);
    assert.equal(receipts.length, 1);
    const receipt = JSON.parse(await readFile(receipts[0], "utf8"));
    assert.equal(receipt.complete, true);
    for (const segment of source.segments) {
      const file = join(
        archiveDirectory,
        "local",
        segment.recordingId,
        segment.participantId,
        "tracks",
        segment.trackId,
        segment.epochId,
        segment.fileName,
      );
      assert.equal(
        createHash("sha256")
          .update(await readFile(file))
          .digest("hex"),
        segment.sha256,
        "Native originals remain after durable destination receipt",
      );
    }
    assert.equal((await saved(profile, guestKey)).hash, guestSaved.hash);
    await stop(native.child);
    await browser.wait(
      "s.mesh.remotes.size===0",
      "native source receipt restart",
    );
    native = new Native();
    native.send({ type: "resume", key: guestKey });
    await native.wait(
      (s) => s.connected,
      "native source reopens durable receipt",
    );
    await direct(native, guestId, "receipt prevents repeated native send");
    await native.wait(
      (s) =>
        s.links.some((l) => l.archiveStatus.includes("Keine ausstehenden")),
      "source inventory receipt checked",
    );
    assert.equal(
      await browser.read("nativeSendWire.offers.length"),
      received.offers,
      "Matching target receipt suppresses another offer",
    );
    const rescan = native.send({ type: "syncArchive" });
    await native.wait(
      (s) =>
        s.links.some((l) => l.archiveStatus.includes("Keine ausstehenden")),
      "explicit source rescan",
      rescan,
    );
    assert.equal(
      await browser.read("nativeSendWire.offers.length"),
      received.offers,
    );
    // Only this fixture's synthetic receipt is relocated. An ordinary final
    // transfers directory must not make a redirected metadata ancestor valid.
    const metadata = dirname(dirname(receipts[0]));
    const originalMetadata = metadata + "-fixture-original";
    const outsideMetadata = join(root, "redirected-source-metadata");
    const fixtureRoot = await realpath(root);
    for (const path of [metadata, originalMetadata, outsideMetadata]) {
      const parent = await realpath(dirname(path));
      const inside = relative(fixtureRoot, parent);
      assert(!isAbsolute(inside) && !inside.split(/[\\/]/).includes(".."));
    }
    assert.equal(await realpath(metadata), metadata);
    await mkdir(join(outsideMetadata, "transfers"), { recursive: true });
    const copiedReceipt = join(
      outsideMetadata,
      "transfers",
      basename(receipts[0]),
    );
    const receiptBytes = await readFile(receipts[0]);
    await writeFile(copiedReceipt, receiptBytes);
    await writeFile(join(outsideMetadata, "canary"), "unchanged");
    await rename(metadata, originalMetadata);
    let linked = false;
    try {
      await symlink(
        outsideMetadata,
        metadata,
        process.platform === "win32" ? "junction" : "dir",
      );
      linked = true;
      const redirected = native.send({ type: "syncArchive" });
      await native.wait(
        (s) => !s.archive.available && s.archive.error.length > 0,
        "redirected source receipt ancestor disables archive admission",
        redirected,
      );
      await browser.wait(
        `s.room.state.peers.some(p=>p.id===${JSON.stringify(guestId)}&&!p.archiveReady)`,
        "invalid receipt namespace withdraws native archive readiness",
      );
      assert.equal(
        await browser.read("nativeSendWire.offers.length"),
        received.offers,
      );
      assert.deepEqual(await readFile(copiedReceipt), receiptBytes);
      assert.equal(
        await readFile(join(outsideMetadata, "canary"), "utf8"),
        "unchanged",
      );
    } finally {
      if (linked) await unlink(metadata);
      await rename(originalMetadata, metadata);
    }
    await browser.act("clearInterval(nativeSendWire.timer);");
    console.log(
      JSON.stringify({
        actualRtcNativeSender: {
          files: received.files,
          requestedAfterRestart: received.get,
          reusedAfterRestart: received.files - received.get,
          hashesVerified: source.segments.length,
          nativeOriginalsRetained: true,
          noRepeatOfferAfterReceipt: true,
          receiptAncestorRedirectRejected: true,
        },
      }),
    );
    cases.push(
      "native guest source -> actual Web host over RTC: partial process stop, immutable identity, receiver file reuse, final target receipt with native originals retained, restart/rescan without a repeated offer; redirected receipt ancestor refused without touching external files",
    );
  }
  await native.close();
  await browser.wait(
    "s.mesh.remotes.size===0",
    "native session EOF awaits transport shutdown",
  );

  // Force both SDP roles using only fresh synthetic credentials signed by this
  // fixture's own coordinator key. Rust still owns auth, socket and signaling;
  // Node does not relay any RTC messages or contact another coordinator.
  const webId = await browser.read("s.room.credentials.participantId");
  for (const offerer of [true, false]) {
    const response = await fetch(origin + "/api/rooms/join", {
      method: "POST",
      headers: { "Content-Type": "application/json", Origin: origin },
      body: JSON.stringify({
        name: "Synthetic SDP role",
        inviteToken: new URLSearchParams(new URL(guestLink).hash.slice(1)).get(
          "invite",
        ),
      }),
    });
    assert(response.ok);
    const credentials = await response.json();
    credentials.participantId = offerer
      ? "00000000-0000-4000-8000-000000000001"
      : "ffffffff-ffff-4fff-bfff-ffffffffffff";
    assert.equal(credentials.participantId < webId, offerer);
    const claims = JSON.parse(
      Buffer.from(credentials.token.split(".")[0], "base64url"),
    );
    claims.participantId = credentials.participantId;
    const payload = Buffer.from(JSON.stringify(claims)).toString("base64url");
    credentials.token =
      payload +
      "." +
      createHmac("sha256", environment.ROOM_SIGNING_SECRET)
        .update(payload)
        .digest("base64url");
    const directory = join(root, offerer ? "native-offerer" : "web-offerer");
    const endpoint = new URL(origin).href;
    const roomKey =
      createHash("sha256").update(endpoint).digest("hex") +
      "-" +
      credentials.roomId;
    await mkdir(join(directory, "rooms"), { recursive: true });
    await writeFile(
      join(directory, "rooms", roomKey + ".json"),
      JSON.stringify({
        version: 1,
        endpoint,
        name: "Synthetic SDP role",
        credentials,
      }),
      { flag: "wx" },
    );
    const roleClient = new Native(directory);
    roleClient.send({ type: "resume", key: roomKey });
    await roleClient.wait(
      (s) => s.connected && s.participants.length === 2,
      "synthetic saved identity authenticates in Rust",
    );
    const roleLink = await direct(
      roleClient,
      credentials.participantId,
      offerer ? "native SDP offerer" : "Web SDP offerer",
    );
    await declinedOffer(credentials.participantId);
    const socketId = roleClient.latest.participants.find(
      (p) => p.id === credentials.participantId,
    ).connectionId;
    await browser.act(
      `s.mesh.remotes.get(${JSON.stringify(credentials.participantId)}).control.close();`,
    );
    await roleClient.wait(
      (s) =>
        s.links.length === 1 &&
        s.links[0].linkId &&
        s.links[0].linkId !== roleLink &&
        s.links[0].controlOpen &&
        s.links[0].filesOpen,
      "closed data channel rebuilds only its RTC link",
    );
    const rebuiltLink = await direct(
      roleClient,
      credentials.participantId,
      "same-socket RTC rebuild",
    );
    assert.notEqual(rebuiltLink, roleLink);
    assert.equal(
      roleClient.latest.participants.find(
        (p) => p.id === credentials.participantId,
      ).connectionId,
      socketId,
    );
    await browser.act(
      `s.room.send({type:'peer.signal',to:${JSON.stringify(credentials.participantId)},linkId:${JSON.stringify(roleLink)},restart:true});`,
    );
    // A subsequent echoed chat fences the older signal in the same ordered WS.
    const marker = randomUUID();
    await browser.act(
      `s.room.send({type:'chat',text:${JSON.stringify(marker)}});`,
    );
    await roleClient.wait(
      (s) => s.chat.some((c) => c.text === marker),
      "late retired-link restart processed before chat fence",
    );
    assert.equal(
      await direct(
        roleClient,
        credentials.participantId,
        "retired signal ignored",
      ),
      rebuiltLink,
    );
    await roleClient.close();
    await browser.wait(
      "s.mesh.remotes.size===0",
      "graceful role probe removes Web remote",
    );
    cases.push(
      `${offerer ? "native" : "Web"} SDP offerer: native auth/signaling, inactive slots, both reliable channels, refusal instead of durable ACK, same-socket channel recovery, retired-link restart ignored, graceful Exit 0`,
    );
  }
  assert.deepEqual(browser.failures, []);
  const source = createHash("sha256");
  async function hashSources(directory) {
    const entries = (await readdir(directory, { withFileTypes: true })).sort(
      (a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0),
    );
    for (const entry of entries) {
      const path = directory + "/" + entry.name;
      if (entry.isDirectory()) await hashSources(path);
      else {
        assert(
          entry.isFile(),
          "Source fingerprint requires regular files: " + path,
        );
        source.update(path);
        source.update(await readFile(path));
      }
    }
  }
  for (const directory of [
    "apps/native/src",
    "apps/native/ui",
    "packages/native-core/src",
  ]) {
    await hashSources(directory);
  }
  for (const file of [
    "Cargo.lock",
    "apps/native/Cargo.toml",
    "packages/native-core/Cargo.toml",
    "apps/native/examples/ui_smoke.rs",
    "packages/native-core/examples/room_probe.rs",
    "scripts/native-control-smoke.mjs",
  ]) {
    source.update(file);
    source.update(await readFile(file));
  }
  console.log(
    JSON.stringify({
      browser: browser.version,
      sourceSha256: source.digest("hex"),
      cases,
      unhandledOrCsp: 0,
      scope:
        "native Rust room/session + actual Vue UI and Web transfer/sync/storage over authenticated RTC; explicit native archive, hard process restart and durable ACK; inactive media, no full platform parity",
    }),
  );
} finally {
  const shutdown = await Promise.allSettled([
    browser.stop(),
    ...[...children].map(stop),
  ]);
  console.log("Disposable synthetic profiles retained: " + root);
  assert.equal(
    children.size,
    0,
    "All owned native/server/Vite processes stopped",
  );
  assert(
    !browser.child ||
      browser.child.exitCode !== null ||
      browser.child.signalCode !== null,
    "Owned test browser stopped",
  );
  for (const result of shutdown)
    if (result.status === "rejected") throw result.reason;
  console.log("Owned processes remaining: 0");
}
