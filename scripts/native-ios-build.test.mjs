import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";

const bash =
  process.platform === "win32" ? "C:/Program Files/Git/bin/bash.exe" : "bash";
const script = "scripts/native-ios-build.bash";
const shellPath = (p) =>
  process.platform === "win32"
    ? p
        .replaceAll("\\", "/")
        .replace(/^([A-Za-z]):/, (_, drive) => "/" + drive.toLowerCase())
    : p;
const run = (...args) =>
  spawnSync(bash, [script, ...args], { encoding: "utf8", timeout: 10_000 });

test("device and both simulator architectures use distinct Rust targets", () => {
  for (const [platform, arch, target] of [
    ["iphoneos", "arm64", "aarch64-apple-ios"],
    ["iphonesimulator", "arm64", "aarch64-apple-ios-sim"],
    ["iphonesimulator", "x86_64", "x86_64-apple-ios"],
  ]) {
    for (const [configuration, profile] of [
      ["Debug", "debug"],
      ["Release", "release"],
    ]) {
      const result = run("--plan", platform, arch, configuration);
      assert.equal(result.status, 0, result.stderr);
      assert.equal(result.stdout, `${target}|${profile}\n`);
    }
  }
  const universal = run("--plan", "iphonesimulator", "arm64 x86_64", "Release");
  assert.equal(universal.status, 0, universal.stderr);
  assert.equal(
    universal.stdout,
    "aarch64-apple-ios-sim|release\nx86_64-apple-ios|release\n",
  );
});

test("invalid combinations fail before producing a partial plan or invoking tools", () => {
  for (const args of [
    ["--plan", "iphoneos", "x86_64", "Debug"],
    ["--plan", "iphoneos", "arm64 x86_64", "Debug"],
    ["--plan", "macosx", "arm64", "Debug"],
    ["--plan", "iphonesimulator", "", "Debug"],
    ["--plan", "iphonesimulator", "arm64 arm64", "Release"],
    ["--plan", "iphonesimulator", "arm64", "Profile"],
    ["--plan", "iphonesimulator", "arm64", "Debug", "extra"],
    ["--check", "x86_64-apple-darwin"],
    ["--check"],
    ["--install"],
  ]) {
    const result = run(...args);
    assert.equal(result.status, 2, `${args}: ${result.stderr}`);
    assert.equal(result.stdout, "");
    assert(result.stderr.trim());
  }
});

test("Xcode invocation rejects signing before touching compiler or output paths", () => {
  const result = spawnSync(bash, [script], {
    encoding: "utf8",
    timeout: 10_000,
    env: {
      ...process.env,
      PLATFORM_NAME: "iphoneos",
      ARCHS: "arm64",
      CONFIGURATION: "Debug",
      CODE_SIGNING_ALLOWED: "YES",
    },
  });
  assert.equal(result.status, 2);
  assert.match(result.stderr, /Only CODE_SIGNING_ALLOWED=NO/);
  assert.equal(result.stdout, "");
});

test(
  "a non-Mac cannot report an Apple compile check",
  { skip: process.platform === "darwin" },
  () => {
    const result = run("--check", "aarch64-apple-ios-sim");
    assert.equal(result.status, 2);
    assert.match(result.stderr, /actual Mac/);
    assert.equal(result.stdout, "");
  },
);

