// Interrupt real recovery receipt close before/after native settlement, then resume.
// Own disposable Edge profiles, generated media, production recorder/store and
// loopback coordinator. No real sensors, desktop capture or external peers.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import net from "node:net";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { createHash, randomUUID } from "node:crypto";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";

assert.equal(process.platform, "win32");
const config = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
const concurrentRepair = config.concurrentRepair === true;
const closeRepairTab = config.closeRepairTab === true;
assert(!closeRepairTab || concurrentRepair);
const work = path.resolve("work"),
  root = path.resolve(config.root);
assert.equal(path.dirname(root), work);
assert(
  path
    .basename(root)
    .startsWith(
      closeRepairTab
        ? "web-repair-handover-run-"
        : concurrentRepair
          ? "web-repair-concurrent-run-"
          : "web-repair-crash-run-",
    ),
);
assert(!fs.existsSync(root));
fs.mkdirSync(root);
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const pin = (file) => ({
  path: file,
  bytes: fs.statSync(file).size,
  sha256: digest(fs.readFileSync(file)),
});
const check = (p) => assert.deepEqual(pin(p.path), p);
check(config.server);
const save = (file, value) =>
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + "\n", { flag: "wx" });
const children = [],
  browsers = [],
  cases = [],
  plannedAborts = [];
const normalCloses = [];
const started = Date.now();
let error;
function launch(file, args, cwd, env, name) {
  const out = fs.openSync(path.join(root, name + "-stdout.log"), "wx"),
    err = fs.openSync(path.join(root, name + "-stderr.log"), "wx");
  const child = spawn(file, args, {
    cwd,
    env,
    windowsHide: true,
    stdio: ["ignore", out, err],
  });
  child.done = new Promise((resolve) =>
    child.once("close", (code, signal) => {
      fs.closeSync(out);
      fs.closeSync(err);
      resolve({ code, signal });
    }),
  );
  child.on("error", (e) => {
    child.failure = String(e);
  });
  children.push(child);
  return child;
}
async function freePort() {
  const server = net.createServer();
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const port = server.address().port;
  await new Promise((resolve) => server.close(resolve));
  return port;
}
async function until(fn, label, timeout = 60000) {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    if (await fn()) return;
    await delay(150);
  }
  throw Error(label);
}
async function ready(url, child) {
  await until(async () => {
    assert.equal(child.exitCode, null);
    if (child.failure) throw Error(child.failure);
    try {
      return (await fetch(url, { signal: AbortSignal.timeout(1000) })).ok;
    } catch {
      return false;
    }
  }, "Own service readiness");
}
function observe(browser, watch = []) {
  const args = [
    "-NoProfile",
    "-File",
    "scripts/native-owned-process-proof.ps1",
    "-TaskProcessId",
    String(browser.child.pid),
    "-TaskExpectedProfilePath",
    browser.profile,
  ];
  if (watch.length)
    args.push("-TaskWatchProcessIds", watch.map((p) => p.processId).join(","));
  const r = spawnSync(
    "C:/Users/Agent/.ivy/tools/powershell-7.6.5/pwsh.exe",
    args,
    {
      windowsHide: true,
      encoding: "utf8",
      timeout: 15000,
      maxBuffer: 4 * 1024 * 1024,
    },
  );
  assert.equal(r.status, 0, r.stderr);
  return JSON.parse(r.stdout.replace(/^\uFEFF/, ""));
}
const same = (a, b) =>
  a.processId === b.processId &&
  a.creationUtc === b.creationUtc &&
  a.executablePath?.toLowerCase() === b.executablePath?.toLowerCase();
