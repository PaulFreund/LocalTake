import { expect, it } from "vitest";
import {
  detectOs,
  downloadUrl,
  parseManifest,
  suggested,
} from "../apps/client/src/core/downloads.js";

const sha = "a".repeat(64);
const manifest = {
  release: "B45",
  packages: [
    { os: "windows", label: "Windows", file: "a.exe", bytes: 10, sha256: sha },
    { os: "macos", label: "macOS", file: "b.zip", bytes: 20, sha256: sha },
    { os: "android", label: "Android", file: "c.apk", bytes: 30, sha256: sha },
  ],
};

it("detects the visitor's system and suggests its package", () => {
  const m = parseManifest(manifest)!;
  const cases: [string, string, number, string | undefined][] = [
    ["Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/158", "Win32", 0, "a.exe"],
    ["Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", "MacIntel", 0, "b.zip"],
    ["Mozilla/5.0 (Linux; Android 14; Pixel 8)", "Linux armv8l", 5, "c.apk"],
    // iPadOS presents itself as a Mac with touch: no package, no wrong one.
    ["Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", "MacIntel", 5, undefined],
    ["Mozilla/5.0 (iPhone; CPU iPhone OS 18_0)", "iPhone", 5, undefined],
    ["Mozilla/5.0 (X11; Linux x86_64)", "Linux x86_64", 0, undefined],
  ];
  for (const [ua, platform, touch, file] of cases)
    expect(suggested(m, detectOs(ua, platform, touch))?.file).toBe(file);
});

it("drops malformed entries instead of offering them", () => {
  const m = parseManifest({
    packages: [
      ...manifest.packages,
      { os: "windows", file: "../x.exe", bytes: 1, sha256: sha },
      { os: "beos", file: "x.bin", bytes: 1, sha256: sha },
      { os: "linux", file: "x.tgz", bytes: 0, sha256: sha },
      { os: "linux", file: "x.tgz", bytes: 1, sha256: "nope" },
    ],
  })!;
  expect(m.packages.map((p) => p.file)).toEqual(["a.exe", "b.zip", "c.apk"]);
  expect(parseManifest({ packages: [] })).toBeUndefined();
  expect(parseManifest(null)).toBeUndefined();
  expect(downloadUrl(m.packages[0])).toBe("/downloads/a.exe");
});
