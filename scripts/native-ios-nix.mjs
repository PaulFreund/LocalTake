// Reproduce the five cfg gates verified by TASK-0175 on iOS device/simulator.
// Only a private build-output copy changes; the Cargo registry/lock never do.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { gunzipSync } from "node:zlib";

const checksum =
  "cf20d2fde8ff38632c426f1165ed7436270b44f199fc55284c38276f9db47c3d";
const macOnly = (text) =>
  text.replace("cfg(apple_targets)", 'cfg(target_os = "macos")');
const patches = [
  {
    path: "src/sys/socket/mod.rs",
    before: "5060ee2b2e7ced785c1f8b58a1ff19f1ae4d9c646f46cf2cdc9c174f6c588936",
    after: "0fdac345f192857c9061a9bcdead0d771520522f083f51a5d07fc4604d178c03",
    matches: [
      "    #[cfg(apple_targets)]\n    KextControl = libc::SYSPROTO_CONTROL,",
    ],
  },
  {
    path: "src/sys/socket/sockopt.rs",
    before: "43d0fc74bf0c7d33ad550e250d05a5c26c3258c372b266fc466df1bb5cf2c6cf",
    after: "200df19e250536f67138e28a98a622a22704f6ead3f92735a136eda30d74706b",
    matches: [
      "#[cfg(apple_targets)]\nuse std::ffi::CString;",
      '#[cfg(apple_targets)]\n#[cfg(feature = "net")]\nsockopt_impl!(\n    /// Get the utun interface name.',
      '#[cfg(apple_targets)]\n#[cfg(feature = "net")]\nstruct GetCString<T: AsMut<[u8]>> {',
      '#[cfg(apple_targets)]\n#[cfg(feature = "net")]\nimpl<T: AsMut<[u8]>> Get<CString> for GetCString<T> {',
    ],
  },
];
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const patchSha = sha(JSON.stringify(patches));
const sorted = (files) =>
  [...files].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));

function locked(root) {
  const bytes = fs.readFileSync(path.join(root, "Cargo.lock"));
  const packages = bytes.toString("utf8").split(/\r?\n\[\[package\]\]\r?\n/);
  const nix = packages.filter((p) => /^name = "nix"$/m.test(p));
  assert.equal(
    nix.length,
    1,
    "Expected exactly the pinned nix package in Cargo.lock.",
  );
  for (const line of [
    'version = "0.31.3"',
    'source = "registry+https://github.com/rust-lang/crates.io-index"',
    `checksum = "${checksum}"`,
  ])
    assert(
      nix[0].split(/\r?\n/).includes(line),
      "Unsupported nix lock entry; no automatic update.",
    );
  return sha(bytes);
}

export function findNixArchive(
  cargoHome = process.env.CARGO_HOME || path.join(os.homedir(), ".cargo"),
) {
  const cache = path.join(cargoHome, "registry", "cache");
  for (const entry of fs.readdirSync(cache).sort()) {
    const file = path.join(cache, entry, "nix-0.31.3.crate");
    if (fs.existsSync(file) && fs.statSync(file).isFile()) return file;
  }
  throw new Error(
    "Locked nix-0.31.3.crate is absent from the Cargo cache; populate the locked iOS cache before this offline build.",
  );
}

// The pinned .crate has 126 regular GNU/ustar entries, with no links or
// extensions. Reject every other form instead of invoking an extraction tool.
export function unpackNixArchive(bytes) {
  assert.equal(sha(bytes), checksum, "nix archive does not match Cargo.lock.");
  const tar = gunzipSync(bytes, { maxOutputLength: 4 * 1024 * 1024 });
  const files = new Map();
  let at = 0;
  for (; at + 512 <= tar.length;) {
    const h = tar.subarray(at, at + 512);
    if (h.every((n) => n === 0)) break;
    const string = (a, b) =>
      h.subarray(a, b).toString("utf8").replace(/\0.*$/s, "");
    const octal = (a, b) => {
      const value = string(a, b).trim();
      assert(/^[0-7]+$/.test(value), "Invalid pinned tar number.");
      return Number.parseInt(value, 8);
    };
    const headerSum = h.reduce(
      (sum, n, i) => sum + (i >= 148 && i < 156 ? 32 : n),
      0,
    );
    assert.equal(headerSum, octal(148, 156), "Invalid pinned tar checksum.");
    assert(
      ["", "0"].includes(string(156, 157)),
      "Only regular crate files are accepted.",
    );
    const prefix = string(345, 500);
    const name = (prefix ? prefix + "/" : "") + string(0, 100);
    assert(name.startsWith("nix-0.31.3/"), "Unexpected crate root.");
    const relative = name.slice("nix-0.31.3/".length);
    assert(
      relative &&
        !relative.includes("\\") &&
        relative.split("/").every((p) => p && p !== "." && p !== ".."),
      "Unsafe crate path.",
    );
    assert(!files.has(relative), "Duplicate crate path.");
    const size = octal(124, 136);
    assert(at + 512 + size <= tar.length, "Truncated crate file.");
    files.set(relative, Buffer.from(tar.subarray(at + 512, at + 512 + size)));
    at += 512 + Math.ceil(size / 512) * 512;
  }
  assert(
    at < tar.length && tar.subarray(at).every((n) => n === 0),
    "Invalid tar terminator.",
  );
  assert.equal(files.size, 126, "Unexpected pinned crate inventory.");
  assert.equal(
    sha(files.get("Cargo.toml")),
    "36654c48d8a7941649b643d42b15750a0dd024095f8670b3e928c503339eefe6",
  );
  return files;
}

