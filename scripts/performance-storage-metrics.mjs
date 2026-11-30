// Build-only instrumentation for the isolated production benchmark. Neither
// this module nor its counters are imported by normal product sources.
function runtime() {
  const rows = Object.create(null);
  const boundsMs = [
    0.25, 0.5, 1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1000, 2000, 4000, 8000,
    16000, 60000,
  ];
  const category = (name) =>
    name.endsWith(".pending.json")
      ? "journal"
      : name.endsWith(".segment.json")
        ? "receipt"
        : /\.(mp4|wav)$/.test(name)
          ? "media"
          : "other-metadata";
  const metrics = {
    snapshot() {
      return {
        version: 1,
        now: performance.now(),
        timeOrigin: performance.timeOrigin,
        boundsMs,
        context: globalThis.__localtakeBenchmarkIoContext?.() ?? null,
        rows: Object.values(rows).map((row) => ({
          ...row,
          histogram: [...row.histogram],
        })),
      };
    },
    async measure(operation, name, bytes, action) {
      const kind = category(name),
        key = kind + ":" + operation;
      const row = (rows[key] ??= {
        kind,
        operation,
        started: 0,
        completed: 0,
        failed: 0,
        active: 0,
        completedBytes: 0,
        wallMs: 0,
        maxWallMs: 0,
        histogram: Array(boundsMs.length + 1).fill(0),
      });
      row.started++;
      row.active++;
      const before = performance.now();
      try {
        const result = await action();
        row.completed++;
        row.completedBytes += bytes;
        return result;
      } catch (error) {
        row.failed++;
        throw error;
      } finally {
        const duration = performance.now() - before;
        row.active--;
        row.wallMs += duration;
        row.maxWallMs = Math.max(row.maxWallMs, duration);
        const at = boundsMs.findIndex((bound) => duration <= bound);
        row.histogram[at < 0 ? boundsMs.length : at]++;
      }
    },
  };
  globalThis.__localtakeBenchmarkIo = metrics;
  return metrics;
}

function replaceOnce(code, before, after) {
  if (code.split(before).length !== 2)
    throw new Error(
      "Benchmark instrumentation anchor must occur exactly once: " + before,
    );
  return code.replace(before, after);
}

export function storageMetricsPlugin(enabled, proof) {
  return {
    name: "localtake-benchmark-storage-metrics",
    enforce: "pre",
    transform(code, id) {
      if (!enabled) return;
      const path = id.split("?")[0].replaceAll("\\", "/");
      // The outer ?worker&inline module is Vite's generated constructor wrapper;
      // its actual entry is transformed separately by the worker plugin instance.
      if (new URLSearchParams(id.split("?")[1] ?? "").has("worker")) return;
      if (path.endsWith("/apps/client/src/storage/store.ts")) {
        code = replaceOnce(
          code,
          "export async function writeImmutable(",
          "async function __benchmarkOriginalWriteImmutable(",
        );
        const start = code.indexOf("async function writeLocked(");
        const end = code.indexOf("export async function writeJson(", start);
        if (start < 0 || end <= start)
          throw new Error("Benchmark writeLocked bounds missing");
        let block = code.slice(start, end);
        for (const [before, after] of [
          [
            "await handle.createWritable()",
            'await __benchmarkIo.measure("open", name, 0, () => handle.createWritable())',
          ],
          [
            "await writable.write(bytes)",
            'await __benchmarkIo.measure("write", name, bytes.byteLength, () => writable.write(bytes))',
          ],
          [
            "await writable.close()",
            'await __benchmarkIo.measure("close", name, 0, () => writable.close())',
          ],
          [
            "const { file: saved, bytes: savedBytes } = await readStableFile(dir, name);",
            'const { file: saved, bytes: savedBytes } = await __benchmarkIo.measure("readback", name, bytes.byteLength, () => readStableFile(dir, name));',
          ],
        ])
          block = replaceOnce(block, before, after);
        code = code.slice(0, start) + block + code.slice(end);
        proof.push({
          module: "storage/store.ts",
          actualMethodPromiseWrappers: 4,
          immutableWrapper: true,
        });
        return (
          `const __benchmarkIo = (${runtime.toString()})();\n` +
          code +
          `
export async function writeImmutable(...args) {
  return __benchmarkIo.measure('immutable', args[1], args[2].byteLength,
    () => __benchmarkOriginalWriteImmutable(...args));
}
`
        );
      }
      if (path.endsWith("/apps/client/src/recorder/worker.ts")) {
        code = replaceOnce(
          code,
          'host.postMessage({ type: "finished", status });',
          `host.postMessage({ type: "performance", metrics: {
    queuedBytes, peakQueuedBytes,
    savedBehindSeconds: Math.max(0, status.capturedSeconds - status.savedSeconds),
    ioStage, ioStartedAtMs,
    benchmarkIo: globalThis.__localtakeBenchmarkIo.snapshot(),
  } });
  host.postMessage({ type: "finished", status });`,
        );
        proof.push({
          module: "recorder/worker.ts",
          finalSnapshotMessagesPerWorker: 1,
        });
        return (
          code +
          `
globalThis.__localtakeBenchmarkIoContext = () => ({
  kind: init?.track.kind ?? null,
  probe: init?.recording.purpose === 'check',
});
`
        );
      }
    },
  };
}

