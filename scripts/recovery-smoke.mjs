// Self-contained local recovery test. Owns only its disposable server, Vite and
// synthetic browser; it never stops a production process or reads user media.
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:net";
import { randomBytes } from "node:crypto";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

if (process.argv[2] === "native-folder") {
  const { runNativeFolder } = await import("./native-folder-smoke.mjs");
  await runNativeFolder(process.argv[3]);
} else {
  const durableRestart = process.argv[2] === "durable-restart";
  const statePrefix = join(resolve(tmpdir()), "localtake-recovery-state-");
  const takeStateDir = durableRestart ? await mkdtemp(statePrefix) : "";
  const children = new Set();
  const launch = (file, args, env) => {
    const child = spawn(file, args, {
      windowsHide: true,
      env,
      stdio: ["ignore", "pipe", "pipe"],
    });
    children.add(child);
    child.once("exit", () => children.delete(child));
    child.on("error", (error) => console.error(error.message));
    child.stderr.on("data", (chunk) => process.stderr.write(chunk));
    return child;
  };
  const stop = async (child, signal) => {
    if (child.exitCode !== null || child.signalCode !== null) return;
    const exited = once(child, "exit");
    child.kill(signal);
    await exited;
  };
  const freePort = async () => {
    const server = createServer();
    await new Promise((resolve, reject) => {
      server.once("error", reject);
      server.listen(0, "127.0.0.1", resolve);
    });
    const port = server.address().port;
    await new Promise((resolve) => server.close(resolve));
    return port;
  };
  const ready = async (url, child) => {
    for (let attempt = 0; attempt < 150; attempt++) {
      if (child.exitCode !== null || child.signalCode !== null)
        throw new Error("Test process exited before readiness");
      try {
        if ((await fetch(url, { signal: AbortSignal.timeout(1000) })).ok)
          return;
      } catch {
        /* starting */
      }
      await delay(200);
    }
    throw new Error("Test service did not become ready");
  };
  try {
    const serverPort = await freePort(),
      clientPort = await freePort();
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
      TELEMETRY_DIR: "",
      TAKE_STATE_DIR: takeStateDir,
      LOCALTAKE_SMOKE_RESTART_COORDINATOR: "1",
      LOCALTAKE_SMOKE_ONLY_RESTART:
        durableRestart || process.argv[2] === "restart" ? "1" : "0",
      LOCALTAKE_SMOKE_DURABLE_RESTART: durableRestart ? "1" : "0",
    };
    const binary = resolve(
      "target/debug/localtake-server" +
        (process.platform === "win32" ? ".exe" : ""),
    );
    let server = launch(binary, [], env);
    await ready(`http://127.0.0.1:${serverPort}/healthz`, server);
    const client = launch(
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
    await ready(origin, client);
    const browser = launch(
      process.execPath,
      [
        "persistence",
        "guest-export",
        "finalization",
        "metadata",
        "export-metadata",
        "storage-stall",
        "permissions",
        "source-lifecycle",
        "source-changes",
      ].includes(process.argv[2])
        ? ["scripts/persistence-smoke.mjs", origin, process.argv[2]]
        : ["scripts/studio-smoke.mjs", origin, "recovery"],
      env,
    );
    let output = "",
      restart = Promise.resolve();
    browser.stdout.on("data", (chunk) => {
      const text = chunk.toString();
      process.stdout.write(text);
      output += text;
      if (output.includes("RECOVERY_RESTART_COORDINATOR")) {
        output = "";
        restart = (async () => {
          await stop(server, "SIGKILL");
          server = launch(binary, [], env);
          await ready(`http://127.0.0.1:${serverPort}/healthz`, server);
          console.log(
            "Disposable coordinator restarted with unchanged signing identity",
          );
        })();
        // Surface setup failures without leaving a browser waiting indefinitely.
        restart.catch((error) => {
          console.error(error);
          browser.kill();
        });
      }
      if (output.length > 16_000) output = output.slice(-8000);
    });
    const [code] = await once(browser, "exit");
    await restart;
    if (code !== 0)
      throw new Error(`Recovery browser failed with exit ${code}`);
  } finally {
    await Promise.allSettled([...children].map((child) => stop(child)));
    if (takeStateDir) {
      if (!resolve(takeStateDir).startsWith(statePrefix))
        throw new Error("Unexpected take state test directory");
      await rm(takeStateDir, { recursive: true, force: true });
    }
  }
}
