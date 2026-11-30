import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";

export const digest = (bytes) =>
  createHash("sha256").update(bytes).digest("hex");
export const loadJson = (file) =>
  JSON.parse(fs.readFileSync(file, "utf8").replace(/^\uFEFF/, ""));
export const saveJson = (file, value) =>
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + "\n", { flag: "wx" });

export function filePin(file) {
  const stat = fs.lstatSync(file);
  assert(
    stat.isFile() && !stat.isSymbolicLink() && stat.size <= 128 * 1024 * 1024,
    file,
  );
  const bytes = fs.readFileSync(file);
  assert.equal(bytes.length, stat.size);
  return { path: file, bytes: bytes.length, sha256: digest(bytes) };
}
export function verifyPin(expected) {
  assert.deepEqual(filePin(expected.path), expected, expected.path);
}
export function childPath(root, relative) {
  assert(typeof relative === "string" && !relative.includes("\\"));
  assert(
    relative.split("/").every((part) => part && part !== "." && part !== ".."),
  );
  const resolved = path.resolve(root, relative),
    rel = path.relative(root, resolved);
  assert(rel && !rel.startsWith("..") && !path.isAbsolute(rel));
  // Refuse directory junctions as well as file symlinks before reading media.
  let current = root;
  for (const part of relative.split("/")) {
    current = path.join(current, part);
    assert(!fs.lstatSync(current).isSymbolicLink(), current);
  }
  return resolved;
}
export function nativeInventory(root, names) {
  const files = [],
    paths = [];
  let entries = 0,
    total = 0;
  const walk = (dir, prefix = "") => {
    assert(!fs.lstatSync(dir).isSymbolicLink());
    for (const name of fs.readdirSync(dir).sort()) {
      assert(++entries <= 1500, "Native inventory entry bound");
      if (!prefix && name === "temp") continue;
      const relative = prefix + name,
        file = childPath(root, relative),
        stat = fs.lstatSync(file);
      if (stat.isDirectory()) walk(file, relative + "/");
      else {
        assert(stat.isFile());
        paths.push(relative);
      }
    }
  };
  if (names) paths.push(...names);
  else walk(root);
  for (const relative of [...new Set(paths)].sort()) {
    const file = childPath(root, relative),
      stat = fs.lstatSync(file);
    assert(stat.isFile() && stat.size <= 128 * 1024 * 1024);
    total += stat.size;
    assert(total <= 256 * 1024 * 1024, "Native inventory byte bound");
    const bytes = fs.readFileSync(file);
    assert.equal(bytes.length, stat.size);
    const chunks = [];
    for (let offset = 0; offset < bytes.length; offset += 16 * 1024 * 1024)
      chunks.push(digest(bytes.subarray(offset, offset + 16 * 1024 * 1024)));
    files.push({
      path: relative,
      bytes: bytes.length,
      sha256: digest(bytes),
      modifiedMs: Math.trunc(stat.mtimeMs),
      chunks,
      ...(relative.endsWith(".json")
        ? { json: JSON.parse(bytes.toString("utf8")) }
        : {}),
    });
  }
  return files;
}

