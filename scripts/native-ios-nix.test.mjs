import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import test from "node:test";
import {
  findNixArchive,
  prepareNixOverride,
  unpackNixArchive,
  verifyNixOverride,
} from "./native-ios-nix.mjs";

const sha = (b) => createHash("sha256").update(b).digest("hex");
const archive = findNixArchive();
const archiveBefore = fs.readFileSync(archive);
const root = process.cwd();
const lockBefore = fs.readFileSync("Cargo.lock");
const fresh = () => {
  fs.mkdirSync("work", { recursive: true });
  return fs.mkdtempSync(path.resolve("work/ios-nix-test-"));
};

test("the real locked crate produces exactly the two iOS-verified source postimages", () => {
  const outputRoot = path.join(fresh(), "output with spaces ' and unicode ä");
  const result = prepareNixOverride({ root, outputRoot, archive });
  const proof = JSON.parse(fs.readFileSync(result.proofPath, "utf8"));
  assert.equal(proof.before.length, 126);
  assert.equal(proof.after.length, 126);
  const changed = proof.after.filter(
    (f, i) => f.sha256 !== proof.before[i].sha256,
  );
  assert.deepEqual(
    changed.map((f) => f.path),
    ["src/sys/socket/mod.rs", "src/sys/socket/sockopt.rs"],
  );
  assert.equal(
    changed[0].sha256,
    "0fdac345f192857c9061a9bcdead0d771520522f083f51a5d07fc4604d178c03",
  );
  assert.equal(
    changed[1].sha256,
    "200df19e250536f67138e28a98a622a22704f6ead3f92735a136eda30d74706b",
  );
  assert.deepEqual(
    proof.after.find((f) => f.path === "Cargo.toml"),
    proof.before.find((f) => f.path === "Cargo.toml"),
  );
  assert.equal(
    sha(fs.readFileSync(path.join(result.source, "Cargo.toml"))),
    "36654c48d8a7941649b643d42b15750a0dd024095f8670b3e928c503339eefe6",
  );
  const config = fs.readFileSync(result.configPath, "utf8");
  assert.equal(
    config,
    `paths = [${JSON.stringify(result.source.replaceAll("\\", "/"))}]\n`,
  );
  const before = fs.statSync(result.proofPath).mtimeMs;
  assert.deepEqual(prepareNixOverride({ root, outputRoot, archive }), result);
  verifyNixOverride(root, result.configPath);
  assert.equal(fs.statSync(result.proofPath).mtimeMs, before);
  assert(fs.readFileSync(archive).equals(archiveBefore));
  assert(fs.readFileSync("Cargo.lock").equals(lockBefore));
});

test("wrong lock checksum or version cannot create an override", () => {
  for (const [find, replacement] of [
    [
      "cf20d2fde8ff38632c426f1165ed7436270b44f199fc55284c38276f9db47c3d",
      "0".repeat(64),
    ],
    ['name = "nix"\nversion = "0.31.3"', 'name = "nix"\nversion = "0.31.4"'],
  ]) {
    const workspace = fresh();
    const contents = lockBefore.toString().replace(find, replacement);
    assert.notEqual(contents, lockBefore.toString());
    fs.writeFileSync(path.join(workspace, "Cargo.lock"), contents, {
      flag: "wx",
    });
    const outputRoot = path.join(workspace, "output");
    assert.throws(
      () => prepareNixOverride({ root: workspace, outputRoot, archive }),
      /Unsupported nix lock entry/,
    );
    assert(!fs.existsSync(outputRoot));
  }
});

test("a corrupt cached archive is rejected before extraction or output creation", () => {
  const workspace = fresh(),
    bad = path.join(workspace, "nix.crate");
  const contents = Buffer.from(archiveBefore);
  contents[contents.length - 20] ^= 1;
  fs.writeFileSync(bad, contents, { flag: "wx" });
  const outputRoot = path.join(workspace, "output");
  assert.throws(
    () => prepareNixOverride({ root, outputRoot, archive: bad }),
    /does not match Cargo.lock/,
  );
  assert(!fs.existsSync(outputRoot));
  assert(fs.readFileSync(archive).equals(archiveBefore));
});

test("modified or extra private source files fail reuse and post-Cargo verification", () => {
  for (const extra of [false, true]) {
    const outputRoot = fresh();
    const result = prepareNixOverride({ root, outputRoot, archive });
    const target = path.join(
      result.source,
      extra ? "unexpected.rs" : "src/sys/socket/mod.rs",
    );
    fs.writeFileSync(target, "changed fixture\n");
    assert.throws(
      () => verifyNixOverride(root, result.configPath),
      /Override file changed|Unexpected override file/,
    );
    assert.throws(
      () => prepareNixOverride({ root, outputRoot, archive }),
      /Override file changed|Unexpected override file/,
    );
    assert.equal(fs.readFileSync(target, "utf8"), "changed fixture\n");
  }
});

test("changed paths configuration and missing files cannot be silently repaired", () => {
  const result = prepareNixOverride({ root, outputRoot: fresh(), archive });
  fs.writeFileSync(result.configPath, 'paths = ["different"]\n');
  assert.throws(
    () => verifyNixOverride(root, result.configPath),
    /configuration changed/,
  );
  assert.equal(
    fs.readFileSync(result.configPath, "utf8"),
    'paths = ["different"]\n',
  );
  const other = prepareNixOverride({ root, outputRoot: fresh(), archive });
  // Move only an owned synthetic test copy, keeping the negative bytes.
  const file = path.join(other.source, "src/sys/socket/mod.rs");
  const retained = path.join(path.dirname(other.configPath), "retained-mod.rs");
  assert(path.resolve(file).startsWith(path.resolve("work") + path.sep));
  assert(path.resolve(retained).startsWith(path.resolve("work") + path.sep));
  fs.renameSync(file, retained);
  assert.throws(
    () => verifyNixOverride(root, other.configPath),
    /Incomplete override/,
  );
  assert(fs.existsSync(retained) && !fs.existsSync(file));
});

test("post-Cargo verification detects lock changes and keeps the failed state", () => {
  const workspace = fresh();
  fs.writeFileSync(path.join(workspace, "Cargo.lock"), lockBefore, {
    flag: "wx",
  });
  const result = prepareNixOverride({
    root: workspace,
    outputRoot: path.join(workspace, "output"),
    archive,
  });
  fs.appendFileSync(
    path.join(workspace, "Cargo.lock"),
    "\n# changed test lock\n",
  );
  assert.throws(
    () => verifyNixOverride(workspace, result.configPath),
    /Cargo.lock or override identity changed/,
  );
  assert(
    fs
      .readFileSync(path.join(workspace, "Cargo.lock"), "utf8")
      .endsWith("# changed test lock\n"),
  );
  assert(fs.readFileSync("Cargo.lock").equals(lockBefore));
});
