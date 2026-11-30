import { spawn } from "node:child_process";
import { once } from "node:events";
import { readFile, rm } from "node:fs/promises";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

// Only disposable profiles supplied by the test runner are opened here. Default
// (disk-backed) contexts are deliberate: incognito would invalidate crash tests.
export class TestBrowser {
  constructor(
    profile,
    { headless = true, gpu = false, normalTimers = false, binding } = {},
  ) {
    this.profile = profile;
    this.headless = headless;
    this.gpu = gpu;
    this.normalTimers = normalTimers;
    this.binding = binding;
    this.pending = new Map();
    this.next = 0;
    this.failures = [];
    this.crashes = 0;
  }
  async start() {
    await rm(join(this.profile, "DevToolsActivePort"), { force: true });
    this.child = spawn(
      process.env.LOCALTAKE_CHROMIUM ||
        "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
      [
        ...(this.headless ? ["--headless=new"] : []),
        "--remote-debugging-port=0",
        `--user-data-dir=${this.profile}`,
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        ...(this.gpu ? [] : ["--disable-gpu"]),
        ...(this.normalTimers
          ? []
          : [
              "--disable-background-timer-throttling",
              "--disable-backgrounding-occluded-windows",
              "--disable-renderer-backgrounding",
            ]),
        "--autoplay-policy=no-user-gesture-required",
        "--mute-audio",
        "--use-fake-ui-for-media-stream",
        "--use-fake-device-for-media-stream",
        "about:blank",
      ],
      { windowsHide: true, stdio: ["ignore", "ignore", "pipe"] },
    );
    let errors = "";
    this.child.stderr.on("data", (chunk) => {
      errors = (errors + chunk).slice(-4000);
    });
    this.child.on("error", (error) => {
      errors += error.message;
    });
    let version;
    for (let attempt = 0; attempt < 150; attempt++) {
      try {
        const port = (
          await readFile(join(this.profile, "DevToolsActivePort"), "utf8")
        ).split("\n")[0];
        version = await fetch(`http://127.0.0.1:${Number(port)}/json/version`, {
          signal: AbortSignal.timeout(1000),
        }).then((r) => r.json());
        break;
      } catch {
        await delay(200);
      }
    }
    if (!version?.webSocketDebuggerUrl)
      throw new Error("Disposable browser failed to start: " + errors);
    this.version = version.Browser;
    const socket = (this.socket = new WebSocket(version.webSocketDebuggerUrl));
    await once(socket, "open");
    socket.addEventListener("close", () => {
      for (const { reject, timer } of this.pending.values()) {
        clearTimeout(timer);
        reject(new Error("Test browser disconnected"));
      }
      this.pending.clear();
    });
    socket.addEventListener("message", (raw) => {
      const event = JSON.parse(raw.data);
      if (event.id) {
        const request = this.pending.get(event.id);
        if (!request) return;
        this.pending.delete(event.id);
        clearTimeout(request.timer);
        if (event.error) request.reject(new Error(JSON.stringify(event.error)));
        else request.resolve(event.result);
      } else if (event.method === "Page.javascriptDialogOpening") {
        void this.call(
          "Page.handleJavaScriptDialog",
          { accept: true },
          event.sessionId,
        ).catch(() => {});
      } else if (
        event.method === "Runtime.exceptionThrown" ||
        (event.method === "Audits.issueAdded" &&
          event.params.issue.code === "ContentSecurityPolicyIssue")
      ) {
        this.failures.push(event.params);
      } else if (event.method === "Inspector.targetCrashed") this.crashes++;
    });
  }
  call(method, params = {}, sessionId) {
    return new Promise((resolve, reject) => {
      const id = ++this.next;
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error("CDP timeout: " + method));
      }, 45_000);
      this.pending.set(id, { resolve, reject, timer });
      this.socket.send(
        JSON.stringify({
          id,
          method,
          params,
          ...(sessionId ? { sessionId } : {}),
        }),
      );
    });
  }
  async open(url) {
    // A crashed profile can offer restored tabs. Open exactly the requested
    // session once, avoiding an accidental second lease under the same identity.
    const { targetInfos } = await this.call("Target.getTargets");
    for (const target of targetInfos)
      if (target.type === "page" && target.url.startsWith(new URL(url).origin))
        await this.call("Target.closeTarget", { targetId: target.targetId });
    this.target = (await this.call("Target.createTarget", { url })).targetId;
    this.session = (
      await this.call("Target.attachToTarget", {
        targetId: this.target,
        flatten: true,
      })
    ).sessionId;
    for (const domain of ["Runtime", "Page", "Audits", "Inspector"])
      await this.call(domain + ".enable", {}, this.session);
    await this.call(
      "Emulation.setFocusEmulationEnabled",
      { enabled: true },
      this.session,
    );
    await this.bind();
  }
  async act(body) {
    const result = await this.call(
      "Runtime.evaluate",
      {
        expression: `(async()=>{${body}})()`,
        awaitPromise: true,
        returnByValue: true,
        userGesture: true,
      },
      this.session,
    );
    if (result.exceptionDetails)
      throw new Error(JSON.stringify(result.exceptionDetails));
    return result.result.value;
  }
  read(expression) {
    return this.act(`return (${expression});`);
  }
  async wait(expression, label, timeout = 60_000) {
    const until = Date.now() + timeout;
    let lastError;
    while (Date.now() < until) {
      try {
        if (await this.read(expression)) return;
      } catch (error) {
        lastError = error;
      }
      await delay(200);
    }
    const state = await this.read(
      "({error:s.error,notice:s.notice,busy:s.busy,readiness:s.readinessReason,probe:s.probing,connected:s.room.connected,take:s.room.state?.take,upload:s.sync.status,library:s.library.map(i=>({id:i.recording.recordingId,owner:i.recording.participantId,complete:i.complete,issues:i.issues}))})",
    ).catch(() => String(lastError));
    throw new Error(`${label}: ${JSON.stringify(state)}`);
  }
  async bind() {
    await this.wait(
      `(globalThis.s=${this.binding ?? "document.getElementById('root')?.__vue_app__?._instance?.setupState.studio"},!!s?.capture)`,
      "Load studio",
    );
  }
  async reload() {
    const origin = await this.read("performance.timeOrigin");
    await this.call("Page.reload", {}, this.session);
    await this.wait(
      `performance.timeOrigin!==${origin} && !!document.getElementById('root')?.__vue_app__?._instance?.setupState.studio`,
      "New page after reload",
    );
    await this.bind();
  }
  async rendererCrash() {
    const before = this.crashes;
    void this.call("Page.crash", {}, this.session).catch(() => {});
    for (let attempt = 0; attempt < 100 && this.crashes === before; attempt++)
      await delay(100);
    if (this.crashes === before)
      throw new Error("Renderer crash was not observed");
  }
  async stop(hard = false) {
    const child = this.child;
    if (!child || child.exitCode !== null || child.signalCode !== null) return;
    const exited = once(child, "exit");
    if (hard) {
      // Keep the process handle from this spawn. Recursive PID-based killing
      // can include an unrelated process whose old parent PID was reused.
      if (!child.kill("SIGKILL"))
        throw new Error("Owned test browser did not accept termination");
    } else await this.call("Browser.close").catch(() => {});
    // Require the actual root exit; callers separately observe owned descendants.
    let timer;
    try {
      await Promise.race([
        exited,
        new Promise((_, reject) => {
          timer = setTimeout(
            () => reject(new Error("Owned test browser did not stop")),
            15_000,
          );
        }),
      ]);
    } finally {
      clearTimeout(timer);
    }
    this.socket?.close();
  }
}
