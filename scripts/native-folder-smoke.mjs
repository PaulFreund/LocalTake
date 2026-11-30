// Pinned production client and normal controls in a disposable fake-device profile.
// Native mode needs a person for the real picker and any real regrant prompt.
// The explicit OPFS rehearsal validates preparation only, never native acceptance.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { randomBytes } from "node:crypto";
import { createServer } from "node:net";
import { setTimeout as delay } from "node:timers/promises";
import { TestBrowser } from "./browser-test-driver.mjs";
import { pageScript } from "./native-folder-page.mjs";
import {
  loadJson,
  saveJson,
  filePin,
  verifyPin,
  nativeInventory,
  verifyOriginals,
  verifyArchive,
} from "./native-folder-files.mjs";

const runnerPaths = [
  "scripts/native-folder-smoke.mjs",
  "scripts/native-folder-page.mjs",
  "scripts/native-folder-files.mjs",
  "scripts/browser-test-driver.mjs",
  "scripts/recovery-smoke.mjs",
];
export function prepareConfiguration(
  clientBuildPath,
  coordinatorBuildPath,
  configPath,
  mode = "native",
) {
  assert(
    configPath &&
      path.dirname(path.resolve(configPath)) === path.resolve("work") &&
      configPath.endsWith(".json"),
  );
  const config = {
    mode,
    root: "work/native-folder-run-" + randomBytes(8).toString("hex"),
    userWaitSeconds: 180,
    clientBuild: filePin(clientBuildPath),
    coordinatorBuild: filePin(coordinatorBuildPath),
    runnerPins: runnerPaths.map(filePin),
  };
  saveJson(configPath, config);
  checkConfiguration(configPath);
  return config;
}

export function checkConfiguration(configPath) {
  assert(
    configPath && !/^https?:/.test(configPath),
    "Pass a pinned JSON configuration, not a URL. See docs/native-folder-check.md.",
  );
  const config = loadJson(configPath);
  assert(["native", "opfs-rehearsal"].includes(config.mode));
  const root = path.resolve(config.root);
  assert.equal(path.dirname(root), path.resolve("work"));
  assert(/^native-folder-run-[a-zA-Z0-9-]+$/.test(path.basename(root)));
  assert(
    !fs.existsSync(root),
    "Output/profile must be new; existing evidence is never overwritten",
  );
  assert(
    Number.isInteger(config.userWaitSeconds) &&
      config.userWaitSeconds >= 30 &&
      config.userWaitSeconds <= 600,
  );
  assert.deepEqual(
    config.runnerPins.map((f) => f.path),
    runnerPaths,
  );
  for (const pin of [
    config.clientBuild,
    config.coordinatorBuild,
    ...config.runnerPins,
  ])
    verifyPin(pin);
  const build = loadJson(config.clientBuild.path),
    coordinator = loadJson(config.coordinatorBuild.path);
  assert(build.allCommandsSucceeded && coordinator.exitCode === 0);
  assert.equal(build.explicitBuildEnvironment.NODE_ENV, "production");
  verifyPin(build.source);
  const product = loadJson(build.source.path).sources.filter(
    (f) =>
      f.path.startsWith("apps/client/") ||
      f.path.startsWith("packages/protocol/") ||
      [
        "package.json",
        "package-lock.json",
        "tsconfig.base.json",
        "scripts/build-sw.mjs",
      ].includes(f.path),
  );
  assert(product.length > 20);
  for (const pin of [...product, ...build.outputPins]) verifyPin(pin);
  verifyPin(coordinator.artifact.executable);
  const clientDir = path.resolve(build.outputRoot, "dist/client");
  assert(
    build.outputPins.some(
      (f) => path.resolve(f.path) === path.join(clientDir, "index.html"),
    ),
  );
  if (config.mode === "native")
    assert.equal(
      process.platform,
      "win32",
      "This native-folder case targets Windows",
    );
  return { config, root, build, coordinator, clientDir, product };
}