function syntheticTools() {
  fs.mkdirSync("work", { recursive: true });
  const root = fs.mkdtempSync(path.resolve("work/ios-builder-tools-"));
  const bin = path.join(root, "bin"),
    sdk = path.join(root, "fake SDK");
  fs.mkdirSync(bin);
  fs.mkdirSync(sdk);
  const bashEnv = path.join(root, "bash-env");
  fs.writeFileSync(
    bashEnv,
    `case "$OSTYPE" in msys*|cygwin*) task_test_bin=$(cygpath -u "$LOCALTAKE_TEST_BIN") ;; *) task_test_bin=$LOCALTAKE_TEST_BIN ;; esac\nexport PATH="$task_test_bin:$PATH"\n`,
    { flag: "wx" },
  );
  const log = path.join(root, "calls.jsonl"),
    program = path.join(root, "tools.mjs");
  fs.writeFileSync(
    program,
    `import fs from 'node:fs';import path from 'node:path';
const [tool,...args]=process.argv.slice(2),env=process.env;
const nativePath=p=>process.platform==='win32'?p.replace(new RegExp('^/([a-z])/','i'),'$1:/'):p;
fs.appendFileSync(env.LOCALTAKE_TEST_LOG,JSON.stringify({tool,args,jobs:env.CARGO_BUILD_JOBS,incremental:env.CARGO_INCREMENTAL,releaseDebug:env.CARGO_PROFILE_RELEASE_DEBUG,releaseStrip:env.CARGO_PROFILE_RELEASE_STRIP})+'\\n');
if(tool==='uname')console.log('Darwin');
else if(tool==='rustup')console.log('aarch64-apple-ios\\naarch64-apple-ios-sim\\nx86_64-apple-ios');
else if(tool==='xcrun'){
 if(args.includes('--show-sdk-path'))console.log(env.LOCALTAKE_TEST_SDK);
 if(args.includes('clang') && args.includes(env.LOCALTAKE_TEST_CLANG_FAIL_CONTRACT))process.exitCode=73;
 if(args.includes('lipo')){const out=args[args.indexOf('-output')+1];fs.mkdirSync(path.dirname(out),{recursive:true});fs.writeFileSync(out,'synthetic executable fixture');}
}else if(tool==='cargo'){
 const config=args[args.indexOf('--config')+1];
 if(env.LOCALTAKE_TEST_TAMPER==='yes'){const [source]=JSON.parse(fs.readFileSync(config,'utf8').replace(/^paths = /,''));fs.appendFileSync(path.join(source,'src/sys/socket/mod.rs'),'\\n// changed fake Cargo fixture\\n');}
 if(env.LOCALTAKE_TEST_CARGO_EXIT)process.exitCode=Number(env.LOCALTAKE_TEST_CARGO_EXIT);
 else if(args.includes('rustc')){const target=args[args.indexOf('--target')+1],profile=args.includes('--release')?'release':'debug',out=path.join(nativePath(env.CARGO_TARGET_DIR),target,profile,'localtake-native');fs.mkdirSync(path.dirname(out),{recursive:true});fs.writeFileSync(out,'synthetic Rust output');}
}else throw Error('Unexpected synthetic tool');
`,
    { flag: "wx" },
  );
  for (const name of ["uname", "rustup", "xcrun", "cargo"])
    fs.writeFileSync(
      path.join(bin, name),
      `#!/usr/bin/env bash\nexec "$LOCALTAKE_TEST_NODE" "$LOCALTAKE_TEST_TOOLS" ${name} "$@"\n`,
      { flag: "wx", mode: 0o755 },
    );
  const env = {
    ...process.env,
    PATH: bin + path.delimiter + process.env.PATH,
    BASH_ENV: bashEnv,
    LOCALTAKE_TEST_BIN: bin,
    LOCALTAKE_TEST_NODE: process.execPath,
    LOCALTAKE_TEST_TOOLS: program,
    LOCALTAKE_TEST_LOG: log,
    LOCALTAKE_TEST_SDK: sdk,
    CARGO_TARGET_DIR: path.join(root, "target"),
    CARGO_BUILD_JOBS: "2",
  };
  return {
    root,
    env,
    calls: () =>
      fs.readFileSync(log, "utf8").trim().split(/\r?\n/).map(JSON.parse),
  };
}

test("synthetic tools receive the private override and unsigned flags on check and Xcode paths", () => {
  const lock = fs.readFileSync("Cargo.lock");
  for (const mode of ["device-check", "simulator-check", "xcode-release"]) {
    const tools = syntheticTools();
    const args =
      mode === "xcode-release"
        ? []
        : [
            "--check",
            mode === "device-check"
              ? "aarch64-apple-ios"
              : "aarch64-apple-ios-sim",
          ];
    const result = spawnSync(bash, [script, ...args], {
      encoding: "utf8",
      timeout: 30_000,
      env: {
        ...tools.env,
        PLATFORM_NAME: "iphonesimulator",
        ARCHS: "arm64 x86_64",
        CONFIGURATION: "Release",
        CODE_SIGNING_ALLOWED: "NO",
        DERIVED_FILE_DIR: shellPath(path.join(tools.root, "derived")),
        TARGET_BUILD_DIR: shellPath(path.join(tools.root, "product")),
        EXECUTABLE_PATH: "LocalTake.app/LocalTake",
      },
    });
    assert.equal(result.status, 0, `${mode}: ${result.stderr}`);
    const calls = tools.calls(),
      cargo = calls.filter((c) => c.tool === "cargo");
    assert.equal(cargo.length, mode === "xcode-release" ? 2 : 1);
    for (const c of cargo) {
      assert.equal(c.args[0], "--config");
      assert(fs.statSync(c.args[1]).isFile());
      assert.equal(c.args[2], mode === "xcode-release" ? "rustc" : "check");
      assert(c.args.includes("--locked") && c.args.includes("--offline"));
      assert.equal(c.jobs, "2");
      assert.equal(c.incremental, "0");
      if (mode === "xcode-release") {
        assert(c.args.includes("--release"));
        assert.deepEqual(c.args.slice(-3), [
          "--",
          "-C",
          "link-arg=-Wl,-no_adhoc_codesign",
        ]);
      }
    }
    if (mode === "xcode-release") {
      assert.equal(cargo[0].args[1], cargo[1].args[1]);
      assert.deepEqual(
        cargo.map((c) => c.args[c.args.indexOf("--target") + 1]),
        ["aarch64-apple-ios-sim", "x86_64-apple-ios"],
      );
      assert(
        fs.existsSync(path.join(tools.root, "product/LocalTake.app/LocalTake")),
      );
    } else
      assert.equal(
        calls.filter((c) => c.tool === "xcrun" && c.args.includes("clang"))
          .length,
        3,
      );
    assert(
      !calls.some(
        (c) => c.args.includes("codesign") || c.args.includes("install"),
      ),
    );
    assert(fs.readFileSync("Cargo.lock").equals(lock));
  }
});

