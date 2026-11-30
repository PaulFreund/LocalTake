// Local development packaging only. Never signs, installs, launches or captures.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
import {
  createDevBundle,
  reserveOutput,
  selectExecutable,
} from "./lib/macos-dev-bundle.mjs";

const args = process.argv.slice(2);
if (args.length > 1 || (args.length === 1 && args[0] !== "--offline")) {
  console.error("Usage: node scripts/native-macos-dev-bundle.mjs [--offline]");
  process.exitCode = 2;
} else if (process.platform !== "darwin") {
  console.error(
    "Requires a Mac with existing Rust/Xcode tools and Node.js; no build attempted.",
  );
  process.exitCode = 2;
} else {
  const workspace = path.resolve(
    path.dirname(fileURLToPath(import.meta.url)),
    "..",
  );
  const plistPath = path.join(workspace, "apps/native/macos/Info.plist");
  function lint(plist) {
    const check = spawnSync("/usr/bin/plutil", ["-lint", plist], {
      encoding: "utf8",
      timeout: 30000,
    });
    if (check.error || check.status !== 0)
      throw new Error(`plutil failed: ${check.stderr ?? check.error}`);
  }
  try {
    lint(plistPath);
    const result = spawnSync(
      "cargo",
      [
        "build",
        "-p",
        "localtake-native",
        "--bin",
        "localtake-native",
        "--locked",
        "--message-format=json",
        ...args,
      ],
      {
        cwd: workspace,
        encoding: "utf8",
        maxBuffer: 32 * 1024 * 1024,
        env: {
          ...process.env,
          CARGO_BUILD_JOBS: "2",
          CARGO_INCREMENTAL: "0",
          CARGO_PROFILE_DEV_DEBUG: "0",
          MACOSX_DEPLOYMENT_TARGET: "12.0",
        },
      },
    );
    if (result.error || result.status !== 0) {
      const output = reserveOutput(workspace);
      fs.writeFileSync(
        path.join(output, "cargo-stdout.jsonl"),
        result.stdout ?? "",
        { flag: "wx" },
      );
      fs.writeFileSync(
        path.join(output, "cargo-stderr.txt"),
        result.stderr ?? "",
        { flag: "wx" },
      );
      throw new Error(
        `Cargo failed (${result.status ?? result.error?.code}); logs retained in ${output}`,
      );
    }
    const executable = selectExecutable(
      result.stdout,
      path.join(workspace, "apps/native/Cargo.toml"),
    );
    const receipt = createDevBundle({
      workspace,
      executable,
      plistPath,
      arch: process.arch,
    });
    fs.writeFileSync(
      path.join(receipt.output, "cargo-stdout.jsonl"),
      result.stdout,
      { flag: "wx" },
    );
    fs.writeFileSync(
      path.join(receipt.output, "cargo-stderr.txt"),
      result.stderr,
      { flag: "wx" },
    );
    lint(receipt.plist.path);
    fs.writeFileSync(
      path.join(receipt.output, "bundle.json"),
      JSON.stringify(receipt, null, 2) + "\n",
      { flag: "wx" },
    );
    console.log(JSON.stringify(receipt, null, 2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