export async function runNativeFolder(configPath) {
  const { config, root, build, coordinator, clientDir, product } =
    checkConfiguration(configPath);
  const mode = config.mode,
    native = mode === "native";
  fs.mkdirSync(root);
  const profile = path.join(root, "profile");
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(root, ".env"), "", { flag: "wx" });
  const marker = {
    name: "localtake-native-folder-test.json",
    text:
      JSON.stringify({
        test: "LocalTake native-folder",
        token: randomBytes(16).toString("hex"),
      }) + "\n",
  };
  const folder = native
    ? path.resolve("C:/LT155-" + randomBytes(4).toString("hex"))
    : null;
  if (native) {
    fs.mkdirSync(folder);
    fs.writeFileSync(path.join(folder, marker.name), marker.text, {
      flag: "wx",
    });
  }
  const opfsName = "native-folder-rehearsal-" + randomBytes(8).toString("hex");
  const portServer = createServer();
  await new Promise((yes, no) => {
    portServer.once("error", no);
    portServer.listen(0, "127.0.0.1", yes);
  });
  const port = portServer.address().port;
  await new Promise((yes) => portServer.close(yes));
  const origin = "http://127.0.0.1:" + port;
  const server = spawn(path.resolve(coordinator.artifact.executable.path), [], {
    cwd: root,
    windowsHide: true,
    env: {
      ...process.env,
      HOST: "127.0.0.1",
      PORT: String(port),
      CLIENT_DIR: clientDir,
      PUBLIC_ORIGIN: origin,
      ROOM_SIGNING_SECRET: randomBytes(32).toString("hex"),
      TURN_ENABLED: "false",
      TURN_URLS: "",
      TELEMETRY_DIR: "",
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const stdout = fs.createWriteStream(path.join(root, "server-stdout.log"), {
    flags: "wx",
  });
  const stderr = fs.createWriteStream(path.join(root, "server-stderr.log"), {
    flags: "wx",
  });
  server.stdout.pipe(stdout);
  server.stderr.pipe(stderr);
  const serverSpawn = new Promise((yes) =>
    server.once("spawn", () => yes(null)),
  );
  const serverError = new Promise((yes) =>
    server.once("error", (e) => yes(String(e))),
  );
  const browser = new TestBrowser(profile, {
    headless: !native,
    binding: "({capture:true})",
  });
  // This binding only satisfies TestBrowser's load check; all actions use DOM.
  const stages = [],
    browserExits = [],
    regrants = [],
    startedAtUtc = new Date().toISOString();
  let error = null,
    outcome = null,
    initialPicker = false;
  const log = (value) => console.log(JSON.stringify({ mode, ...value }));
  const wait = async (expression, label, ms = 60_000) => {
    const until = Date.now() + ms;
    while (Date.now() < until) {
      if (await browser.read(expression)) return;
      await delay(200);
    }
    throw Error(
      label + ": " + JSON.stringify(await browser.read("nf.snapshot()")),
    );
  };
  const shot = async (name) => {
    const state = await browser.read("nf.snapshot()");
    if (native) assert(state.pickerUnchanged, "Native picker was replaced");
    saveJson(path.join(root, name + ".json"), state);
    stages.push(name);
    return state;
  };
  const click = (text) => browser.act(`nf.click(${JSON.stringify(text)});`);
  const open = async () => {
    await browser.start();
    const { targetId } = await browser.call("Target.createTarget", {
      url: "about:blank",
    });
    browser.target = targetId;
    browser.session = (
      await browser.call("Target.attachToTarget", { targetId, flatten: true })
    ).sessionId;
    for (const domain of ["Runtime", "Page", "Audits", "Inspector"])
      await browser.call(domain + ".enable", {}, browser.session);
    await browser.call(
      "Emulation.setDeviceMetricsOverride",
      { width: 1440, height: 1000, deviceScaleFactor: 1, mobile: false },
      browser.session,
    );
    await browser.call(
      "Emulation.setFocusEmulationEnabled",
      { enabled: true },
      browser.session,
    );
    await browser.call(
      "Page.addScriptToEvaluateOnNewDocument",
      { source: pageScript(mode, marker, opfsName) },
      browser.session,
    );
    await browser.call("Page.navigate", { url: origin }, browser.session);
    await browser.bind();
    await wait(
      "!!globalThis.nativeFolderReady && !!nf.buttons().length",
      "Normal production app loaded",
    );
    await browser.read("nativeFolderReady");
  };
  const ensureFolder = async (phase) => {
    await wait(
      "!!document.querySelector('input[aria-label=\"Dein Name\"]')",
      "Mounted production app",
    );
    const until = Date.now() + config.userWaitSeconds * 1000;
    let promptObserved = false,
      restored = false;
    while (Date.now() < until) {
      if (
        await browser.read(
          "!document.querySelector('[role=dialog]') && !!document.querySelector('button[title=\"Anderen Aufnahmeordner wählen\"]')",
        )
      ) {
        restored = true;
        break;
      }
      const controls = await browser.read(
        "document.querySelector('[role=dialog]') ? nf.buttons().filter(b=>!b.disabled).map(b=>b.innerText.trim()) : []",
      );
      if (!promptObserved && controls.includes("Ordner wählen")) {
        assert.equal(
          phase,
          "initial",
          "Remembered folder lost rather than offered for regrant",
        );
        promptObserved = true;
        initialPicker = true;
        await shot(phase + "-picker-ready");
        log({
          stage: "native-picker",
          action: native
            ? "Im markierten Testfenster Ordner wählen anklicken und genau diesen frischen Ordner auswählen; Zugriff erlauben."
            : "Simulated picker in explicit OPFS rehearsal",
          folder,
        });
        if (!native) await click("Ordner wählen");
      } else if (!promptObserved && controls.includes("Freigeben")) {
        promptObserved = true;
        regrants.push(phase);
        await shot(phase + "-regrant-ready");
        log({
          stage: "native-regrant",
          phase,
          action:
            "Im markierten Testfenster Freigeben anklicken und denselben Testordner erlauben.",
          folder,
        });
        assert(
          native,
          "OPFS preparation must not invent a real permission prompt",
        );
      }
      await delay(200);
    }
    assert(
      restored,
      "Actual product store restoration did not finish: " +
        JSON.stringify(await browser.read("nf.snapshot()")),
    );
    const selection = await browser.read("await nf.selected()");
    assert.equal(selection?.kind, "folder");
    assert.equal(selection.permission, "granted");
    if (native) assert.equal(selection.name, path.basename(folder));
    assert(await browser.read("await nf.checkMarker()"));
    return selection;
  };
  const inventory = async (name, prefix = false) => {
    const observed = await browser.read(
      prefix ? "await nf.prefix()" : "await nf.all()",
    );
    const actual = native
      ? nativeInventory(
          folder,
          prefix ? observed.map((f) => f.path) : undefined,
        )
      : observed;
    if (native)
      assert.deepEqual(
        actual.map(({ modifiedMs, ...f }) => f),
        observed.map(({ modifiedMs, ...f }) => f),
        "Native bytes must agree with browser observations",
      );
    saveJson(path.join(root, name + ".json"), actual);
    return actual;
  };
  const ready = () =>
    wait(
      "document.body.innerText.includes('Bereit zur Aufnahme – Geräte und Aufnahmeordner geprüft.')&&nf.buttons().some(b=>b.innerText.trim()==='Aufnehmen'&&!b.disabled)",
      "Normal device/readiness check",
    );
  const library = async (older = false) => {
    await browser.act(
      "const b=nf.buttons().find(b=>b.getAttribute('role')==='tab'&&b.innerText.trim().startsWith('Aufnahmen'));if(!b)throw Error('Recordings tab missing');b.click();",
    );
    if (older) {
      await wait(
        "nf.buttons().some(b=>b.getAttribute('role')==='tab'&&b.innerText.trim().startsWith('Frühere Sitzungen'))",
        "Older-session tab rendered",
      );
      await browser.act(
        "const b=nf.buttons().find(b=>b.getAttribute('role')==='tab'&&b.innerText.trim().startsWith('Frühere Sitzungen'));if(!b)throw Error('Older-session tab missing');b.click();",
      );
      await wait(
        "nf.buttons().filter(b=>b.getAttribute('aria-expanded')==='false'&&b.innerText.includes('NativeFolder')).length===1",
        "One matching earlier synthetic session",
      );
      await browser.act(
        "const b=nf.buttons().filter(b=>b.getAttribute('aria-expanded')==='false'&&b.innerText.includes('NativeFolder'));if(b.length!==1)throw Error('Earlier session is not unique');b[0].click();",
      );
    }
    await wait(
      "document.body.innerText.includes('NativeFolder')&&document.body.innerText.includes('Vollständig')&&document.body.innerText.includes('Verifiziert')",
      "Original complete identity in normal library",
    );
  };
  const assertReleased = async () => {
    const state = await browser.read("nf.snapshot()");
    assert(state.workers.every((w) => w.ended));
    assert(state.nodes.every((n) => n.disposed && n.disconnected && n.closed));
    const locks = await browser.read("await navigator.locks.query()");
    assert.equal(locks.pending.length, 0);
    assert(
      !locks.held.some((l) => /^localtake-(recorder|original)-/.test(l.name)),
    );
  };
  const stopBrowser = async () => {
    const child = browser.child;
    await browser.stop();
    if (child && !browserExits.some((e) => e.pid === child.pid)) {
      assert(child.exitCode !== null || child.signalCode !== null);
      browserExits.push({
        pid: child.pid,
        exitCode: child.exitCode,
        signal: child.signalCode,
      });
    }
  };
  try {
    const spawnError = await Promise.race([serverSpawn, serverError]);
    assert.equal(spawnError, null);
    let served = false;
    for (let i = 0; i < 100; i++) {
      assert(server.exitCode === null && server.signalCode === null);
      try {
        const response = await fetch(origin, {
          signal: AbortSignal.timeout(1000),
        });
        if (response.ok) {
          assert.equal(
            await response.text(),
            fs.readFileSync(path.join(clientDir, "index.html"), "utf8"),
          );
          served = true;
          break;
        }
      } catch (e) {
        if (e.code === "ERR_ASSERTION") throw e;
      }
      await delay(150);
    }
    assert(served);
    await open();
    await ensureFolder("initial");
    await browser.act(
      "const e=document.querySelector('input[aria-label=\"Dein Name\"]');if(!e)throw Error('Name input missing');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,'NativeFolder');e.dispatchEvent(new Event('input',{bubbles:true}));",
    );
    await ready();
    await shot("ready");
    await assertReleased();
    await click("Aufnehmen");
    await wait(
      "nf.recordings().length===2&&nf.recordings().every(w=>w.status?.segments>=2)",
      "Two actual live commits per source",
    );
    const live = await shot("recording"),
      recording = live.workers.filter((w) => w.meta?.purpose === "recording"),
      meta = recording[0].meta;
    assert(
      recording.every((w) => JSON.stringify(w.meta) === JSON.stringify(meta)),
    );
    assert.equal(live.quality, "720");
    const prefix = await inventory("prefix", true);
    verifyOriginals(prefix, meta);
    await click("Stoppen");
    await wait(
      "nf.recordings().every(w=>w.ended)&&document.body.innerText.includes('Aufnahme lokal gesichert.')",
      "Normal stop and durable completion",
    );
    await assertReleased();
    const saved = await inventory("saved"),
      originals = verifyOriginals(saved, meta, true);
    for (const old of prefix)
      assert.deepEqual(
        saved.find((f) => f.path === old.path),
        old,
      );
    await library();
    await shot("saved-library");
    const timeOrigin = await browser.read("performance.timeOrigin");
    await browser.call("Page.reload", {}, browser.session);
    await wait(
      `performance.timeOrigin!==${timeOrigin}&&!!globalThis.nativeFolderReady`,
      "Fresh page after reload",
    );
    await browser.read("nativeFolderReady");
    await ensureFolder("reload");
    await library(true);
    const reloaded = await inventory("reloaded");
    for (const old of originals.files)
      assert.deepEqual(
        reloaded.find((f) => f.path === old.path),
        old,
      );
    await shot("reloaded-library");
    await wait(
      "nf.buttons().some(b=>b.innerText.trim()==='Sitzung exportieren'&&!b.disabled)",
      "Session export enabled after normal check",
    );
    await click("Sitzung exportieren");
    await wait(
      "document.body.innerText.includes('im Aufnahmeordner gesichert:')",
      "Normal session export finished",
    );
    const exported = await inventory("exported"),
      archive = verifyArchive(exported, meta, originals);
    await shot("exported-library");
    await assertReleased();
    await stopBrowser();
    await open();
    await ensureFolder("browser-restart");
    await library(true);
    const restarted = await inventory("restarted"),
      reopenedArchive = verifyArchive(restarted, meta, originals);
    assert.deepEqual(reopenedArchive.catalog, archive.catalog);
    assert.deepEqual(reopenedArchive.exports, archive.exports);
    const restartedUi = await shot("restarted-library");
    assert(!restartedUi.body.includes("im Aufnahmeordner gesichert:"));
    await click("Exportieren");
    await wait(
      "document.body.innerText.includes('im Aufnahmeordner gesichert:')&&nf.buttons().some(b=>b.innerText.trim()==='Exportieren'&&!b.disabled)",
      "Repeated normal archive export finished",
    );
    const repeated = await inventory("repeated-export"),
      repeatedArchive = verifyArchive(repeated, meta, originals);
    // saveCatalog atomically republishes a mutable catalog. Its bytes and
    // identities are invariant here; media modification times remain strict.
    const { modifiedMs: originalCatalogTime, ...originalCatalog } =
      archive.catalog;
    const { modifiedMs: repeatedCatalogTime, ...repeatedCatalog } =
      repeatedArchive.catalog;
    assert.deepEqual(repeatedCatalog, originalCatalog);
    assert.deepEqual(repeatedArchive.exports, archive.exports);
    await wait(
      "nf.workers.every(w=>w.ended)",
      "Reopened automatic check drained",
    );
    await assertReleased();
    assert.deepEqual(browser.failures, []);
    assert.equal(browser.crashes, 0);
    outcome = {
      recording: meta,
      quality: live.quality,
      tracks: originals.tracks,
      prefixSegments: 4,
      finalSegments: originals.receipts,
      exports: archive.exports.map(({ path, bytes, sha256, chunks }) => ({
        path,
        bytes,
        sha256,
        chunks,
      })),
      metadataFiles: archive.metadataCount,
      initialPicker,
      regrantPhases: regrants,
      rawAfterReloadExact: true,
      archiveAfterRegularRestartExact: true,
      repeatedExportMediaBytesAndTimesExact: true,
      repeatedCatalogBytesExact: true,
      catalogPublicationTimes: [originalCatalogTime, repeatedCatalogTime],
      allWorkersWorkletsAndLocksReleased: true,
      independentNativeFileReads: native,
      nativePickerUnchanged: native,
      nativeAcceptance: native,
    };
    log({
      stage: native
        ? "native-folder-passed"
        : "opfs-preparation-rehearsal-passed",
      nativeAcceptance: native,
      segments: originals.receipts,
      regrants,
    });
  } catch (e) {
    error = String(e.stack ?? e);
    log({ stage: "failed", error });
    if (browser.session) {
      try {
        await shot("failure-ui");
      } catch {
        /* retain the original failure */
      }
    }
  } finally {
    try {
      await stopBrowser();
    } catch (e) {
      error ??= String(e);
    }
    if (server.exitCode === null && server.signalCode === null) {
      try {
        const ended = once(server, "exit");
        server.kill();
        let timer;
        try {
          await Promise.race([
            ended,
            new Promise((_, no) => {
              timer = setTimeout(
                () => no(Error("Owned coordinator did not exit")),
                15_000,
              );
            }),
          ]);
        } finally {
          clearTimeout(timer);
        }
      } catch (e) {
        error ??= String(e);
      }
    }
    await Promise.all([
      new Promise((yes) => stdout.end(yes)),
      new Promise((yes) => stderr.end(yes)),
    ]);
    try {
      for (const pin of [
        ...product,
        ...build.outputPins,
        coordinator.artifact.executable,
        ...config.runnerPins,
      ])
        verifyPin(pin);
    } catch (e) {
      error ??= String(e);
    }
    const allOwnChildrenEnded =
      (!browser.child ||
        browser.child.exitCode !== null ||
        browser.child.signalCode !== null) &&
      (server.exitCode !== null || server.signalCode !== null);
    if (!allOwnChildrenEnded) error ??= "Own root process did not finish";
    saveJson(path.join(root, "result.json"), {
      startedAtUtc,
      endedAtUtc: new Date().toISOString(),
      mode,
      config: filePin(configPath),
      clientBuild: config.clientBuild,
      coordinatorBuild: config.coordinatorBuild,
      root,
      profile,
      folder,
      browser: browser.version,
      browserExits,
      serverExit: {
        pid: server.pid,
        code: server.exitCode,
        signal: server.signalCode,
      },
      outcome,
      error,
      failures: browser.failures,
      crashes: browser.crashes,
      stages,
      allOwnChildrenEnded,
      nativeAcceptance: !error && native,
      scope:
        "Normal production standalone take/archive with browser fake devices. Real picker/permission/folder evidence only in native mode; OPFS rehearsal is preparation only. No coordinated room, real sensor, provider revocation, disk failure, physical phone or thermal acceptance.",
      attachments: 0,
    });
    log({
      stage: "completed",
      result: path.join(root, "result.json"),
      allOwnChildrenEnded,
      error,
    });
  }
  if (error) throw Error(error);
  return path.join(root, "result.json");
}

if (
  process.argv[1] &&
  pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url
) {
  if (process.argv[2] === "--prepare") {
    const config = prepareConfiguration(
      process.argv[3],
      process.argv[4],
      process.argv[5],
      process.argv[6],
    );
    console.log(
      JSON.stringify({
        config: process.argv[5],
        mode: config.mode,
        root: config.root,
        processesStarted: 0,
      }),
    );
  } else if (process.argv[2] === "--check") {
    const checked = checkConfiguration(process.argv[3]);
    console.log(
      JSON.stringify({
        configurationValid: true,
        mode: checked.config.mode,
        root: checked.root,
        processesStarted: 0,
      }),
    );
  } else await runNativeFolder(process.argv[2]);
}
