// Isolated production benchmark. The only build instrumentation exposes the
// existing runtime and an OPFS fixture to CDP; it is absent from release builds.
// Fake browser cameras/microphones are mandatory. No user profiles/media.
import assert from "node:assert/strict";
import { execFile, spawn, spawnSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { once } from "node:events";
import fs from "node:fs";
import { mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import os from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { promisify } from "node:util";
import { build } from "vite";
import { TestBrowser } from "./browser-test-driver.mjs";
import { PerformanceDiagnostics } from "./performance-diagnostics.mjs";
import {
  storageMetricsPlugin,
  storageSnapshots,
  archiveManifestExpression,
} from "./performance-storage-metrics.mjs";

// A configuration pins the coordinator and declares a never-used run root.
// No target/debug assumption or shared build/profile/output directory is used.
assert(process.argv[2], "Supply a benchmark JSON configuration");
assert.equal(
  process.env.NODE_ENV,
  "production",
  "Benchmark client build must use production semantics",
);
const config = JSON.parse(await readFile(process.argv[2], "utf8"));
const journalMode = config.mode === "journal";
const storageMetrics = config.storageMetrics === true;
const seconds = Number(
  config.seconds ?? process.env.LOCALTAKE_PERF_SECONDS ?? 20,
);
const participants = Number(
  config.participants ?? process.env.LOCALTAKE_PERF_PEERS ?? 2,
);
const diagnostics =
  config.diagnostics === true || process.env.LOCALTAKE_PERF_DIAGNOSTICS === "1";
const mediaDiagnostics =
  diagnostics ||
  config.mediaDiagnostics === true ||
  storageMetrics ||
  process.env.LOCALTAKE_PERF_MEDIA === "1";
const ioTimeline =
  config.ioTimeline === true || process.env.LOCALTAKE_PERF_IO === "1";
const sampleMemory =
  config.sampleMemory ?? process.env.LOCALTAKE_PERF_MEMORY !== "0";
const economyVideo = process.env.LOCALTAKE_PERF_ECONOMY === "1";
const focused = process.env.LOCALTAKE_PERF_FOCUS === "1";
assert(
  !journalMode || (!diagnostics && !focused),
  "Journal baseline has fixed recording windows, without V8 profiles or live-profile changes",
);
assert(!focused || diagnostics, "Focused comparison requires diagnostics");
assert(
  !diagnostics || !economyVideo,
  "Comparison starts with standard live video",
);
assert(seconds >= 5 && seconds <= 60 && Number.isInteger(seconds));
assert(
  participants >= 2 && participants <= 4 && Number.isInteger(participants),
);
const root = resolve(config.root);
assert.equal(dirname(root), resolve("work"));
assert(basename(root).startsWith("performance-run-"));
assert(!fs.existsSync(root), "Benchmark root must be new");
const freeBytes = fs.statfsSync(".").bavail * fs.statfsSync(".").bsize;
assert(
  freeBytes >= 8 * 2 ** 30 && os.freemem() >= 2 * 2 ** 30,
  "Benchmark resource budget",
);
await mkdir(root);
const output = join(root, "result.json");
const clientDir = join(root, "client");
const serverRoot = join(root, "coordinator");
await mkdir(serverRoot);
await writeFile(join(serverRoot, ".env"), "", { flag: "wx" });
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const pin = (path) => ({
  path,
  bytes: fs.statSync(path).size,
  sha256: digest(fs.readFileSync(path)),
});
const check = (expected) => assert.deepEqual(pin(expected.path), expected);
check(config.server);
const instrumentationProof = [];
const browsers = [];
const normalCloses = [];
let server;
let serverDone;
let serverSpawnWindow;
let serverLogs;
let executionError;
const sourceHash = createHash("sha256");
for (const base of ["apps/client/src", "packages/protocol/src"])
  for (const name of (await readdir(base, { recursive: true })).sort()) {
    const path = join(base, name);
    if (/\.(ts|js|vue|css)$/.test(name))
      sourceHash.update(path).update(await readFile(path));
  }
const result = {
  startedAt: new Date().toISOString(),
  sourceSha256: sourceHash.digest("hex"),
  sourceExtensions: ["ts", "js", "vue", "css"],
  conditions: {
    platform: os.platform(),
    release: os.release(),
    cpu: os.cpus()[0]?.model,
    logicalProcessors: os.cpus().length,
    memoryGiB: os.totalmem() / 2 ** 30,
    build: "production with benchmark-only runtime/OPFS access",
    browser:
      "headless desktop Edge, GPU allowed; reported capabilities are authoritative",
    media:
      "browser fake camera/microphone, one of each per participant; no canvas generator",
    quality: "1080",
    participants,
    secondsPerWindow: seconds,
    initialWarmupSeconds: config.initialWarmupSeconds ?? 15,
    phaseWarmupSeconds: 2,
    viewport: { width: 412, height: 915, deviceScaleFactor: 1, mobile: true },
    backgroundTimerOverrides: false,
    diagnostics,
    mediaDiagnostics,
    ioTimeline,
    samplingIntervalMicroseconds: diagnostics ? 1000 : null,
    sampleProcessMemory: sampleMemory,
    initialEconomyVideo: economyVideo,
    focused,
    journalMode,
    storageMetrics,
    storageMetricsScope:
      "Build-only immutable jobs and settled open/write/close/readStableFile promises. Wall time includes scheduling, not CPU; overlapping worker sums are not elapsed time. Boundary snapshots across isolates are sequential. One final metrics message per worker when enabled.",
    liveAdaptation:
      diagnostics || config.fixedLiveQuality === true
        ? "fixed quality 0 for controlled comparison"
        : "normal",
    measuredTransferBytesPerSecond: focused || journalMode ? null : 128000,
    completionTransferRate:
      focused || journalMode
        ? "normal application rate throughout; no collection measurement window"
        : "normal application rate, restored after measured collection window",
    cpuMetric: "sum of CDP process CPU deltas / wall time; 1.0 = one core",
    memoryMetric:
      "renderer JS heap; Windows browser process private bytes and summed working sets (shared pages may be counted repeatedly)",
    notMeasured: [
      "physical Android",
      "battery",
      "temperature",
      "hardware capture cost",
      "real network",
    ],
  },
  samples: [],
  isolatedRun: {
    root,
    clientDir,
    serverRoot,
    emptyEnvironmentFile: true,
    server: config.server,
    diskFreeBefore: freeBytes,
  },
  instrumentationProof,
};
const sameLifetime = (a, b) =>
  a.processId === b.processId &&
  a.creationUtc === b.creationUtc &&
  a.executablePath?.toLowerCase() === b.executablePath?.toLowerCase();
function observe(child, profile = "", watch = []) {
  const args = [
    "-NoProfile",
    "-File",
    "scripts/native-owned-process-proof.ps1",
    "-TaskProcessId",
    String(child.pid),
  ];
  if (profile) args.push("-TaskExpectedProfilePath", profile);
  if (watch.length)
    args.push("-TaskWatchProcessIds", watch.map((p) => p.processId).join(","));
  const r = spawnSync(
    config.powershell ?? "C:/Users/Agent/.ivy/tools/powershell-7.6.5/pwsh.exe",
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
function guarded(child, window, binary, profile = "") {
  const first = observe(child, profile),
    birth = Date.parse(first.root?.creationUtc);
  assert(
    first.root &&
      first.root.processId === child.pid &&
      first.root.parentProcessId === process.pid,
  );
  assert.equal(
    resolve(first.root.executablePath).toLowerCase(),
    resolve(binary.path).toLowerCase(),
  );
  assert(birth >= window.before - 2000 && birth <= window.after + 2000);
  if (profile) {
    assert.equal(dirname(profile), root);
    assert(
      first.root.expectedProfileArgumentObserved &&
        child.spawnargs.includes("--user-data-dir=" + profile),
    );
  }
  check(binary);
  const immediatelyBefore = observe(child, profile);
  assert(sameLifetime(first.root, immediatelyBefore.root));
  return { first, immediatelyBefore, binary, spawnWindow: window };
}
async function verifyClosed(event, child, profile = "") {
  const end = Date.now() + 15000;
  do {
    event.after = observe(child, profile, event.first.observed);
    if (
      !event.first.observed.some((a) =>
        event.after.observed.some((b) => sameLifetime(a, b)),
      )
    ) {
      event.allObservedOwnedLifetimesGone = true;
      return;
    }
    await delay(150);
  } while (Date.now() < end);
  throw Error("Observed own process lifetime remains after close");
}
async function closeBrowser(browser) {
  if (!browser.child || browser.closedByBenchmark) return;
  assert.equal(
    browser.child.exitCode,
    null,
    "Unexpected browser root exit before normal close",
  );
  const event = guarded(
    browser.child,
    browser.spawnWindow,
    browser.binary,
    browser.profile,
  );
  event.method = "Browser.close";
  await browser.stop();
  event.exit = {
    code: browser.child.exitCode,
    signal: browser.child.signalCode,
  };
  assert.equal(event.exit.code, 0);
  browser.closedByBenchmark = true;
  normalCloses.push({ browser, event });
}
const stats = async (browser) => {
  const observerBefore = Date.now();
  const processes = (await browser.call("SystemInfo.getProcessInfo"))
    .processInfo;
  const metrics = (
    await browser.call("Performance.getMetrics", {}, browser.session)
  ).metrics;
  const state = await browser.read(`(async()=>({
    now:performance.now(), visibility:document.visibilityState,
    levels:globalThis.bench.levels, changes:globalThis.bench.changes,
    mutations:globalThis.bench.mutations, longTasks:globalThis.bench.longTasks,
    probes:globalThis.bench.probes, probing:s.probing,
    audioContext:s.capture.context?{state:s.capture.context.state,sampleRate:s.capture.context.sampleRate}:null,
    live:{paused:s.mesh.paused,economyVideo:s.mesh.economyVideo},
    senders:[...s.mesh.remotes.values()].flatMap(r=>Object.entries(r.senders).map(([kind,sender])=>({kind,hasTrack:!!sender.track,quality:r.stats.quality,encodings:sender.getParameters().encodings.map(e=>Object.fromEntries(['maxBitrate','maxFramerate','scaleResolutionDownBy'].filter(k=>e[k]!==undefined).map(k=>[k,e[k]])))}))),
    sources:s.capture.sources.map(x=>({kind:x.kind,settings:x.track.getSettings(),state:x.track.readyState})),
    videos:[...document.querySelectorAll('video')].map(v=>({width:v.videoWidth,height:v.videoHeight,paused:v.paused,frames:v.getVideoPlaybackQuality().totalVideoFrames,dropped:v.getVideoPlaybackQuality().droppedVideoFrames})),
    recorder:(s.recording||s.lastRecording)?.status,
    recorderPerformance:[...(s.recording||s.lastRecording)?.performance?.values()||[]],
    ioTimeline:bench.ioTimeline,
    storagePage:globalThis.__localtakeBenchmarkIo?.snapshot() ?? null,
    pending:s.sync.status.pending, exporting:s.archiveWriting, transfers:[...s.transfer.transfers.values()].map(t=>({direction:t.direction,state:t.state,bytes:t.bytes,total:t.total})),
    rtc:await Promise.all([...s.mesh.remotes.values()].map(async remote=>{
      const report=await remote.pc.getStats();return [...report.values()].filter(x=>['outbound-rtp','inbound-rtp'].includes(x.type)).map(x=>Object.fromEntries(['type','kind','framesEncoded','framesDecoded','framesPerSecond','frameWidth','frameHeight','bytesSent','bytesReceived','totalEncodeTime','totalDecodeTime','encoderImplementation','decoderImplementation','powerEfficientEncoder','powerEfficientDecoder','qualityLimitationReason'].filter(k=>x[k]!==undefined).map(k=>[k,x[k]])));
    }))
  }))()`);
  // Fake device IDs/settings are not useful in shared benchmark summaries.
  for (const source of state.sources)
    for (const key of ["deviceId", "groupId"]) delete source.settings[key];
  const storageWorkers = storageMetrics ? await storageSnapshots(browser) : [];
  return {
    processes,
    metrics: Object.fromEntries(metrics.map((x) => [x.name, x.value])),
    state,
    diagnostics: browser.diagnostics?.snapshot(),
    storageWorkers,
    observerWallMs: Date.now() - observerBefore,
  };
};
const measure = async (phase, active = browsers) => {
  console.log("Measuring " + phase);
  await delay(2000);
  const profiled = diagnostics && phase.startsWith("recording");
  if (profiled)
    await Promise.all(active.map((b) => b.diagnostics.startProfiles()));
  const before = await Promise.all(active.map(stats));
  const systemBefore = os.cpus();
  const memoryBefore = os.freemem();
  await delay(seconds * 1000);
  const after = await Promise.all(active.map(stats));
  const systemAfter = os.cpus();
  const memoryAfter = os.freemem();
  const cpuDeltas = systemAfter.map(({ times }, i) =>
    Object.fromEntries(
      Object.entries(times).map(([key, value]) => [
        key,
        Math.max(0, value - systemBefore[i].times[key]),
      ]),
    ),
  );
  const totalCpuMs = cpuDeltas.reduce(
    (sum, times) =>
      sum +
      Object.entries(times).reduce(
        (n, [key, value]) =>
          n + (process.platform === "win32" && key === "irq" ? 0 : value),
        0,
      ),
    0,
  );
  const idleCpuMs = cpuDeltas.reduce((sum, times) => sum + times.idle, 0);
  const profiles = profiled
    ? await Promise.all(active.map((b) => b.diagnostics.stopProfiles()))
    : [];
  // Sample process memory after the CPU window, keeping sampler CPU outside it.
  const memory = await Promise.all(
    after.map(async (end) => {
      if (!sampleMemory || process.platform !== "win32") return null;
      const ids = end.processes
        .map((p) => p.id)
        .filter((id) => Number.isInteger(id) && id > 0)
        .join(",");
      try {
        const { stdout } = await promisify(execFile)(
          process.env.LOCALTAKE_POWERSHELL || "powershell.exe",
          [
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            `$items=@(Get-Process -Id ${ids} -ErrorAction SilentlyContinue);[pscustomobject]@{Processes=$items.Count;PrivateMiB=($items|Measure-Object PrivateMemorySize64 -Sum).Sum/1MB;WorkingSetMiB=($items|Measure-Object WorkingSet64 -Sum).Sum/1MB}|ConvertTo-Json -Compress`,
          ],
          { windowsHide: true, timeout: 10000 },
        );
        return JSON.parse(stdout);
      } catch (error) {
        return {
          available: false,
          reason: error.killed
            ? "memory sampler timeout"
            : error.code || error.name,
        };
      }
    }),
  );
  const sample = {
    phase,
    participants: active.length,
    system: {
      // Whole-host contention, including services outside this benchmark.
      busyCores: systemAfter.length * (1 - idleCpuMs / totalCpuMs),
      freeMemoryMiB: {
        before: memoryBefore / 2 ** 20,
        after: memoryAfter / 2 ** 20,
      },
    },
    browsers: after.map((end, i) => {
      const start = before[i];
      const duration = (end.state.now - start.state.now) / 1000;
      const old = new Map(start.processes.map((p) => [p.id, p.cpuTime]));
      const current = new Set(end.processes.map((p) => p.id));
      const cpuByType = {};
      for (const process of end.processes)
        cpuByType[process.type] =
          (cpuByType[process.type] ?? 0) +
          Math.max(0, process.cpuTime - (old.get(process.id) ?? 0)) / duration;
      return {
        wallSeconds: duration,
        cpuCores:
          end.processes.reduce(
            (n, p) => n + Math.max(0, p.cpuTime - (old.get(p.id) ?? 0)),
            0,
          ) / duration,
        cpuByType,
        processCount: end.processes.length,
        memory: memory[i],
        exitedProcesses: start.processes.filter((p) => !current.has(p.id))
          .length,
        exitedProcessTypes: start.processes
          .filter((p) => !current.has(p.id))
          .map((p) => p.type),
        processCpu: { before: start.processes, after: end.processes },
        jsHeapMiB: end.metrics.JSHeapUsedSize / 2 ** 20,
        taskSeconds: end.metrics.TaskDuration - start.metrics.TaskDuration,
        scriptSeconds:
          end.metrics.ScriptDuration - start.metrics.ScriptDuration,
        layoutCount: end.metrics.LayoutCount - start.metrics.LayoutCount,
        levelPolls: end.state.levels - start.state.levels,
        runtimeChanges: end.state.changes - start.state.changes,
        domMutations: end.state.mutations - start.state.mutations,
        longTasks: end.state.longTasks - start.state.longTasks,
        diagnostics: end.diagnostics,
        storageWorkers: {
          before: start.storageWorkers,
          after: end.storageWorkers,
        },
        boundaryObserverWallMs: {
          before: start.observerWallMs,
          after: end.observerWallMs,
        },
        profiles: profiles[i],
        start: start.state,
        end: end.state,
      };
    }),
  };
  result.samples.push(sample);
  await writeFile(output, JSON.stringify(result, null, 2) + "\n");
  console.log(
    JSON.stringify({
      phase,
      browsers: sample.browsers.map(
        ({ cpuCores, jsHeapMiB, levelPolls, domMutations, longTasks }) => ({
          cpuCores,
          jsHeapMiB,
          levelPolls,
          domMutations,
          longTasks,
        }),
      ),
    }),
  );
  if (phase.startsWith("recording"))
    for (const [index, { end }] of sample.browsers.entries()) {
      const failures = end.recorder?.sources.filter((s) => s.error) || [];
      assert.equal(
        failures.length,
        0,
        `Participant ${index + 1} original recorder failed: ${failures.map((s) => s.error).join("; ")}`,
      );
    }
};
try {
  await mkdir(resolve("work"), { recursive: true });
  const buildStarted = Date.now();
  await build({
    configFile: "apps/client/vite.config.ts",
    build: { outDir: clientDir, emptyOutDir: false },
    worker: {
      plugins: () => [
        storageMetricsPlugin(storageMetrics, instrumentationProof),
      ],
    },
    plugins: [
      storageMetricsPlugin(storageMetrics, instrumentationProof),
      {
        name: "localtake-benchmark-access",
        transform(code, id) {
          if (!id.replaceAll("\\", "/").endsWith("/apps/client/src/main.ts"))
            return;
          return (
            code +
            `\nimport {studio as benchStudio} from './core/runtime.js';
        import {LocalStore as BenchStore} from './storage/store.js';
        globalThis.__localtakeBenchmark=benchStudio;
        globalThis.__localtakeBenchmarkBuild={dev:import.meta.env.DEV,prod:import.meta.env.PROD,mode:import.meta.env.MODE};
        globalThis.__localtakeBenchmarkStorage=async()=>{
          const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('benchmark',{create:true});
          globalThis.__localtakeBenchmarkRoot=root;
          const store=new BenchStore(root);await store.preflight();benchStudio.selectStorage(store,'diagnostic');await benchStudio.scan();
        };`
          );
        },
      },
    ],
  });
  result.build = {
    elapsedMs: Date.now() - buildStarted,
    benchmarkInstrumentationOnly: true,
    files: (await readdir(clientDir, { recursive: true }))
      .filter((name) => fs.statSync(join(clientDir, name)).isFile())
      .sort()
      .map((name) => pin(join(clientDir, name))),
  };
  if (storageMetrics) {
    assert(instrumentationProof.some((p) => p.module === "storage/store.ts"));
    assert(instrumentationProof.some((p) => p.module === "recorder/worker.ts"));
  } else assert.equal(instrumentationProof.length, 0);
  const listener = createServer();
  await new Promise((resolve) => listener.listen(0, "127.0.0.1", resolve));
  const port = listener.address().port;
  await new Promise((resolve) => listener.close(resolve));
  const origin = `http://127.0.0.1:${port}`;
  check(config.server);
  serverLogs = {
    stdout: join(serverRoot, "stdout.log"),
    stderr: join(serverRoot, "stderr.log"),
  };
  const out = fs.openSync(serverLogs.stdout, "wx"),
    err = fs.openSync(serverLogs.stderr, "wx");
  serverSpawnWindow = { before: Date.now() };
  server = spawn(resolve(config.server.path), [], {
    windowsHide: true,
    cwd: serverRoot,
    stdio: ["ignore", out, err],
    env: {
      ...process.env,
      NODE_ENV: "development",
      HOST: "127.0.0.1",
      PORT: String(port),
      PUBLIC_ORIGIN: origin,
      ROOM_SIGNING_SECRET: randomBytes(32).toString("hex"),
      TURN_ENABLED: "false",
      TURN_URLS: "",
      TURN_SHARED_SECRET: "",
      ICE_TRANSPORT_POLICY: "all",
      TELEMETRY_DIR: "",
      MAX_PARTICIPANTS: "4",
      CLIENT_DIR: clientDir,
    },
  });
  serverSpawnWindow.after = Date.now();
  serverDone = new Promise((resolve) =>
    server.once("close", (code, signal) => {
      fs.closeSync(out);
      fs.closeSync(err);
      resolve({ code, signal });
    }),
  );
  server.on("error", (error) => {
    server.spawnError = String(error);
  });
  for (let tries = 0; ; tries++) {
    try {
      if (
        (
          await fetch(origin + "/healthz", {
            signal: AbortSignal.timeout(1000),
          })
        ).ok
      )
        break;
    } catch {}
    if (tries > 100 || server.exitCode !== null || server.spawnError)
      throw new Error(
        "Own benchmark coordinator unavailable; see retained local logs",
      );
    await delay(200);
  }
  result.serverOwnershipAtReadiness = guarded(server, serverSpawnWindow, {
    ...config.server,
    path: resolve(config.server.path),
  });
  for (let i = 0; i < participants; i++) {
    const profile = join(root, String(i));
    await mkdir(profile);
    const browser = new TestBrowser(profile, {
      gpu: true,
      normalTimers: true,
      binding: "globalThis.__localtakeBenchmark",
    });
    browsers.push(browser);
    browser.spawnWindow = { before: Date.now() };
    try {
      await browser.start();
    } finally {
      browser.spawnWindow.after = Date.now();
      if (browser.child) browser.binary = pin(browser.child.spawnfile);
    }
    await browser.call("Target.getTargets");
    await browser.open(origin);
    const compiledFlags = await browser.read(
      "globalThis.__localtakeBenchmarkBuild",
    );
    assert.deepEqual(compiledFlags, {
      dev: false,
      prod: true,
      mode: "production",
    });
    (result.build.compiledFlags ??= []).push(compiledFlags);
    if (mediaDiagnostics) {
      browser.diagnostics = new PerformanceDiagnostics(browser);
      await browser.diagnostics.enable();
    }
    await browser.call(
      "Emulation.setDeviceMetricsOverride",
      result.conditions.viewport,
      browser.session,
    );
    await browser.call("Performance.enable", {}, browser.session);
    await browser.act(`globalThis.bench={levels:0,changes:0,mutations:0,longTasks:0,probes:0,ioTimeline:[]};
      const levels=s.capture.levels.bind(s.capture);s.capture.levels=()=>{bench.levels++;return levels();};
      s.addEventListener('change',()=>bench.changes++);
      const probe=s.probe.bind(s);s.probe=()=>{bench.probes++;return probe();};
      new MutationObserver(entries=>bench.mutations+=entries.length).observe(document.body,{attributes:true,childList:true,subtree:true,characterData:true});
      new PerformanceObserver(list=>bench.longTasks+=list.getEntries().length).observe({type:'longtask',buffered:false});
      if(${ioTimeline}) setInterval(()=>{
        const session=s.recording;if(!session)return;
        bench.ioTimeline.push({now:performance.now(),elapsed:session.elapsedSeconds,sources:session.status.sources.map(x=>({
          kind:x.kind,state:x.state,captured:x.capturedSeconds,saved:x.savedSeconds,error:x.error,
          performance:session.performance.get(x.trackId)
        }))});
        if(bench.ioTimeline.length>180)bench.ioTimeline.shift();
      },1000);
      s.setName('Benchmark '+${i + 1});`);
  }
  const host = browsers[0];
  result.browserVersion = host.version;
  const gpu = (await host.call("SystemInfo.getInfo")).gpu;
  result.gpu = {
    devices: gpu.devices,
    featureStatus: gpu.featureStatus,
    videoEncoding: gpu.videoEncoding,
    videoDecoding: gpu.videoDecoding,
  };
  await delay(result.conditions.initialWarmupSeconds * 1000);
  if (!focused && !journalMode) await measure("idle", [host]);
  for (const [index, browser] of browsers.entries()) {
    console.log(`Preparing synthetic participant ${index + 1}`);
    await browser.act(
      "await s.setQuality('1080');await globalThis.__localtakeBenchmarkStorage();",
    );
    await browser.wait(
      "s.sources.length===2&&s.probePassed&&!s.probing&&(s.armed||(s.arm(true),s.armed))&&!s.busy",
      "Fake sources and storage ready",
    );
  }
  if (!focused && !journalMode) await measure("local-preview", [host]);
  await host.act("s.roomName='Performance';await s.createRoom();");
  await host.wait("s.room.connected", "Host joined");
  const invite = await host.read("s.room.credentials.inviteToken");
  for (const browser of browsers.slice(1)) {
    await browser.act(`s.invite=${JSON.stringify(invite)};await s.joinRoom();`);
    await browser.wait("s.room.connected", "Guest joined");
  }
  for (const browser of browsers)
    await browser.wait(
      `s.mesh.remotes.size===${participants - 1}&&[...s.mesh.remotes.values()].every(r=>r.connection==='connected')`,
      "Live mesh ready",
    );
  for (const browser of browsers) {
    if (diagnostics || config.fixedLiveQuality === true)
      await browser.act(`for(const remote of s.mesh.remotes.values()){
        remote.stats.quality=0;remote.lastAdapt=Infinity;await s.mesh.parameters(remote);
      }`);
    if (economyVideo) await browser.act("await s.mesh.setEconomyVideo(true);");
  }
  if (!focused && !journalMode) {
    await measure("live-lobby");
    for (const browser of browsers) await browser.act("await s.pauseLive();");
    await measure("live-paused");
    for (const browser of browsers) await browser.act("await s.pauseLive();");
  }
  await host.wait("!s.startBlocked", "All participants ready");
  await host.act("await s.record();");
  for (const browser of browsers)
    await browser.wait(
      "s.recording?.status.sources.length===2&&s.recording.status.sources.every(x=>x.segments>0)",
      "Durable original segments",
    );
  const recordingId = await host.read("s.recording.meta.recordingId");
  for (const browser of browsers)
    await browser.act(
      `globalThis.__localtakeBenchmarkRecordingId=${JSON.stringify(recordingId)};`,
    );
  if (journalMode) {
    const windows = config.recordingWindows ?? 2;
    assert(Number.isInteger(windows) && windows >= 1 && windows <= 3);
    for (let i = 0; i < windows; i++) await measure("recording-" + (i + 1));
  } else await measure("recording");
  if (diagnostics) {
    if (!focused) {
      for (const browser of browsers) await browser.act("await s.pauseLive();");
      await measure("recording-live-paused");
      for (const browser of browsers) await browser.act("await s.pauseLive();");
      await measure("recording-live-resumed");
    }
    for (const browser of browsers)
      await browser.act(`const button=[...document.querySelectorAll('button')].find(b=>b.textContent.trim()==='Live-Kamera sparsam senden');
        button.scrollIntoView({block:'center'});button.click();`);
    for (const browser of browsers)
      await browser.wait(
        "s.mesh.economyVideo&&[...s.mesh.remotes.values()].every(r=>r.senders.video?.getParameters().encodings[0].maxFramerate===15)",
        "Explicit economy camera choice applied",
      );
    await measure("recording-economy-video");
    const screenshot = await host.call(
      "Page.captureScreenshot",
      {},
      host.session,
    );
    await writeFile(
      output.replace(/\.json$/, "") + "-economy.png",
      Buffer.from(screenshot.data, "base64"),
    );
    for (const browser of browsers)
      await browser.act(
        `const button=[...document.querySelectorAll('button')].find(b=>b.textContent.trim()==='Live-Kamera sparsam senden');button.click();`,
      );
    for (const browser of browsers)
      await browser.wait(
        "!s.mesh.economyVideo&&[...s.mesh.remotes.values()].every(r=>r.senders.video?.getParameters().encodings[0].maxFramerate===30)",
        "Standard live camera restored",
      );
    await measure("recording-standard-video-restored");
  }
  result.confirmedPrefixes = await Promise.all(
    browsers.map((browser) =>
      browser.read(
        `s.store.scan(${JSON.stringify(recordingId)},s.recording.meta.participantId)`,
      ),
    ),
  );
  for (const prefix of result.confirmedPrefixes)
    assert(prefix.segments.length > 0);
  if (!focused && !journalMode)
    for (const browser of browsers.slice(1))
      await browser.act(
        "globalThis.originalTransferRate=s.transfer.bytesPerSecond;s.transfer.bytesPerSecond=()=>128000;",
      );
  await host.act("await s.record();");
  if (!focused && !journalMode) {
    await measure("collection-and-autoexport");
    for (const browser of browsers.slice(1))
      await browser.act(
        "s.transfer.bytesPerSecond=globalThis.originalTransferRate;",
      );
  }
  await host.wait(
    "!s.uploadPending&&!s.archiveFinalizing&&!s.busy",
    "Verified collection/export",
    120_000,
  );
  assert.equal(
    await host.read(
      `s.library.filter(i=>i.recording.recordingId===${JSON.stringify(recordingId)}&&i.complete).length`,
    ),
    participants,
    "Benchmark must retain complete originals for every participant",
  );
  result.completeOriginalInventories = participants;
  result.finalInventories = await host.read(
    `s.library.filter(i=>i.recording.recordingId===${JSON.stringify(recordingId)})`,
  );
  for (const prefix of result.confirmedPrefixes) {
    const final = result.finalInventories.find(
      (i) => i.recording.participantId === prefix.recording.participantId,
    );
    assert(final?.complete);
    for (const segment of prefix.segments)
      assert(
        final.segments.some(
          (s) => JSON.stringify(s) === JSON.stringify(segment),
        ),
        "Confirmed source prefix preserved through transfer/export",
      );
  }
  const archiveBefore = await host.read(`(${archiveManifestExpression})()`);
  for (let i = 0; i < 2; i++) {
    await host.act("await s.exportAll();await s.scan();");
    assert.deepEqual(
      await host.read(`(${archiveManifestExpression})()`),
      archiveBefore,
      "Repeated export payload bytes/chunks/mtimes stable",
    );
  }
  result.archiveManifest = archiveBefore;
  result.repeatedExports = 2;
  result.confirmedPrefixPreserved = true;
  result.rtcTransfers = await Promise.all(
    browsers.map((browser) =>
      browser.read(
        `[...s.transfer.transfers.values()].filter(t=>t.recording.recordingId===${JSON.stringify(recordingId)}).map(t=>({direction:t.direction,state:t.state,bytes:t.bytes,total:t.total}))`,
      ),
    ),
  );
  assert(
    result.rtcTransfers[0].filter(
      (t) => t.direction === "receive" && t.state === "done",
    ).length >=
      participants - 1,
  );
  for (const transfers of result.rtcTransfers.slice(1))
    assert(
      transfers.some(
        (t) =>
          t.direction === "send" && t.state === "done" && t.bytes === t.total,
      ),
    );
  result.finalRecorderMetrics = await Promise.all(
    browsers.map((b) =>
      b.read("[...(s.recording||s.lastRecording)?.performance.entries()||[]]"),
    ),
  );
  if (storageMetrics) {
    for (let i = 0; i < browsers.length; i++) {
      assert.equal(result.finalRecorderMetrics[i].length, 2);
      const inventory = result.finalInventories.find(
        (v) =>
          v.recording.participantId ===
          result.confirmedPrefixes[i].recording.participantId,
      );
      for (const [trackId, metrics] of result.finalRecorderMetrics[i]) {
        assert(metrics.benchmarkIo && !metrics.benchmarkIo.context.probe);
        const count = inventory.segments.filter(
          (s) => s.trackId === trackId,
        ).length;
        for (const kind of ["journal", "media", "receipt"]) {
          for (const operation of [
            "immutable",
            "open",
            "write",
            "close",
            "readback",
          ]) {
            const row = metrics.benchmarkIo.rows.find(
              (r) => r.kind === kind && r.operation === operation,
            );
            assert(
              row &&
                row.completed === count &&
                row.started === count &&
                row.failed === 0 &&
                row.active === 0,
              "Exactly one successful measured operation per confirmed segment: " +
                kind +
                "/" +
                operation,
            );
          }
        }
      }
    }
  }
  result.originalTracks = await host.read(
    `s.library.filter(i=>i.recording.recordingId===${JSON.stringify(recordingId)}).map(i=>i.tracks.map(t=>Object.fromEntries(['kind','codec','width','height','frameRate','bitrate','sampleRate','channels'].filter(k=>t[k]!==undefined).map(k=>[k,t[k]]))))`,
  );
  if (!focused && !journalMode) {
    await measure("settled-lobby");
    for (const browser of browsers) await browser.act("await s.pauseLive();");
    await measure("settled-paused");
  }
  result.finalResources = await Promise.all(browsers.map(stats));
  for (const browser of browsers) assert.deepEqual(browser.failures, []);
  result.unhandledOrCsp = 0;
  result.completedAt = new Date().toISOString();
  await writeFile(output, JSON.stringify(result, null, 2) + "\n");
  console.log("Saved benchmark: " + output);
} catch (error) {
  executionError = error;
  result.failedAt = new Date().toISOString();
  result.failure = error.message.slice(0, 1200);
  result.failureStates = await Promise.all(
    browsers.map(async (browser) => {
      try {
        return await browser.read(
          "({ioTimeline:bench.ioTimeline,recorder:(s.recording||s.lastRecording)?.status,performance:[...(s.recording||s.lastRecording)?.performance?.values()||[]],unhandledOrCsp:" +
            browser.failures.length +
            "})",
        );
      } catch {
        return { available: false };
      }
    }),
  );
  await writeFile(output, JSON.stringify(result, null, 2) + "\n");
  throw error;
} finally {
  const cleanupErrors = [];
  for (const browser of browsers) {
    try {
      await closeBrowser(browser);
    } catch (error) {
      cleanupErrors.push({ scope: "own browser close", error: String(error) });
    }
  }
  for (const { browser, event } of normalCloses) {
    try {
      await verifyClosed(event, browser.child, browser.profile);
    } catch (error) {
      cleanupErrors.push({
        scope: "own browser/helper lifetime",
        error: String(error),
      });
    }
  }
  result.browserCleanup = normalCloses.map((entry) => entry.event);
  if (server) {
    try {
      const binary = { ...config.server, path: resolve(config.server.path) };
      let event;
      if (
        server.exitCode === null &&
        server.signalCode === null &&
        !server.spawnError
      ) {
        event = guarded(server, serverSpawnWindow, binary);
        event.method =
          "ChildProcess.kill(SIGTERM), retained own coordinator handle only";
        assert(server.kill(), "Own coordinator accepted termination");
      }
      let timer;
      try {
        result.coordinatorExit = await Promise.race([
          serverDone,
          new Promise((_, reject) => {
            timer = setTimeout(
              () => reject(Error("Own coordinator exit timeout")),
              15000,
            );
          }),
        ]);
      } finally {
        clearTimeout(timer);
      }
      if (event) {
        await verifyClosed(event, server);
        result.coordinatorCleanup = event;
      }
      result.coordinatorLogs = {
        stdout: pin(serverLogs.stdout),
        stderr: pin(serverLogs.stderr),
      };
    } catch (error) {
      cleanupErrors.push({ scope: "own coordinator", error: String(error) });
    }
  }
  result.cleanupErrors = cleanupErrors;
  result.success =
    !!result.completedAt &&
    !result.failedAt &&
    cleanupErrors.length === 0 &&
    normalCloses.length === participants;
  result.finishedAt = new Date().toISOString();
  if (!result.success) process.exitCode = 1;
  check(config.server);
  await writeFile(output, JSON.stringify(result, null, 2) + "\n");
  console.log(
    JSON.stringify({
      root,
      success: result.success,
      normalBrowserExits: normalCloses.map((e) => e.event.exit),
      cleanupErrors: cleanupErrors.length,
      executionFailed: !!executionError,
    }),
  );
  console.log("Own benchmark profiles and synthetic data retained: " + root);
}