test("a rejected VideoToolbox SDK contract prevents any Cargo check", () => {
  const tools = syntheticTools();
  const result = spawnSync(bash, [script, "--check", "aarch64-apple-ios-sim"], {
    encoding: "utf8",
    timeout: 30_000,
    env: {
      ...tools.env,
      LOCALTAKE_TEST_CLANG_FAIL_CONTRACT: "tests/ios-video-encoder/abi.m",
    },
  });
  assert.equal(result.status, 73, result.stderr);
  const calls = tools.calls();
  assert.equal(
    calls.filter((c) => c.tool === "xcrun" && c.args.includes("clang")).length,
    3,
  );
  assert(!calls.some((c) => c.tool === "cargo"));
});

test("synthetic Cargo failures retain their exit code and private-source tampering is rejected", () => {
  const lock = fs.readFileSync("Cargo.lock");
  for (const tamper of [false, true]) {
    const tools = syntheticTools();
    const result = spawnSync(bash, [script, "--check", "aarch64-apple-ios"], {
      encoding: "utf8",
      timeout: 30_000,
      env: {
        ...tools.env,
        LOCALTAKE_TEST_CARGO_EXIT: tamper ? "" : "101",
        LOCALTAKE_TEST_TAMPER: tamper ? "yes" : "no",
      },
    });
    assert.equal(result.status, tamper ? 2 : 101, result.stderr);
    assert.equal(tools.calls().filter((c) => c.tool === "cargo").length, 1);
    if (tamper)
      assert.match(
        result.stderr,
        /Override file changed|dependency bytes changed/,
      );
    assert(fs.readFileSync("Cargo.lock").equals(lock));
  }
});

// dSYM regression cases (TASK-0155 /371).
for (const [configuration, format, expectedSymbols] of [
  ["Debug", "dwarf", false],
  ["Debug", "dwarf-with-dsym", true],
  ["Release", "dwarf", true],
]) {
  test(`${configuration}/${format} packages the program and preserves requested archive symbols`, () => {
    const lock = fs.readFileSync("Cargo.lock");
    const tools = syntheticTools();
    const result = spawnSync(bash, [script], {
      encoding: "utf8",
      timeout: 30_000,
      env: {
        ...tools.env,
        PLATFORM_NAME: "iphoneos",
        ARCHS: "arm64",
        CONFIGURATION: configuration,
        CODE_SIGNING_ALLOWED: "NO",
        DEBUG_INFORMATION_FORMAT: format,
        CARGO_PROFILE_RELEASE_DEBUG: "",
        CARGO_PROFILE_RELEASE_STRIP: "symbols",
        DERIVED_FILE_DIR: shellPath(path.join(tools.root, "derived")),
        TARGET_BUILD_DIR: shellPath(path.join(tools.root, "product")),
        EXECUTABLE_PATH: "LocalTake.app/LocalTake",
        DWARF_DSYM_FOLDER_PATH: shellPath(path.join(tools.root, "symbols")),
        DWARF_DSYM_FILE_NAME: "LocalTake.app.dSYM",
      },
    });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(
      fs.readFileSync(path.join(tools.root, "product/LocalTake.app/LocalTake"), "utf8"),
      "synthetic executable fixture",
    );
    const calls = tools.calls();
    const symbols = calls.filter((c) => c.tool === "xcrun" && c.args[0] === "dsymutil");
    assert.equal(symbols.length, expectedSymbols ? 1 : 0);
    if (expectedSymbols) {
      assert.deepEqual(symbols[0].args.map((arg, index) =>
        index === 1 || index === 3 ? path.resolve(arg) : arg), [
        "dsymutil",
        path.resolve(tools.root, "product/LocalTake.app/LocalTake"),
        "-o",
        path.resolve(tools.root, "symbols/LocalTake.app.dSYM"),
      ]);
    }
    const cargo = calls.filter((c) => c.tool === "cargo");
    assert.equal(cargo.length, 1);
    if (configuration === "Release") {
      assert(cargo[0].args.includes("--release"));
      assert.equal(cargo[0].releaseDebug, "1");
      assert.equal(cargo[0].releaseStrip, "none");
    }
    assert(!calls.some((c) => c.args.includes("codesign") || c.args.includes("install")));
    assert(fs.readFileSync("Cargo.lock").equals(lock));
  });
}
