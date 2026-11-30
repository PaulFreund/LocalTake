import assert from "node:assert/strict";
import { PerformanceDiagnostics } from "./performance-diagnostics.mjs";

// Native worker/resource lifetime after a single original source fails. Existing
// recovery harness owns the synthetic streams, isolated OPFS and both profiles.
export async function sourceLifecycleCases(api) {
  const { host, guest, start, snapshot, collected, verify, summary } = api;
  for (const browser of [host, guest]) {
    browser.diagnostics = new PerformanceDiagnostics(browser);
    await browser.diagnostics.enable();
  }
  for (const [browser, kind, extension] of [
    [guest, "audio", "wav"],
    [host, "video", "mp4"],
  ]) {
    const id = await start();
    const before = [await snapshot(host), await snapshot(guest)];
    const originalWorkers = new Map(
      [host, guest].map((participant) => [
        participant,
        [...participant.diagnostics.workers.values()].filter((w) => w.active),
      ]),
    );
    await browser.wait(
      "s.recording.status.sources.every(t=>t.segments>=2)",
      "Two durable segments before source write failure",
    );
    const healthyKind = kind === "audio" ? "video" : "audio";
    const healthySaved = await browser.read(
      `s.recording.status.sources.find(t=>t.kind===${JSON.stringify(healthyKind)}).savedSeconds`,
    );
    await browser.act(`globalThis.sourceProbe={disconnects:0};
      globalThis.sourceDisconnect=AudioWorkletNode.prototype.disconnect;
      AudioWorkletNode.prototype.disconnect=function(...args){sourceProbe.disconnects++;return sourceDisconnect.apply(this,args);};`);
    assert.equal(browser.diagnostics.snapshot().activeWorkers, 2);
    for (const worker of browser.diagnostics.workers.values()) {
      if (!worker.active) continue;
      const response = await browser.call(
        "Runtime.evaluate",
        {
          expression: `(()=>{const create=FileSystemFileHandle.prototype.createWritable;
            FileSystemFileHandle.prototype.createWritable=function(...args){
              if(this.name.endsWith(${JSON.stringify("." + extension)})&&/^\\d+_/.test(this.name))
                throw new DOMException('Synthetic source write failure','QuotaExceededError');
              return create.apply(this,args);
            };})()`,
        },
        worker.sessionId,
      );
      assert.equal(response.exceptionDetails, undefined);
    }
    await browser.wait(
      `s.recording?.status.sources.find(t=>t.kind===${JSON.stringify(kind)})?.state==='partial'`,
      "Failed source drained into partial status",
    );
    const until = Date.now() + 10_000;
    while (
      browser.diagnostics.snapshot().activeWorkers !== 1 &&
      Date.now() < until
    )
      await new Promise((resolve) => setTimeout(resolve, 100));
    assert.equal(browser.diagnostics.snapshot().activeWorkers, 1);
    await browser.wait(
      `s.recording.status.sources.some(t=>t.kind===${JSON.stringify(healthyKind)}&&t.state==='recording'&&t.savedSeconds>${healthySaved + 3})`,
      "Healthy source continues committing originals",
    );
    assert.equal(
      await browser.read(
        "s.capture.sources.every(t=>t.track.readyState==='live')",
      ),
      true,
      "A failed original must not stop shared live capture",
    );
    assert.equal(
      await browser.read("sourceProbe.disconnects"),
      kind === "audio" ? 1 : 0,
      "Only a failed audio recorder releases its worklet graph",
    );
    await browser.act(
      "AudioWorkletNode.prototype.disconnect=sourceDisconnect;",
    );
    await host.act("await s.record();");
    await collected(id);
    await verify(id, before, [before[browser === host ? 0 : 1].owner]);
    for (const participant of [host, guest])
      assert.equal(
        originalWorkers.get(participant).filter((w) => w.active).length,
        0,
      );
    const result = `${browser === host ? "host" : "guest"} ${kind} write failure: 2 -> 1 recorder workers while healthy source/live capture continue; partial hashes, collection/re-export and final zero original workers (subsequent readiness probes are separate)`;
    summary.push(result);
    console.log(result);
  }
}