export function verifyOriginals(files, meta, complete = false) {
  const base = `local/${meta.recordingId}/${meta.participantId}/`;
  const own = files.filter((file) => file.path.startsWith(base));
  assert.deepEqual(
    own.find((file) => file.path === base + "recording.json")?.json,
    meta,
  );
  const receipts = own.filter((file) => file.path.endsWith(".segment.json"));
  assert(receipts.length >= 4, "At least two confirmed segments per source");
  const tracks = new Map();
  for (const receipt of receipts) {
    const segment = receipt.json;
    assert.equal(segment.recordingId, meta.recordingId);
    assert.equal(segment.participantId, meta.participantId);
    assert(/^[^/\\]+\.(mp4|wav)$/.test(segment.fileName));
    const parent = receipt.path.slice(0, receipt.path.lastIndexOf("/") + 1);
    const media = own.find((file) => file.path === parent + segment.fileName);
    assert(media, segment.fileName);
    assert.equal(media.bytes, segment.byteLength);
    assert.equal(media.sha256, segment.sha256);
    const epoch = own.find((file) => file.path === parent + "epoch.json")?.json;
    assert(epoch);
    assert.equal(epoch.trackId, segment.trackId);
    assert.equal(epoch.epochId, segment.epochId);
    const key = segment.trackId + "/" + segment.epochId;
    if (!tracks.has(key)) tracks.set(key, { epoch, segments: [] });
    tracks.get(key).segments.push(segment);
  }
  assert.equal(tracks.size, 2);
  assert.deepEqual([...tracks.values()].map((t) => t.epoch.kind).sort(), [
    "audio",
    "video",
  ]);
  for (const track of tracks.values()) {
    track.segments.sort((a, b) => a.sequence - b.sequence);
    assert(track.segments.length >= 2);
    assert.deepEqual(
      track.segments.map((s) => s.sequence),
      track.segments.map((_, i) => i),
    );
  }
  if (complete) {
    const completion = own.find(
      (file) => file.path === base + "completion.json",
    )?.json;
    assert(completion);
    assert.equal(completion.recordingId, meta.recordingId);
    assert.equal(completion.participantId, meta.participantId);
    assert.deepEqual(completion.issues, []);
    assert.equal(completion.sources.length, 2);
    for (const source of completion.sources) {
      assert.equal(source.state, "saved");
      assert.equal(
        receipts.filter((r) => r.json.trackId === source.trackId).length,
        source.segments,
      );
    }
  }
  return {
    base,
    files: own,
    receipts: receipts.length,
    tracks: [...tracks.values()].map((t) => t.epoch),
  };
}

export function verifyArchive(files, meta, originals) {
  const catalogs = files.filter(
    (f) =>
      f.json?.type === "archive" &&
      f.json.inventory?.recording.recordingId === meta.recordingId &&
      f.json.inventory.recording.participantId === meta.participantId,
  );
  assert.equal(
    catalogs.length,
    1,
    "Exactly one archive catalog for the original identity",
  );
  const catalog = catalogs[0],
    value = catalog.json,
    base = value.path.join("/") + "/";
  assert.deepEqual(value.inventory.recording, meta);
  assert(value.inventory.complete && value.inventory.coverageVerified);
  assert.equal(value.inventory.segments.length, originals.receipts);
  for (const file of originals.files) {
    const relative = file.path.slice(originals.base.length),
      saved = value.originals.find((f) => f.path === relative);
    assert(saved, relative);
    assert.equal(saved.bytes, file.bytes);
    assert.equal(saved.hash, file.sha256);
  }
  assert.equal(value.files.length, 2);
  const exports = value.files.map((item) => {
    const file = files.find((f) => f.path === base + item.name);
    assert(file);
    assert.equal(file.bytes, item.bytes);
    assert.deepEqual(file.chunks, item.chunks);
    return file;
  });
  for (const item of value.metadataFiles) {
    const file = files.find((f) => f.path === base + "metadata/" + item.file);
    assert(file);
    assert.equal(file.bytes, item.bytes);
    assert.equal(file.sha256, item.hash);
    if (item.path === "derived/timeline.json") {
      assert.deepEqual(file.json.recording, meta);
      assert(file.json.complete);
      assert.deepEqual(file.json.issues, []);
      const ordered = (tracks) =>
        tracks.slice().sort((a, b) => a.epochId.localeCompare(b.epochId));
      assert.deepEqual(ordered(file.json.tracks), ordered(originals.tracks));
      assert.deepEqual(
        file.json.outputs.map((output) => output.file).sort(),
        value.files.map((output) => output.name).sort(),
      );
      for (const auxiliary of file.json.auxiliary) {
        const source = originals.files.find(
          (f) => f.path === originals.base + auxiliary.path,
        );
        assert(source);
        assert.deepEqual(auxiliary.data, source.json);
      }
    } else {
      const original = originals.files.find(
        (f) => f.path === originals.base + item.path,
      );
      assert(original);
      assert.equal(file.sha256, original.sha256);
    }
  }
  assert.equal(
    value.metadataFiles.filter((item) => item.path === "derived/timeline.json")
      .length,
    1,
  );
  for (const original of originals.files.filter((f) =>
    f.path.endsWith(".json"),
  ))
    assert(
      value.metadataFiles.some(
        (item) =>
          item.path === original.path.slice(originals.base.length) &&
          item.hash === original.sha256,
      ),
    );
  return { catalog, exports, metadataCount: value.metadataFiles.length };
}