function patched(original) {
  const files = new Map(original);
  for (const patch of patches) {
    assert.equal(
      sha(files.get(patch.path)),
      patch.before,
      "Unexpected nix patch preimage.",
    );
    let text = files.get(patch.path).toString("utf8");
    for (const match of patch.matches) {
      assert.equal(
        text.split(match).length,
        2,
        "nix cfg match must be unique.",
      );
      text = text.replace(match, macOnly(match));
    }
    const bytes = Buffer.from(text);
    assert.equal(
      sha(bytes),
      patch.after,
      "nix patch differs from the iOS-verified fix.",
    );
    files.set(patch.path, bytes);
  }
  return files;
}

function inventory(files) {
  return sorted(files).map(([relative, bytes]) => ({
    path: relative,
    bytes: bytes.length,
    sha256: sha(bytes),
  }));
}

function verifyFiles(root, expected) {
  const seen = [];
  const walk = (directory, prefix = "") => {
    for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
      assert(
        !entry.isSymbolicLink(),
        "Linked override entries are not supported.",
      );
      const relative = prefix + entry.name;
      if (entry.isDirectory())
        walk(path.join(directory, entry.name), relative + "/");
      else {
        assert(
          entry.isFile() && expected.has(relative),
          "Unexpected override file.",
        );
        assert(
          fs
            .readFileSync(path.join(directory, entry.name))
            .equals(expected.get(relative)),
          `Override file changed: ${relative}`,
        );
        seen.push(relative);
      }
    }
  };
  assert(
    !fs.lstatSync(root).isSymbolicLink(),
    "Linked override root is not supported.",
  );
  walk(root);
  assert.equal(
    seen.length,
    expected.size,
    "Incomplete override; preserve it and choose a fresh build-output directory.",
  );
}

export function prepareNixOverride({
  root,
  outputRoot,
  archive = findNixArchive(),
}) {
  root = path.resolve(root);
  const lockSha = locked(root);
  const bytes = fs.readFileSync(archive);
  assert(bytes.length <= 1024 * 1024, "Unexpected crate archive size.");
  const original = unpackNixArchive(bytes);
  const files = patched(original);
  const directory = path.resolve(
    outputRoot,
    `nix-0.31.3-ios-${lockSha.slice(0, 12)}-${patchSha.slice(0, 12)}`,
  );
  const source = path.join(directory, "nix-0.31.3");
  const configPath = path.join(directory, "cargo-paths.toml");
  const config = `paths = [${JSON.stringify(source.replaceAll("\\", "/"))}]\n`;
  const proofPath = path.join(directory, "source-proof.json");
  const proof = {
    version: 1,
    lockSha256: lockSha,
    archiveSha256: checksum,
    patchSha256: patchSha,
    before: inventory(original),
    after: inventory(files),
  };
  if (fs.existsSync(directory)) {
    assert(
      !fs.lstatSync(directory).isSymbolicLink(),
      "Linked build directory is not supported.",
    );
    assert.deepEqual(
      JSON.parse(fs.readFileSync(proofPath, "utf8")),
      proof,
      "Existing override provenance differs; choose a fresh build-output directory.",
    );
  } else {
    fs.mkdirSync(path.dirname(directory), { recursive: true });
    fs.mkdirSync(directory);
    for (const [relative, data] of files) {
      const destination = path.join(source, ...relative.split("/"));
      fs.mkdirSync(path.dirname(destination), { recursive: true });
      fs.writeFileSync(destination, data, { flag: "wx" });
    }
    fs.writeFileSync(configPath, config, { flag: "wx" });
    fs.writeFileSync(proofPath, JSON.stringify(proof, null, 2) + "\n", {
      flag: "wx",
    });
  }
  verifyFiles(source, files);
  assert.equal(
    fs.readFileSync(configPath, "utf8"),
    config,
    "Cargo paths configuration changed.",
  );
  assert.equal(
    locked(root),
    lockSha,
    "Cargo.lock changed during override preparation.",
  );
  return {
    configPath,
    source,
    proofPath,
    lockSha256: lockSha,
    archiveSha256: checksum,
    patchSha256: patchSha,
  };
}

export function verifyNixOverride(root, configPath) {
  const directory = path.dirname(path.resolve(configPath));
  const lockSha = locked(path.resolve(root));
  assert.equal(
    path.basename(directory),
    `nix-0.31.3-ios-${lockSha.slice(0, 12)}-${patchSha.slice(0, 12)}`,
    "Cargo.lock or override identity changed during the iOS command.",
  );
  assert(
    fs.statSync(configPath).isFile(),
    "Missing Cargo paths configuration.",
  );
  // The expected directory already exists: preparation takes its read-only
  // verification branch, deriving every expected byte from the locked archive.
  const result = prepareNixOverride({
    root,
    outputRoot: path.dirname(directory),
  });
  assert.equal(result.configPath, path.resolve(configPath));
}

if (
  process.argv[1] &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  try {
    const [mode, root, argument, ...extra] = process.argv.slice(2);
    assert(
      root && argument && !extra.length,
      "Usage: native-ios-nix.mjs --prepare ROOT OUTPUT_ROOT | --verify ROOT CONFIG_PATH",
    );
    if (mode === "--prepare")
      console.log(
        prepareNixOverride({ root, outputRoot: argument }).configPath,
      );
    else if (mode === "--verify") verifyNixOverride(root, argument);
    else throw new Error("Unknown iOS nix preparation mode.");
  } catch (error) {
    console.error(`iOS nix preparation: ${error.message}`);
    process.exitCode = 2;
  }
}
