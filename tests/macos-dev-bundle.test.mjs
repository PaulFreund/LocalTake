// Synthetic header/filesystem fixtures only, never Mac compilation or app launch.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { spawnSync } from "node:child_process";
import {
  createDevBundle,
  selectExecutable,
  validateMachO,
} from "../scripts/lib/macos-dev-bundle.mjs";

const workspace = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
);
const root = fs.mkdtempSync(path.join(workspace, "work/macos-bundle-test-"));
function header(arch = "arm64") {
  const bytes = Buffer.alloc(40);
  bytes.writeUInt32LE(0xfeedfacf, 0);
  bytes.writeUInt32LE(arch === "arm64" ? 0x0100000c : 0x01000007, 4);
  bytes.writeUInt32LE(2, 12);
  return bytes;
}
const plistPath = path.join(workspace, "apps/native/macos/Info.plist");
const executable = path.join(root, "synthetic-macho");
fs.writeFileSync(executable, header(), { flag: "wx" });

test("accepts only a native 64-bit executable header with matching architecture", () => {
  validateMachO(header(), "arm64");
  validateMachO(header("x64"), "x64");
  assert.throws(() => validateMachO(header(), "x64"));
  assert.throws(() => validateMachO(header(), "ia32"));
  assert.throws(() => validateMachO(Buffer.from("MZ Windows"), "arm64"));
  assert.throws(() => validateMachO(Buffer.alloc(40), "arm64"));
  const library = header();
  library.writeUInt32LE(6, 12);
  assert.throws(() => validateMachO(library, "arm64"));
});

const manifest = path.join(workspace, "apps/native/Cargo.toml");
const artifact = {
  reason: "compiler-artifact",
  target: { name: "localtake-native", kind: ["bin"] },
  profile: { test: false },
  manifest_path: manifest,
  executable,
};
const log = (rows) => rows.map((r) => JSON.stringify(r)).join("\n");
const finished = { reason: "build-finished", success: true };
test("selects exactly the normal executable from a successful Cargo build", () => {
  assert.equal(
    selectExecutable(log([artifact, finished]), manifest),
    executable,
  );
  assert.throws(() => selectExecutable(log([artifact]), manifest));
  assert.throws(() =>
    selectExecutable(log([artifact, artifact, finished]), manifest),
  );
  assert.throws(() =>
    selectExecutable(
      log([{ ...artifact, profile: { test: true } }, finished]),
      manifest,
    ),
  );
  assert.throws(() =>
    selectExecutable(
      log([{ ...artifact, manifest_path: "other/Cargo.toml" }, finished]),
      manifest,
    ),
  );
  assert.throws(() => selectExecutable("not json", manifest));
});

test("creates unique local bundle copies and preserves executable, plist and older outputs", () => {
  const before = fs.readFileSync(executable),
    plist = fs.readFileSync(plistPath);
  const first = createDevBundle({
    workspace: root,
    executable,
    plistPath,
    arch: "arm64",
  });
  const second = createDevBundle({
    workspace: root,
    executable,
    plistPath,
    arch: "arm64",
  });
  assert.notEqual(first.output, second.output);
  for (const receipt of [first, second]) {
    assert.deepEqual(fs.readFileSync(receipt.executable.path), before);
    assert.deepEqual(fs.readFileSync(receipt.plist.path), plist);
    assert.equal(receipt.signingPerformed, false);
    assert.equal(receipt.launched, false);
    assert.equal(receipt.captureImplemented, false);
  }
  assert.deepEqual(fs.readFileSync(executable), before);
  assert.deepEqual(fs.readFileSync(plistPath), plist);
});

test("invalid executable or plist is rejected before reserving an output", () => {
  const isolated = path.join(root, "invalid");
  fs.mkdirSync(isolated);
  assert.throws(() =>
    createDevBundle({
      workspace: isolated,
      executable,
      plistPath,
      arch: "x64",
    }),
  );
  assert(!fs.existsSync(path.join(isolated, "work")));
  const empty = path.join(root, "empty.plist");
  fs.writeFileSync(empty, "");
  assert.throws(() =>
    createDevBundle({
      workspace: isolated,
      executable,
      plistPath: empty,
      arch: "arm64",
    }),
  );
  assert(!fs.existsSync(path.join(isolated, "work")));
});

test("source template contains microphone and camera purposes without signing/sandbox changes", () => {
  const plist = fs.readFileSync(plistPath, "utf8");
  assert.match(
    plist,
    /<key>NSCameraUsageDescription<\/key>\s*<string>[^<]+<\/string>/,
  );
  assert.match(
    plist,
    /<key>NSMicrophoneUsageDescription<\/key>\s*<string>[^<]+<\/string>/,
  );
  assert.match(
    plist,
    /<key>CFBundleIdentifier<\/key><string>dev\.localtake\.native<\/string>/,
  );
  assert(
    !/com\.apple\.security|DEVELOPMENT_TEAM/.test(
      plist,
    ),
  );
});

test(
  "production CLI refuses this non-Mac host without a build or output",
  { skip: process.platform === "darwin" },
  () => {
    const result = spawnSync(
      process.execPath,
      [path.join(workspace, "scripts/native-macos-dev-bundle.mjs")],
      { encoding: "utf8" },
    );
    assert.equal(result.status, 2);
    assert.match(result.stderr, /no build attempted/);
    assert.equal(result.stdout, "");
  },
);
