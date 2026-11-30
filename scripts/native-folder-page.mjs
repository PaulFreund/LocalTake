// Observers and normal DOM controls only. The native mode never replaces the
// picker, permission methods, saved handles, recorder, runtime or storage code.
export function pageScript(mode, marker, opfsName) {
  return `globalThis.nativeFolderReady=(${install.toString()})(${JSON.stringify({ mode, marker, opfsName })});`;
}
async function install({ mode, marker, opfsName }) {
  localStorage.setItem("localtake-quality", "720");
  document.addEventListener(
    "DOMContentLoaded",
    () => {
      document.title = "LocalTake native folder test (" + mode + ")";
    },
    { once: true },
  );
  const nf = (globalThis.nf = {
    mode,
    workers: [],
    nodes: [],
    nativePicker: window.showDirectoryPicker,
  });
  nf.visible = (e) =>
    !!e.getClientRects().length &&
    !e.closest("[inert]") &&
    getComputedStyle(e).visibility !== "hidden";
  nf.buttons = () =>
    [
      ...(
        document.querySelector('[role="dialog"]') || document
      ).querySelectorAll("button"),
    ].filter(nf.visible);
  nf.click = (text) => {
    const matches = nf.buttons().filter((b) => b.innerText.trim() === text);
    if (matches.length !== 1 || matches[0].disabled)
      throw Error("Expected one enabled button: " + text);
    matches[0].click();
  };
  nf.recordings = () =>
    nf.workers.filter((w) => w.meta?.purpose === "recording");
  nf.snapshot = () => ({
    body: document.body.innerText,
    quality: localStorage.getItem("localtake-quality"),
    buttons: nf
      .buttons()
      .map((b) => ({ text: b.innerText.trim(), disabled: b.disabled })),
    pickerUnchanged: window.showDirectoryPicker === nf.nativePicker,
    workers: nf.workers.map((w) => ({
      meta: w.meta,
      track: w.track,
      area: w.area,
      status: w.status,
      ended: w.ended,
    })),
    nodes: nf.nodes.map((n) => ({
      disposed: n.disposed,
      disconnected: n.disconnected,
      closed: n.closed,
    })),
  });
  const WorkerBase = globalThis.Worker;
  globalThis.Worker = class extends WorkerBase {
    constructor(...args) {
      super(...args);
      if (nf.workers.length >= 24) throw Error("Worker observation bound");
      nf.workers.push(this);
      this.ended = false;
      this.addEventListener("message", ({ data }) => {
        if (data.status) this.status = structuredClone(data.status);
      });
    }
    postMessage(message, ...args) {
      if (message.type === "init") {
        this.meta = structuredClone(message.recording);
        this.track = structuredClone(message.track);
        this.area = message.area;
      }
      return super.postMessage(message, ...args);
    }
    terminate() {
      this.ended = true;
      return super.terminate();
    }
  };
  const NodeBase = globalThis.AudioWorkletNode;
  globalThis.AudioWorkletNode = class extends NodeBase {
    constructor(...args) {
      super(...args);
      nf.nodes.push(this);
      this.disposed = this.disconnected = this.closed = false;
      const send = this.port.postMessage.bind(this.port),
        close = this.port.close.bind(this.port);
      this.port.postMessage = (message, ...rest) => {
        if (message.type === "dispose") this.disposed = true;
        return send(message, ...rest);
      };
      this.port.close = () => {
        this.closed = true;
        return close();
      };
    }
    disconnect(...args) {
      this.disconnected = true;
      return super.disconnect(...args);
    }
  };
  nf.selection = async () => {
    const db = await new Promise((yes, no) => {
      const r = indexedDB.open("localtake-preferences");
      r.onupgradeneeded = () => {
        r.transaction.abort();
      };
      r.onerror = () => no(r.error);
      r.onsuccess = () => yes(r.result);
    });
    try {
      return await new Promise((yes, no) => {
        const t = db.transaction("handles", "readonly"),
          r = t.objectStore("handles").get("recordings");
        t.oncomplete = () => yes(r.result ?? null);
        t.onerror = t.onabort = () => no(t.error);
      });
    } finally {
      db.close();
    }
  };
  nf.root = async () => {
    const selection = await nf.selection();
    if (selection?.kind !== "folder")
      throw Error("Expected saved chosen-folder selection");
    return selection.root;
  };
  nf.selected = async () => {
    const s = await nf.selection();
    if (!s?.root) return null;
    const permission = await s.root.queryPermission({ mode: "readwrite" });
    return { kind: s.kind, name: s.root.name, permission };
  };
  nf.checkMarker = async () => {
    const root = await nf.root();
    const file = await (await root.getFileHandle(marker.name)).getFile();
    if ((await file.text()) !== marker.text)
      throw Error("The selected folder is not this run's fresh test folder");
    return true;
  };
  nf.file = async (relative) => {
    if (
      relative
        .split("/")
        .some((p) => !p || p === "." || p === ".." || p.includes("\\"))
    )
      throw Error("Unsafe relative path");
    const parts = relative.split("/");
    let dir = await nf.root();
    for (const p of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(p);
    const file = await (await dir.getFileHandle(parts.at(-1))).getFile();
    if (file.size > 128 * 1024 * 1024) throw Error("File observation bound");
    const bytes = await file.arrayBuffer(),
      hash = async (b) =>
        [...new Uint8Array(await crypto.subtle.digest("SHA-256", b))]
          .map((n) => n.toString(16).padStart(2, "0"))
          .join("");
    const chunks = [];
    for (let offset = 0; offset < bytes.byteLength; offset += 16 * 1024 * 1024)
      chunks.push(await hash(bytes.slice(offset, offset + 16 * 1024 * 1024)));
    return {
      path: relative,
      bytes: file.size,
      sha256: await hash(bytes),
      chunks,
      modifiedMs: file.lastModified,
      ...(relative.endsWith(".json")
        ? { json: JSON.parse(new TextDecoder().decode(bytes)) }
        : {}),
    };
  };
  nf.prefix = async () => {
    const paths = new Set();
    for (const worker of nf.recordings()) {
      if (worker.status?.segments < 2)
        throw Error("Two live commits are required");
      const base =
        [worker.area, worker.meta.recordingId, worker.meta.participantId].join(
          "/",
        ) + "/";
      const track = base + "tracks/" + worker.track.trackId + "/",
        epoch = track + worker.track.epochId + "/";
      paths.add(base + "recording.json");
      paths.add(track + "track.json");
      paths.add(epoch + "epoch.json");
      let dir = await nf.root();
      for (const p of epoch.split("/").filter(Boolean))
        dir = await dir.getDirectoryHandle(p);
      for await (const entry of dir.values())
        if (
          entry.kind === "file" &&
          /^\d{6}_.*\.segment\.json$/.test(entry.name) &&
          Number(entry.name.slice(0, 6)) < 2
        ) {
          const receipt = await nf.file(epoch + entry.name);
          paths.add(receipt.path);
          paths.add(epoch + receipt.json.fileName);
        }
    }
    const files = [];
    for (const relative of [...paths].sort())
      files.push(await nf.file(relative));
    return files;
  };
  nf.all = async () => {
    const paths = [];
    let entries = 0,
      total = 0;
    const walk = async (dir, prefix = "") => {
      for await (const entry of dir.values()) {
        if (++entries > 1500) throw Error("Inventory entry bound");
        if (!prefix && entry.name === "temp") continue;
        if (entry.kind === "directory")
          await walk(entry, prefix + entry.name + "/");
        else paths.push(prefix + entry.name);
      }
    };
    await walk(await nf.root());
    const files = [];
    for (const relative of paths.sort()) {
      const file = await nf.file(relative);
      total += file.bytes;
      if (total > 256 * 1024 * 1024) throw Error("Inventory byte bound");
      files.push(file);
    }
    return files;
  };
  if (mode === "opfs-rehearsal") {
    const root = await (
      await navigator.storage.getDirectory()
    ).getDirectoryHandle(opfsName, { create: true });
    try {
      await root.getFileHandle(marker.name);
    } catch (error) {
      if (error.name !== "NotFoundError") throw error;
      const writer = await (
        await root.getFileHandle(marker.name, { create: true })
      ).createWritable();
      await writer.write(marker.text);
      await writer.close();
    }
    window.showDirectoryPicker = async () => root;
  } else if (mode !== "native") throw Error("Unknown folder test mode");
  return true;
}