// Snapshot actual live worker counters without changing the normal per-stage
// progress callback or streaming a growing metric payload on every I/O event.
export async function storageSnapshots(browser) {
  const result = [];
  for (const worker of browser.diagnostics?.workers.values() ?? []) {
    if (!worker.active) continue;
    try {
      const reply = await browser.call(
        "Runtime.evaluate",
        {
          expression: "globalThis.__localtakeBenchmarkIo?.snapshot() ?? null",
          returnByValue: true,
        },
        worker.sessionId,
      );
      if (reply.exceptionDetails)
        throw new Error("Storage counter evaluation failed");
      result.push({
        context: worker.context,
        available: true,
        value: reply.result.value,
      });
    } catch (error) {
      result.push({
        context: worker.context,
        available: false,
        reason: String(error).slice(0, 180),
      });
    }
  }
  return result;
}

// Complete originals may be normally retired after confirmed export. Compare
// actual archive payload chunks/mtimes and the pre-stop segment prefix against
// final inventories, rather than assuming the raw files remain after retirement.
export const archiveManifestExpression = `async function () {
  const files = [], seen = new Set(); let totalBytes = 0;
  for (const inventory of s.library.filter(i => i.recording.recordingId === globalThis.__localtakeBenchmarkRecordingId)) {
    if (inventory.archive?.type !== 'archive') throw Error('Verified archive missing');
    let dir = globalThis.__localtakeBenchmarkRoot;
    for (const part of inventory.archive.path) dir = await dir.getDirectoryHandle(part);
    for (const item of inventory.archive.files) {
      const path = [...inventory.archive.path, item.name].join('/');
      if (seen.has(path)) continue; seen.add(path);
      const file = await (await dir.getFileHandle(item.name)).getFile();
      if (files.length >= 1000 || (totalBytes += file.size) > 512 * 1024 * 1024)
        throw Error('Benchmark archive manifest budget exceeded');
      const chunks = [];
      for (let offset = 0; offset < file.size; offset += 16 * 1024 * 1024) {
        const hash = await crypto.subtle.digest('SHA-256', await file.slice(offset, offset + 16 * 1024 * 1024).arrayBuffer());
        chunks.push([...new Uint8Array(hash)].map(x => x.toString(16).padStart(2, '0')).join(''));
      }
      if (file.size !== item.bytes || JSON.stringify(chunks) !== JSON.stringify(item.chunks))
        throw Error('Actual archive payload disagrees with catalog');
      files.push({ path, bytes: file.size, mtime: file.lastModified, chunks });
    }
  }
  files.sort((a,b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  if (!files.length) throw Error('No actual archive payloads');
  return { files, totalBytes };
}`;
