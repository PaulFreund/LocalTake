import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";

const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const MAX_EXECUTABLE = 128 * 1024 * 1024;

function regularFile(filename, maximum) {
  const stat = fs.lstatSync(filename);
  assert(stat.isFile() && !stat.isSymbolicLink(), "Expected a regular file");
  assert(stat.size > 0 && stat.size <= maximum, "File exceeds the size budget");
  return stat;
}

export function validateMachO(bytes, arch) {
  assert(
    bytes.length >= 32 && bytes.length <= MAX_EXECUTABLE,
    "Invalid Mach-O size",
  );
  assert.equal(
    bytes.readUInt32LE(0),
    0xfeedfacf,
    "Expected a native 64-bit Mach-O",
  );
  const cpu = { arm64: 0x0100000c, x64: 0x01000007 }[arch];
  assert(cpu, "Unsupported host architecture");
  assert.equal(
    bytes.readUInt32LE(4),
    cpu,
    "Mach-O architecture differs from the host",
  );
  assert.equal(bytes.readUInt32LE(12), 2, "Expected MH_EXECUTE");
}

export function selectExecutable(stdout, manifest) {
  assert(
    Buffer.byteLength(stdout) <= 32 * 1024 * 1024,
    "Cargo log exceeds the budget",
  );
  const rows = stdout
    .split(/\r?\n/)
    .filter(Boolean)
    .map((line) => JSON.parse(line));
  assert(
    rows.some((row) => row.reason === "build-finished" && row.success),
    "Cargo did not finish successfully",
  );
  const artifacts = rows.filter(
    (row) =>
      row.reason === "compiler-artifact" &&
      row.executable &&
      row.target?.name === "localtake-native" &&
      row.target.kind?.includes("bin") &&
      row.profile?.test === false &&
      row.manifest_path &&
      path.resolve(row.manifest_path) === path.resolve(manifest),
  );
  assert.equal(
    artifacts.length,
    1,
    "Expected exactly one normal LocalTake executable",
  );
  return artifacts[0].executable;
}

export function reserveOutput(workspace) {
  const root = fs.realpathSync(workspace);
  const work = path.join(root, "work");
  if (!fs.existsSync(work)) fs.mkdirSync(work);
  const stat = fs.lstatSync(work);
  assert(
    stat.isDirectory() && !stat.isSymbolicLink(),
    "work must be a real workspace directory",
  );
  assert.equal(
    fs.realpathSync(work),
    work,
    "Unexpected work directory resolution",
  );
  return fs.mkdtempSync(path.join(work, "macos-dev-bundle-"));
}

export function createDevBundle({ workspace, executable, plistPath, arch }) {
  regularFile(executable, MAX_EXECUTABLE);
  regularFile(plistPath, 16384);
  const bytes = fs.readFileSync(executable);
  validateMachO(bytes, arch);
  const plist = fs.readFileSync(plistPath);
  assert(
    plist.includes(Buffer.from("<key>NSMicrophoneUsageDescription</key>")),
    "Missing microphone purpose",
  );
  assert(
    plist.includes(
      Buffer.from(
        "<key>CFBundleExecutable</key><string>localtake-native</string>",
      ),
    ),
    "Bundle executable mismatch",
  );
  const output = reserveOutput(workspace);
  const bundle = path.join(output, "LocalTake.app");
  const macos = path.join(bundle, "Contents", "MacOS");
  fs.mkdirSync(macos, { recursive: true });
  const target = path.join(macos, "localtake-native");
  const info = path.join(bundle, "Contents", "Info.plist");
  fs.writeFileSync(target, bytes, { flag: "wx", mode: 0o755 });
  fs.writeFileSync(info, plist, { flag: "wx", mode: 0o644 });
  assert.equal(
    digest(fs.readFileSync(target)),
    digest(bytes),
    "Executable copy differs",
  );
  assert.equal(
    digest(fs.readFileSync(info)),
    digest(plist),
    "Plist copy differs",
  );
  assert.equal(
    digest(fs.readFileSync(executable)),
    digest(bytes),
    "Build executable changed while packaging",
  );
  return {
    output,
    bundle,
    executable: { path: target, bytes: bytes.length, sha256: digest(bytes) },
    plist: { path: info, bytes: plist.length, sha256: digest(plist) },
    arch,
    signingPerformed: false,
    launched: false,
    captureImplemented: false,
  };
}