async function startBrowser(browser) {
  browser.spawnWindow = { before: Date.now() };
  await browser.start();
  browser.spawnWindow.after = Date.now();
  browser.binary = pin(browser.child.spawnfile);
  browser.workerSessions = new Map();
}
async function closeBrowser(browser, hard = false, caseRoot) {
  if (
    !browser.child ||
    browser.child.exitCode !== null ||
    browser.child.signalCode !== null
  )
    return;
  const a = observe(browser),
    birth = Date.parse(a.root?.creationUtc);
  assert(
    a.root &&
      a.root.processId === browser.child.pid &&
      a.root.parentProcessId === process.pid,
  );
  assert.equal(
    path.resolve(a.root.executablePath).toLowerCase(),
    path.resolve(browser.binary.path).toLowerCase(),
  );
  assert(
    birth >= browser.spawnWindow.before - 2000 &&
      birth <= browser.spawnWindow.after + 2000,
  );
  assert.equal(path.dirname(path.dirname(browser.profile)), root);
  assert(
    a.root.expectedProfileArgumentObserved &&
      browser.child.spawnargs.includes("--user-data-dir=" + browser.profile),
  );
  check(browser.binary);
  const b = observe(browser);
  assert(same(a.root, b.root));
  const event = {
    intentional: hard,
    method: hard
      ? "Guarded ChildProcess.kill(SIGKILL), own browser process handle only"
      : "Browser.close",
    binary: browser.binary,
    spawnWindow: browser.spawnWindow,
    first: a,
    immediatelyBefore: b,
  };
  const closedBrowser = { child: browser.child, profile: browser.profile };
  if (hard) {
    save(path.join(caseRoot, "abort-intent.json"), event);
    plannedAborts.push(event);
  }
  if (hard) {
    const exited = once(browser.child, "exit");
    assert(
      browser.child.kill("SIGKILL"),
      "Own browser process handle accepted termination",
    );
    await exited;
    browser.socket?.close();
  } else await browser.stop();
  event.exit = {
    code: browser.child.exitCode,
    signal: browser.child.signalCode,
  };
  if (hard) assert(event.exit.code !== 0 || event.exit.signal !== null);
  else assert.equal(event.exit.code, 0);
  if (hard) {
    await until(
      () => {
        event.after = observe(closedBrowser, a.observed);
        return !a.observed.some((p) =>
          event.after.observed.some((q) => same(p, q)),
        );
      },
      "All observed owned lifetimes ended",
      15000,
    );
    event.allObservedOwnedLifetimesGone = true;
  } else {
    // Retain exact helper lifetimes until the other own profile has closed.
    normalCloses.push({ browser: closedBrowser, event });
  }
  if (hard) save(path.join(caseRoot, "abort-result.json"), event);
  return event;
}
async function verifyNormalCloses() {
  for (const { browser, event } of normalCloses) {
    if (event.allObservedOwnedLifetimesGone) continue;
    await until(
      () => {
        event.after = observe(browser, event.first.observed);
        return !event.first.observed.some((p) =>
          event.after.observed.some((q) => same(p, q)),
        );
      },
      "All normal browser/helper lifetimes ended after case profiles close",
      15000,
    );
    event.allObservedOwnedLifetimesGone = true;
  }
}
async function gateWorkers(browser, kind, stage) {
  const injection = `(() => {
    globalThis.__boundaryKind=null;
    const hold=async(name)=>{globalThis.__boundary={name,kind:globalThis.__boundaryKind,stage:${JSON.stringify(stage)}};await new Promise(()=>{});};
    // Worker startup does not expose the file-handle constructors yet. Install
    // from the real structured-cloned handle at Init, before its recorder handler.
    addEventListener('message',e=>{
      if(!e.data?.track||!e.data?.recording||!e.data?.root||e.data.recording.purpose==='check'||globalThis.__boundaryInstalled)return;
      globalThis.__boundaryInstalled=true;globalThis.__boundaryKind=e.data.track.kind;
      const prototype=Object.getPrototypeOf(e.data.root),get=prototype.getFileHandle;
      prototype.getFileHandle=async function(name,options){
        if(${JSON.stringify(stage)}==='after-media'&&globalThis.__boundaryKind===${JSON.stringify(kind)}&&/^000001_\\d+us\\.segment\\.json$/.test(name)&&options?.create)await hold(name);
        const handle=await get.call(this,name,options);
        if(!globalThis.__fileBoundaryInstalled){
          globalThis.__fileBoundaryInstalled=true;const filePrototype=Object.getPrototypeOf(handle),create=filePrototype.createWritable;
          filePrototype.createWritable=async function(...args){const stream=await create.apply(this,args);
            if(${JSON.stringify(stage)}==='before-media'&&globalThis.__boundaryKind===${JSON.stringify(kind)}&&/^000001_\\d+us\\.(wav|mp4)$/.test(this.name)){
              const close=stream.close.bind(stream),name=this.name;stream.close=async()=>{await hold(name);await close();};
            }return stream;
          };
        }return handle;
      };
    });return true;
  })()`;
  const onMessage = (event) => {
    const message = JSON.parse(event.data);
    if (
      message.method !== "Target.attachedToTarget" ||
      message.params.targetInfo.type !== "worker"
    )
      return;
    const id = message.params.sessionId;
    const job = (async () => {
      await browser.call("Runtime.enable", {}, id);
      const r = await browser.call(
        "Runtime.evaluate",
        { expression: injection, returnByValue: true },
        id,
      );
      assert(!r.exceptionDetails, JSON.stringify(r.exceptionDetails));
      await browser.call("Runtime.runIfWaitingForDebugger", {}, id);
      return true;
    })();
    browser.workerSessions.set(id, { job, info: message.params.targetInfo });
    job.catch((e) => {
      browser.gateError = String(e);
    });
  };
  browser.socket.addEventListener("message", onMessage);
  await browser.call(
    "Target.setAutoAttach",
    {
      autoAttach: true,
      waitForDebuggerOnStart: true,
      flatten: true,
      filter: [{ type: "worker", exclude: false }, { exclude: true }],
    },
    browser.session,
  );
}
function receiptProbe(receiptName, epochId, repairStage) {
  return `(() => {
    try {
      const files=new WeakSet(),get=FileSystemDirectoryHandle.prototype.getFileHandle,
        original=FileSystemFileHandle.prototype.createWritable;
      globalThis.__receiptIo={opened:0,closeStarted:0,closeCompleted:0};
      FileSystemDirectoryHandle.prototype.getFileHandle=async function(name,...args){
        const file=await get.call(this,name,...args);
        if(this.name===${JSON.stringify(epochId)}&&name===${JSON.stringify(receiptName)})files.add(file);
        return file;
      };
      FileSystemFileHandle.prototype.createWritable=async function(...args){
        const stream=await original.apply(this,args);
        if(!files.has(this))return stream;
        globalThis.__receiptIo.opened++;
        const close=stream.close.bind(stream),name=this.name;
        stream.close=async()=>{
          globalThis.__receiptIo.closeStarted++;
          if(${JSON.stringify(repairStage)}==='after-close'){
            await close();globalThis.__receiptIo.closeCompleted++;
          }
          if(${JSON.stringify(repairStage)}!==null){
            globalThis.__repairBoundary={name,stage:${JSON.stringify(repairStage)},actualCloseCompleted:${JSON.stringify(repairStage)}==='after-close',atMs:performance.now()};
            await new Promise(resolve=>{globalThis.__releaseRepair=resolve;});
          }
          if(${JSON.stringify(repairStage)}!=='after-close'){
            await close();globalThis.__receiptIo.closeCompleted++;
          }
          globalThis.__repairCloseReturned=true;
        };return stream;
      };globalThis.__repairGateInstalled=true;
    }catch(error){globalThis.__repairGateError=String(error);}
  })()`;
}
async function openWithRepairGate(
  browser,
  url,
  receiptName,
  epochId,
  repairStage,
) {
  const { targetInfos } = await browser.call("Target.getTargets");
  for (const target of targetInfos)
    if (target.type === "page" && target.url.startsWith(new URL(url).origin))
      await browser.call("Target.closeTarget", { targetId: target.targetId });
  browser.target = (
    await browser.call("Target.createTarget", { url: "about:blank" })
  ).targetId;
  browser.session = (
    await browser.call("Target.attachToTarget", {
      targetId: browser.target,
      flatten: true,
    })
  ).sessionId;
  for (const domain of ["Runtime", "Page", "Audits", "Inspector"])
    await browser.call(domain + ".enable", {}, browser.session);
  await browser.call(
    "Emulation.setFocusEmulationEnabled",
    { enabled: true },
    browser.session,
  );
  await browser.call(
    "Page.addScriptToEvaluateOnNewDocument",
    { source: receiptProbe(receiptName, epochId, repairStage) },
    browser.session,
  );
  await browser.call("Page.navigate", { url }, browser.session);
  await browser.bind();
  assert.equal(await browser.read("globalThis.__repairGateError??null"), null);
  assert.equal(await browser.read("globalThis.__repairGateInstalled"), true);
}
async function competeDuringRepair(
  browser,
  url,
  candidate,
  receiptPath,
  heldFiles,
  caseRoot,
) {
  const ownerIdentity = await identity(browser),
    name = path.basename(receiptPath);
  const tab = {
    call: (...args) => browser.call(...args),
    act: TestBrowser.prototype.act,
    read: TestBrowser.prototype.read,
    wait: TestBrowser.prototype.wait,
    bind: TestBrowser.prototype.bind,
  };
  tab.target = (
    await browser.call("Target.createTarget", { url: "about:blank" })
  ).targetId;
  tab.session = (
    await browser.call("Target.attachToTarget", {
      targetId: tab.target,
      flatten: true,
    })
  ).sessionId;
  for (const domain of ["Runtime", "Page", "Audits", "Inspector"])
    await browser.call(domain + ".enable", {}, tab.session);
  await browser.call(
    "Page.addScriptToEvaluateOnNewDocument",
    { source: receiptProbe(name, candidate.epochId, null) },
    tab.session,
  );
  await browser.call("Page.navigate", { url }, tab.session);
  await tab.bind();
  await tab.wait(
    "!!s.store&&!s.busy&&!s.storageRestoring&&s.error.includes('anderen Tab')",
    "Second normal tab is denied duplicate room identity but restores storage",
  );
  const duplicate = await tab.read(
    "({connected:s.room.connected,error:s.error,recording:s.recording===null,pending:s.pendingStart,storageKind:s.storageKind,root:s.store.root.name,gateError:globalThis.__repairGateError??null})",
  );
  save(path.join(caseRoot, "concurrent-duplicate-ui.json"), duplicate);
  assert.equal(duplicate.gateError, null);
  assert.equal(duplicate.connected, false);
  assert(duplicate.recording && !duplicate.pending);
  assert.equal(duplicate.root, ownerIdentity.folder);
  assert.equal(duplicate.storageKind, "diagnostic");
  const savedIdentity = await tab.act(
    `const {readRoomAccess}=await import('/src/room/room-access.ts');const a=await readRoomAccess(${JSON.stringify(ownerIdentity.roomId)});const root=await(await navigator.storage.getDirectory()).getDirectoryHandle(${JSON.stringify(ownerIdentity.folder)});return {roomId:a?.credentials.roomId,participantId:a?.credentials.participantId,sameRoot:await root.isSameEntry(s.store.root)};`,
  );
  assert.equal(savedIdentity.roomId, ownerIdentity.roomId);
  assert.equal(savedIdentity.participantId, ownerIdentity.participantId);
  assert(savedIdentity.sameRoot);
  const segmentLock = `localtake-segment-${candidate.epochId}-${candidate.fileName}`,
    fileLock = `localtake-file-${candidate.epochId}-${name}`;
  const locked = await tab.read(
    `(await navigator.locks.query()).held.filter(l=>[${JSON.stringify(segmentLock)},${JSON.stringify(fileLock)}].includes(l.name))`,
  );
  assert.equal(locked.filter((l) => l.name === segmentLock).length, 1);
  assert.equal(locked.filter((l) => l.name === fileLock).length, 1);
  const scans = [];
  for (let n = 0; n < 2; n++) {
    const started = Date.now(),
      scan = await tab.read(
        `await s.store.scan(${JSON.stringify(candidate.recordingId)},${JSON.stringify(candidate.participantId)})`,
      );
    assert(
      Date.now() - started < 15000,
      "Competing scan skips held recovery without waiting for close",
    );
    assert.equal(scan.complete, false);
    const found = scan.segments.find(
      (s) =>
        s.trackId === candidate.trackId &&
        s.epochId === candidate.epochId &&
        s.sequence === candidate.sequence,
    );
    if (await browser.read("globalThis.__repairBoundary.actualCloseCompleted"))
      assert.deepEqual(found, candidate);
    else assert.equal(found, undefined);
    scans.push({
      elapsedMs: Date.now() - started,
      segments: scan.segments.length,
      candidateConfirmed: !!found,
      complete: scan.complete,
      issues: scan.issues,
    });
  }
  const beforeRelease = {
    owner: await browser.read("globalThis.__receiptIo"),
    competitor: await tab.read("globalThis.__receiptIo"),
    locks: locked,
    scans,
  };
  assert.equal(beforeRelease.owner.opened, 1);
  assert.equal(beforeRelease.owner.closeStarted, 1);
  assert.equal(beforeRelease.competitor.opened, 0);
  assert.deepEqual(
    await raw(tab, candidate.recordingId, candidate.participantId),
    heldFiles,
    "Competing reads preserve every original byte and mtime",
  );
  save(path.join(caseRoot, "concurrent-before-release.json"), {
    duplicate,
    savedIdentity,
    ...beforeRelease,
  });
  if (closeRepairTab)
    return handOverRepairTab(
      browser,
      tab,
      candidate,
      receiptPath,
      heldFiles,
      caseRoot,
      ownerIdentity,
      { duplicate, savedIdentity, ...beforeRelease },
    );
  await browser.act("globalThis.__releaseRepair();");
  await browser.wait(
    "!!globalThis.__repairCloseReturned&&!s.busy",
    "Owner actual close and scan settle after release",
  );
  await browser.act("await s.scan();");
  const unlocked = await tab.read(
    `(await navigator.locks.query()).held.filter(l=>[${JSON.stringify(segmentLock)},${JSON.stringify(fileLock)}].includes(l.name))`,
  );
  assert.deepEqual(unlocked, []);
  const afterRelease = await tab.read(
    `await s.store.scan(${JSON.stringify(candidate.recordingId)},${JSON.stringify(candidate.participantId)})`,
  );
  assert.deepEqual(
    afterRelease.segments.find(
      (s) =>
        s.trackId === candidate.trackId &&
        s.epochId === candidate.epochId &&
        s.sequence === candidate.sequence,
    ),
    candidate,
  );
  assert.equal(afterRelease.complete, false);
  const first = await raw(tab, candidate.recordingId, candidate.participantId);
  const swapPath = receiptPath + ".crswap",
    swap = heldFiles.find((f) => f.path === swapPath);
  if (swap) {
    // Chromium exposes its own temporary receipt file while close is pending.
    // Actual close publishes these exact bytes as the canonical receipt. No
    // application cleanup or exemption for other files is involved.
    assert.deepEqual(
      JSON.parse(Buffer.from(swap.base64, "base64").toString("utf8")),
      candidate,
    );
    assert.equal(
      first.find((f) => f.path === receiptPath)?.base64,
      swap.base64,
    );
    assert(!first.some((f) => f.path === swapPath));
  }
  save(
    path.join(caseRoot, "concurrent-after-release-layout.json"),
    first.map((f) => ({
      path: f.path,
      bytes: f.bytes,
      sha256: digest(Buffer.from(f.base64, "base64")),
      lastModified: f.lastModified,
    })),
  );
  for (const f of heldFiles.filter((f) => f.bytes > 0 && f.path !== swapPath))
    assert.equal(
      first.find((g) => g.path === f.path)?.base64,
      f.base64,
      f.path,
    );
  await tab.act(
    `await s.store.scan(${JSON.stringify(candidate.recordingId)},${JSON.stringify(candidate.participantId)});await s.scan();`,
  );
  assert.deepEqual(
    await raw(tab, candidate.recordingId, candidate.participantId),
    first,
  );
  const afterIo = {
    owner: await browser.read("globalThis.__receiptIo"),
    competitor: await tab.read("globalThis.__receiptIo"),
  };
  assert.deepEqual(afterIo.owner, {
    opened: 1,
    closeStarted: 1,
    closeCompleted: 1,
  });
  assert.equal(afterIo.competitor.opened, 0);
  assert.deepEqual(await identity(browser), ownerIdentity);
  assert.equal(await browser.read("s.room.connected"), true);
  const result = {
    duplicate,
    savedIdentity,
    beforeRelease,
    afterIo,
    locksReleasedAfterActualClose: true,
    afterReleaseSegments: afterRelease.segments.length,
    partial: true,
    rawBytesAndMtimeStable: true,
    duplicateIdentityBlocked: true,
    competitorReceiptWrites: 0,
    ownerReceiptWrites: 1,
    browserReceiptSwapPublished: swap
      ? {
          path: swapPath,
          bytes: swap.bytes,
          sha256: digest(Buffer.from(swap.base64, "base64")),
        }
      : null,
  };
  const closed = await browser.call("Target.closeTarget", {
    targetId: tab.target,
  });
  assert(closed.success);
  result.secondTabClosed = true;
  save(path.join(caseRoot, "concurrent-result.json"), result);
  return result;
}
async function handOverRepairTab(
  browser,
  tab,
  candidate,
  receiptPath,
  heldFiles,
  caseRoot,
  ownerIdentity,
  beforeRelease,
) {
  const ownerTarget = browser.target,
    observerTarget = tab.target;
  assert.notEqual(ownerTarget, observerTarget);
  const roomLock = `localtake-room-${ownerIdentity.roomId}-${ownerIdentity.participantId}`;
  const roomBefore = await tab.read(
    `(await navigator.locks.query()).held.filter(l=>l.name===${JSON.stringify(roomLock)})`,
  );
  assert.equal(roomBefore.length, 1);
  assert.equal(roomBefore[0].clientId, beforeRelease.locks[0].clientId);
  const allNames = [roomLock, ...beforeRelease.locks.map((l) => l.name)];
  const beforeClose = {
    ownerTarget,
    observerTarget,
    ownerIdentity,
    ownerIo: await browser.read("globalThis.__receiptIo"),
    roomLock: roomBefore,
    segmentAndFileLocks: beforeRelease.locks,
  };
  save(path.join(caseRoot, "handover-close-intent.json"), beforeClose);
  const closed = await browser.call("Target.closeTarget", {
    targetId: ownerTarget,
  });
  assert(closed.success);
  await until(async () => {
    const { targetInfos } = await browser.call("Target.getTargets");
    return (
      !targetInfos.some((t) => t.targetId === ownerTarget) &&
      targetInfos.some(
        (t) => t.targetId === observerTarget && t.type === "page",
      )
    );
  }, "Only the repair owner target closed; observer page remains");
  let locksAfterClose;
  await until(
    async () => {
      locksAfterClose = await tab.read(
        `(await navigator.locks.query()).held.filter(l=>${JSON.stringify(allNames)}.includes(l.name))`,
      );
      return locksAfterClose.length === 0;
    },
    "Closing the owner page releases actual room/file/segment locks",
    15000,
  );
  assert.equal(browser.child.exitCode, null);
  const stillAlive = await browser.call("Browser.getVersion");
  assert.equal(stillAlive.product, browser.version);
  const closeProof = {
    ...beforeClose,
    targetCloseSucceeded: true,
    ownerTargetGone: true,
    observerTargetAlive: true,
    browserRootAlive: true,
    locksAfterClose,
  };
  save(path.join(caseRoot, "handover-close-result.json"), closeProof);
  await tab.act("await s.joinRoom();");
  await tab.wait(
    "s.room.connected&&!s.recording&&!s.pendingStart",
    "Remaining normal tab rejoins using the same stored identity",
  );
  assert.deepEqual(await identity(tab), ownerIdentity);
  await tab.act("await s.scan();");
  const recovered = await tab.read(
    `await s.store.scan(${JSON.stringify(candidate.recordingId)},${JSON.stringify(candidate.participantId)})`,
  );
  assert.equal(recovered.complete, false);
  assert.deepEqual(
    recovered.segments.find(
      (s) =>
        s.trackId === candidate.trackId &&
        s.epochId === candidate.epochId &&
        s.sequence === candidate.sequence,
    ),
    candidate,
  );
  const after = await raw(tab, candidate.recordingId, candidate.participantId),
    swapPath = receiptPath + ".crswap",
    swap = heldFiles.find((f) => f.path === swapPath);
  if (swap) {
    assert.deepEqual(
      JSON.parse(Buffer.from(swap.base64, "base64").toString("utf8")),
      candidate,
    );
    assert.equal(
      after.find((f) => f.path === receiptPath)?.base64,
      swap.base64,
    );
    const retained = after.find((f) => f.path === swapPath);
    if (retained) assert.equal(retained.base64, swap.base64);
  }
  for (const f of heldFiles.filter((f) => f.bytes > 0 && f.path !== swapPath)) {
    const found = after.find((g) => g.path === f.path);
    assert.equal(found?.base64, f.base64, f.path);
    assert.equal(found.lastModified, f.lastModified, f.path);
  }
  save(
    path.join(caseRoot, "handover-after-recovery-layout.json"),
    after.map((f) => ({
      path: f.path,
      bytes: f.bytes,
      sha256: digest(Buffer.from(f.base64, "base64")),
      lastModified: f.lastModified,
    })),
  );
  await tab.act("await s.scan();await s.scan();");
  assert.deepEqual(
    await raw(tab, candidate.recordingId, candidate.participantId),
    after,
  );
  const promotedIo = await tab.read("globalThis.__receiptIo"),
    expectedWrites = beforeClose.ownerIo.closeCompleted === 0 ? 1 : 0;
  assert.deepEqual(promotedIo, {
    opened: expectedWrites,
    closeStarted: expectedWrites,
    closeCompleted: expectedWrites,
  });
  const state = await tab.read(
    "({recording:s.recording===null,pending:s.pendingStart,peer:s.room.state.peers.find(p=>p.id===s.room.credentials.participantId)?.recording})",
  );
  assert(state.recording && !state.pending);
  assert.equal(state.peer.state, "partial");
  assert.equal(state.peer.recordingId, candidate.recordingId);
  // Promote only this returned own page/session; keep the existing browser and
  // process handle. The standard export/restart checks continue on this page.
  browser.target = tab.target;
  browser.session = tab.session;
  const result = {
    duplicate: beforeRelease.duplicate,
    savedIdentity: beforeRelease.savedIdentity,
    beforeRelease,
    closeProof,
    ownerTabClosed: true,
    remainingTabPromoted: true,
    identityRejoined: ownerIdentity,
    noAutomaticRecapture: true,
    locksReleasedAfterOwnerPageClose: true,
    competitorReceiptWritesBeforeHandover: 0,
    promotedReceiptWrites: expectedWrites,
    ownerReceiptWrites: 1,
    ownerLastObservedIo: beforeClose.ownerIo,
    promotedIo,
    afterReleaseSegments: recovered.segments.length,
    partial: true,
    rawBytesAndMtimeStable: true,
    duplicateIdentityBlocked: true,
    secondTabClosed: false,
    browserReceiptSwap: {
      path: swapPath,
      observedBeforeClose: !!swap,
      retainedAfterOwnerClose: after.some((f) => f.path === swapPath),
      canonicalBytesVerified: !!swap,
    },
    state,
  };
  save(path.join(caseRoot, "handover-result.json"), result);
  return result;
}
async function heldBoundary(browser) {
  let held;
  await until(async () => {
    if (browser.gateError) throw Error(browser.gateError);
    for (const [id, entry] of browser.workerSessions) {
      await entry.job;
      const r = await browser
        .call(
          "Runtime.evaluate",
          { expression: "globalThis.__boundary??null", returnByValue: true },
          id,
        )
        .catch(() => null);
      if (r?.result?.value) {
        held = { ...r.result.value, sessionId: id, target: entry.info };
        return true;
      }
    }
    return false;
  }, "Real recorder worker reached selected boundary");
  return held;
}
async function raw(browser, id, owner) {
  return browser.act(`for(let attempt=0;;attempt++){try{const base=await s.store.participant(${JSON.stringify(id)},${JSON.stringify(owner)}),files=[];let total=0;
    async function walk(dir,prefix=''){for await(const e of dir.values()){const name=prefix+e.name;if(e.kind==='directory')await walk(await dir.getDirectoryHandle(e.name),name+'/');else{const f=await(await dir.getFileHandle(e.name)).getFile(),b=new Uint8Array(await f.arrayBuffer());if(files.length>=100||b.length>16777216||(total+=b.length)>67108864)throw Error('Fixture budget');let text='';for(let n=0;n<b.length;n+=16384)text+=String.fromCharCode(...b.subarray(n,n+16384));files.push({path:name,bytes:b.length,base64:btoa(text),lastModified:f.lastModified});}}}await walk(base);return files.sort((a,b)=>a.path.localeCompare(b.path));
    }catch(error){if(attempt>=5||!['NotFoundError','NotReadableError'].includes(error.name))throw error;await new Promise(resolve=>setTimeout(resolve,100));}}`);
}
function preserveRaw(caseRoot, files, label = "pre-interruption") {
  const folder = path.join(caseRoot, label + "-source");
  fs.mkdirSync(folder);
  const pins = [];
  for (const f of files) {
    assert(!f.path.split("/").some((p) => !p || p === "." || p === ".."));
    const dst = path.resolve(folder, f.path);
    assert(dst.startsWith(folder + path.sep));
    fs.mkdirSync(path.dirname(dst), { recursive: true });
    const bytes = Buffer.from(f.base64, "base64");
    assert.equal(bytes.length, f.bytes);
    fs.writeFileSync(dst, bytes, { flag: "wx" });
    pins.push({
      ...pin(dst),
      sourcePath: f.path,
      lastModified: f.lastModified,
    });
  }
  save(path.join(caseRoot, label + "-layout.json"), pins);
  return pins;
}
async function prepare(browser) {
  await browser.act(
    `await s.capture.synthetic();for(const kind of ['audio','video']){const keep=s.capture.sources.find(x=>x.kind===kind&&x.synthetic);for(const source of s.capture.sources.filter(x=>x.kind===kind&&x!==keep))s.capture.remove(source.id);}s.invalidate();s.syncDialog=false;s.changed();`,
  );
  await browser.wait(
    "s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))&&!s.busy",
    "Generated sources ready",
  );
}
async function identity(browser) {
  return browser.read(
    "({roomId:s.room.credentials.roomId,participantId:s.room.credentials.participantId,folder:s.store.root.name})",
  );
}
async function inventory(browser, id, owner) {
  return browser.read(
    `s.library.find(i=>i.recording.recordingId===${JSON.stringify(id)}&&i.recording.participantId===${JSON.stringify(owner)})`,
  );
}
try {
  const backend = await freePort(),
    frontend = await freePort(),
    origin = `http://127.0.0.1:${frontend}`;
  const serverRoot = path.join(root, "coordinator");
  fs.mkdirSync(serverRoot);
  fs.writeFileSync(path.join(serverRoot, ".env"), "", { flag: "wx" });
  const env = {
    ...process.env,
    HOST: "127.0.0.1",
    PORT: String(backend),
    PUBLIC_ORIGIN: origin,
    NODE_ENV: "development",
    ROOM_SIGNING_SECRET: randomUUID() + randomUUID(),
    TURN_ENABLED: "false",
    TURN_URLS: "",
    TURN_SHARED_SECRET: "",
    ICE_TRANSPORT_POLICY: "all",
    TELEMETRY_DIR: "",
    CLIENT_DIR: path.join(serverRoot, "empty"),
    MAX_PARTICIPANTS: "4",
  };
  const server = launch(
    path.resolve(config.server.path),
    [],
    serverRoot,
    env,
    "coordinator",
  );
  await ready(`http://127.0.0.1:${backend}/healthz`, server);
  const vite = launch(
    process.execPath,
    [
      "node_modules/vite/bin/vite.js",
      "--config",
      "apps/client/vite.config.ts",
      "--host",
      "127.0.0.1",
      "--port",
      String(frontend),
      "--strictPort",
    ],
    process.cwd(),
    env,
    "vite",
  );
  await ready(origin, vite);
  const specifications = [
    {
      role: "host",
      kind: "audio",
      stage: "after-media",
      repairStage: "before-close",
    },
    {
      role: "guest",
      kind: "video",
      stage: "after-media",
      repairStage: "before-close",
    },
    {
      role: "host",
      kind: "video",
      stage: "after-media",
      repairStage: "after-close",
    },
    {
      role: "guest",
      kind: "audio",
      stage: "after-media",
      repairStage: "after-close",
    },
  ];
  for (const spec of concurrentRepair
    ? [specifications[0], specifications[2]]
    : specifications) {
    if (concurrentRepair && spec.kind === "video") spec.role = "guest";
    const caseRoot = path.join(
      root,
      `${cases.length}-${spec.role}-${spec.kind}-${spec.repairStage}`,
    );
    fs.mkdirSync(caseRoot);
    console.log(JSON.stringify({ phase: "prepare", ...spec }));
    const host = new TestBrowser(path.join(caseRoot, "host")),
      guest = new TestBrowser(path.join(caseRoot, "guest"));
    browsers.push(host, guest);
    for (const [browser, name] of [
      [host, "SyntheticHost"],
      [guest, "SyntheticGuest"],
    ]) {
      fs.mkdirSync(browser.profile);
      await startBrowser(browser);
      await browser.open(origin);
      await browser.act(
        `s.setName(${JSON.stringify(name)});await s.diagnosticStorage();`,
      );
      await prepare(browser);
    }
    await host.act("s.roomName='SegmentBoundary';await s.createRoom();");
    await host.wait("s.room.connected", "Host joined");
    const invitation = await host.read("s.room.credentials.inviteToken");
    await guest.act(
      `s.invite=${JSON.stringify(invitation)};await s.joinRoom();`,
    );
    await guest.wait("s.room.connected", "Guest joined");
    await host.act("await s.setQuality('720');");
    const broken = spec.role === "host" ? host : guest,
      identities = [await identity(host), await identity(guest)],
      links = [
        await host.read("location.href"),
        await guest.read("location.href"),
      ];
    await gateWorkers(broken, spec.kind, spec.stage);
    await host.wait(
      "s.room.state?.peers.length===2&&s.room.state.peers.every(p=>p.ready)&&!s.startBlocked",
      "Both peers ready",
    );
    await host.act("await s.record();");
    await broken.wait(
      "s.recording?.status.sources.length===2&&s.recording.status.sources.every(t=>t.segments>0)",
      "Prior receipt-backed media in both tracks",
    );
    const id = await broken.read("s.recording.meta.recordingId"),
      owner = (await identity(broken)).participantId,
      boundary = await heldBoundary(broken);
    const before = await raw(broken, id, owner),
      pins = preserveRaw(caseRoot, before);
    const pending = before
      .filter((f) => f.bytes > 0 && /000001_\d+us\.pending\.json$/.test(f.path))
      .map((f) => ({
        path: f.path,
        data: JSON.parse(Buffer.from(f.base64, "base64").toString("utf8")),
      }))
      .find((f) =>
        f.data.fileName.endsWith(spec.kind === "audio" ? ".wav" : ".mp4"),
      );
    assert(pending);
    const candidate = pending.data,
      mediaPath = pending.path.replace(
        /\.pending\.json$/,
        spec.kind === "audio" ? ".wav" : ".mp4",
      ),
      media = before.find((f) => f.path === mediaPath),
      receiptPath = pending.path.replace(/\.pending\.json$/, ".segment.json");
    assert(media);
    assert(!before.some((f) => f.path === receiptPath));
    if (spec.stage === "after-media") {
      assert.equal(media.bytes, candidate.byteLength);
      assert.equal(
        digest(Buffer.from(media.base64, "base64")),
        candidate.sha256,
      );
    } else assert.equal(media.bytes, 0);
    const activeScan = await broken.read(
      `await s.store.scan(${JSON.stringify(id)},${JSON.stringify(owner)})`,
    );
    assert(
      !activeScan.segments.some(
        (s) => s.trackId === candidate.trackId && s.sequence === 1,
      ),
      "A scan cannot confirm a locked live transaction",
    );
    const prior = activeScan.segments;
    assert(prior.length >= 2);
    assert.deepEqual(broken.failures, []);
    const abort = await closeBrowser(broken, true, caseRoot);
    console.log(
      JSON.stringify({
        phase: "aborted",
        ...spec,
        candidateBytes: media.bytes,
      }),
    );
    const recoveryAbortRoot = path.join(caseRoot, "repair-interruption");
    fs.mkdirSync(recoveryAbortRoot);
    await startBrowser(broken);
    await openWithRepairGate(
      broken,
      links[spec.role === "host" ? 0 : 1],
      path.basename(receiptPath),
      candidate.epochId,
      spec.repairStage,
    );
    await broken.wait(
      "!!globalThis.__repairBoundary&&s.room.connected&&s.room.state?.peers.find(p=>p.id===s.room.credentials.participantId)?.recording?.state==='partial'",
      "Normal resume scan reaches actual repair receipt close",
    );
    assert.equal(await broken.read("globalThis.__repairGateError??null"), null);
    assert.equal(await broken.read("s.storageKind"), "diagnostic");
    assert.deepEqual(
      await identity(broken),
      identities[spec.role === "host" ? 0 : 1],
    );
    const repairBoundary = await broken.read("globalThis.__repairBoundary"),
      duringRepair = await raw(broken, id, owner),
      repairPins = preserveRaw(caseRoot, duringRepair, "during-repair");
    for (const file of before.filter((f) => f.bytes > 0))
      assert.equal(
        duringRepair.find((f) => f.path === file.path)?.base64,
        file.base64,
        "Originals stay unchanged while repair close is pending",
      );
    const heldReceipt = duringRepair.find((f) => f.path === receiptPath);
    assert(heldReceipt);
    if (spec.repairStage === "before-close") assert.equal(heldReceipt.bytes, 0);
    else
      assert.deepEqual(
        JSON.parse(Buffer.from(heldReceipt.base64, "base64").toString("utf8")),
        candidate,
      );
    const repairUi = await broken.read(
      "({notice:s.notice,peer:s.room.state.peers.find(p=>p.id===s.room.credentials.participantId)?.recording,busy:s.busy,recording:s.recording===null,pending:s.pendingStart,library:s.library.map(i=>({id:i.recording.recordingId,complete:i.complete,segments:i.segments.length}))})",
    );
    save(path.join(caseRoot, "during-repair-ui.json"), repairUi);
    assert(repairUi.recording && !repairUi.pending);
    assert.equal(repairUi.peer?.state, "partial");
    assert.equal(repairUi.peer?.recordingId, id);
    assert(!repairUi.library.some((i) => i.id === id && i.complete));
    let competing = null,
      repairAbort = null;
    if (concurrentRepair) {
      competing = await competeDuringRepair(
        broken,
        links[spec.role === "host" ? 0 : 1],
        candidate,
        receiptPath,
        duringRepair,
        caseRoot,
      );
      console.log(
        JSON.stringify({
          phase: "concurrent-repair-settled",
          ...spec,
          competitorWrites:
            competing.competitorReceiptWrites ??
            competing.competitorReceiptWritesBeforeHandover,
          ownerWrites: competing.ownerReceiptWrites,
        }),
      );
    } else {
      repairAbort = await closeBrowser(broken, true, recoveryAbortRoot);
      console.log(
        JSON.stringify({
          phase: "repair-aborted",
          ...spec,
          receiptBytes: heldReceipt.bytes,
        }),
      );
      await startBrowser(broken);
      await broken.open(links[spec.role === "host" ? 0 : 1]);
    }
    await broken.wait(
      "s.room.connected&&!!s.store&&!s.busy&&!s.recording&&!s.pendingStart",
      "Saved room/root reopens without capture",
    );
    assert.deepEqual(
      await identity(broken),
      identities[spec.role === "host" ? 0 : 1],
    );
    const restored = await broken.read(
      "({notice:s.notice,peer:s.room.state.peers.find(p=>p.id===s.room.credentials.participantId)?.recording,recording:s.recording===null,pending:s.pendingStart})",
    );
    save(path.join(caseRoot, "restored-ui.json"), restored);
    // The first reload already published partial status. A later welcome keeps
    // that status and its per-source warnings; it need not repeat the toast.
    assert.equal(restored.peer?.state, "partial");
    assert.equal(restored.peer?.recordingId, id);
    assert(
      restored.peer.sources.some((source) =>
        source.warning?.includes("unterbrochen"),
      ),
    );
    assert(restored.recording && !restored.pending);
    await host.act("await s.record();");
    for (const browser of [host, guest])
      await browser.wait(
        "!s.recording&&!s.pendingStart&&!s.groupRecording&&!s.busy",
        "Companion finalized normally",
      );
    await broken.act("await s.scan();");
    const recovered = await inventory(broken, id, owner);
    assert(recovered && !recovered.complete && recovered.issues.length > 0);
    for (const s of prior)
      assert.deepEqual(
        recovered.segments.find(
          (t) =>
            t.trackId === s.trackId &&
            t.epochId === s.epochId &&
            t.sequence === s.sequence,
        ),
        s,
      );
    const recoveredCandidate = recovered.segments.find(
      (s) =>
        s.trackId === candidate.trackId &&
        s.epochId === candidate.epochId &&
        s.sequence === 1,
    );
    if (spec.stage === "after-media")
      assert.deepEqual(recoveredCandidate, candidate);
    else assert.equal(recoveredCandidate, undefined);
    console.log(
      JSON.stringify({
        phase: "recovered",
        ...spec,
        verified: recovered.segments.length,
        candidateRecovered: !!recoveredCandidate,
      }),
    );
    const after = await raw(broken, id, owner);
    for (const f of before.filter((f) => f.bytes > 0))
      assert.equal(
        after.find((g) => g.path === f.path)?.base64,
        f.base64,
        "Every pre-interruption original stays byte-identical",
      );
    await host.wait(
      `!s.busy&&!s.uploadPending&&!s.exportPending&&!s.archiveWriting&&s.library.some(i=>i.recording.recordingId===${JSON.stringify(id)}&&i.recording.participantId===${JSON.stringify(owner)}&&i.archive)`,
      "Verified host archive/transfer",
      90000,
    );
    await host.act(
      `await s.exportAll({recordingId:${JSON.stringify(id)}});await s.exportAll({recordingId:${JSON.stringify(id)}});`,
    );
    const archived = await inventory(host, id, owner);
    assert(archived.archive && !archived.complete);
    for (const s of recovered.segments)
      assert(
        archived.segments.some((t) => JSON.stringify(t) === JSON.stringify(s)),
      );
    const transfers = await guest.read(
      `[...s.transfer.transfers.values()].filter(t=>t.recording.recordingId===${JSON.stringify(id)}).map(t=>({id:t.id,state:t.state,direction:t.direction}))`,
    );
    assert(transfers.some((t) => t.state === "done" && t.direction === "send"));
    const repeatBefore = await raw(broken, id, owner);
    await broken.act(`const methods=['housekeeping','list','sessions'],saved=new Map();
      for(const name of methods){const fn=s.store[name];saved.set(name,fn);s.store[name]=async function(...args){try{return await fn.apply(this,args);}catch(error){throw new Error(name+': '+error.name+': '+error.message,{cause:error});}};}
      try{await s.scan();await s.scan();}finally{for(const[name,fn]of saved)s.store[name]=fn;}`);
    const repeatAfter = await raw(broken, id, owner);
    assert.deepEqual(repeatAfter, repeatBefore);
    const normalClose = await closeBrowser(broken);
    await startBrowser(broken);
    await broken.open(links[spec.role === "host" ? 0 : 1]);
    await broken.wait(
      "s.room.connected&&!!s.store&&!s.busy&&!s.recording&&!s.pendingStart",
      "Second process restore after transfer/export",
    );
    assert.deepEqual(
      await identity(broken),
      identities[spec.role === "host" ? 0 : 1],
    );
    await broken.act("await s.scan();");
    const reopened = await inventory(broken, id, owner);
    assert(reopened && !reopened.complete);
    for (const s of recovered.segments)
      assert(
        reopened.segments.some((t) => JSON.stringify(t) === JSON.stringify(s)),
      );
    assert.deepEqual(await raw(broken, id, owner), repeatBefore);
    assert.deepEqual(host.failures, []);
    assert.deepEqual(guest.failures, []);
    const exits = [await closeBrowser(host), await closeBrowser(guest)];
    await verifyNormalCloses();
    const result = {
      ...spec,
      caseRoot,
      recordingId: id,
      owner,
      boundary,
      preInterruptionPins: pins,
      duringRepairPins: repairPins,
      repairBoundary,
      repairUi,
      restoredUi: restored,
      repairAbort,
      competing,
      nativeFolderOrPermissionProof: false,
      candidate,
      priorReceiptBackedSegments: prior.length,
      recoveredCandidate: !!recoveredCandidate,
      verifiedSegments: recovered.segments.length,
      complete: recovered.complete,
      coverageVerified: recovered.coverageVerified ?? false,
      issues: recovered.issues,
      allPriorBytesPreserved: true,
      activeWriterNotConfirmed: true,
      noAutomaticRecapture: true,
      actualRtcTransferDone: transfers,
      normalRepeatedExport: true,
      repeatedScansByteAndMtimeStable: true,
      secondProcessIdentityAndBytesStable: true,
      abort,
      normalClose,
      exits,
    };
    save(path.join(caseRoot, "result.json"), result);
    cases.push(result);
    console.log(
      JSON.stringify({
        case: cases.length,
        ...spec,
        prior: prior.length,
        verified: recovered.segments.length,
        repaired: !!recoveredCandidate,
      }),
    );
  }
} catch (e) {
  error = String(e.stack ?? e);
  console.error(error);
  process.exitCode = 1;
} finally {
  const cleanup = [];
  for (const browser of browsers)
    try {
      const exit = await closeBrowser(browser);
      if (exit) cleanup.push(exit);
    } catch (e) {
      cleanup.push({ error: String(e) });
      error ??= String(e);
      process.exitCode = 1;
    }
  const serviceExits = [];
  try {
    await verifyNormalCloses();
  } catch (e) {
    cleanup.push({ error: String(e) });
    error ??= String(e);
    process.exitCode = 1;
  }
  for (const child of children.reverse()) {
    if (child.exitCode === null && child.signalCode === null) child.kill();
    serviceExits.push(await child.done);
  }
  save(path.join(root, "result.json"), {
    atUtc: new Date().toISOString(),
    elapsedMs: Date.now() - started,
    config,
    caseCount: cases.length,
    cases,
    plannedAborts,
    cleanup,
    serviceExits,
    error: error ?? null,
    attachments: [],
    physicalDeviceOrThermalProof: false,
    productionRecorderAndStore: true,
    nativeFolderOrPermissionProof: false,
    actualOsSuspendOrPowerLossProof: false,
    concurrentRepair,
    closeRepairTab,
  });
  console.log(
    JSON.stringify({
      root,
      cases: cases.length,
      plannedAborts: plannedAborts.length,
      error: error ?? null,
    }),
  );
}
