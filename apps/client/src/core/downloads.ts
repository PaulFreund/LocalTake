// Desktop/mobile app packages published next to the Web client (Paul 30.11.:
// download button suggesting the current OS plus all other packages). The
// files live in /downloads on the server; this module only reads its manifest.

export type DownloadOs = "windows" | "macos" | "android" | "ios" | "linux";
export type DownloadPackage = {
  os: DownloadOs;
  label: string;
  arch: string;
  kind: string;
  file: string;
  bytes: number;
  sha256: string;
  note: string;
};
export type DownloadManifest = {
  release: string;
  packages: DownloadPackage[];
};

const OS = new Set<DownloadOs>(["windows", "macos", "android", "ios", "linux"]);
const text = (value: unknown, max = 300) =>
  typeof value === "string" && value.length <= max ? value : undefined;

/** Strict reading: anything unexpected is dropped, nothing is invented. */
export function parseManifest(value: unknown): DownloadManifest | undefined {
  const raw = value as { release?: unknown; packages?: unknown } | null;
  if (!raw || typeof raw !== "object" || !Array.isArray(raw.packages))
    return undefined;
  const packages = raw.packages.flatMap((entry): DownloadPackage[] => {
    const p = entry as Record<string, unknown> | null;
    if (!p || typeof p !== "object") return [];
    const os = p.os as DownloadOs;
    const file = text(p.file, 120);
    const sha256 = text(p.sha256, 64);
    if (
      !OS.has(os) ||
      !file ||
      !/^[A-Za-z0-9._-]+$/.test(file) ||
      !sha256 ||
      !/^[0-9a-f]{64}$/.test(sha256) ||
      typeof p.bytes !== "number" ||
      !Number.isSafeInteger(p.bytes) ||
      p.bytes <= 0
    )
      return [];
    return [
      {
        os,
        file,
        sha256,
        bytes: p.bytes,
        label: text(p.label, 40) ?? os,
        arch: text(p.arch) ?? "",
        kind: text(p.kind) ?? "",
        note: text(p.note) ?? "",
      },
    ];
  });
  if (!packages.length) return undefined;
  return { release: text(raw.release, 40) ?? "", packages };
}

/** Best guess of the visitor's system; iPadOS reports itself as a Mac. */
export function detectOs(
  userAgent: string,
  platform = "",
  touchPoints = 0,
): DownloadOs | undefined {
  const ua = userAgent.toLowerCase();
  const p = platform.toLowerCase();
  if (ua.includes("android")) return "android";
  if (/iphone|ipad|ipod/.test(ua)) return "ios";
  if (ua.includes("mac") || p.includes("mac"))
    return touchPoints > 1 ? "ios" : "macos";
  if (ua.includes("windows") || p.includes("win")) return "windows";
  if (ua.includes("linux") || p.includes("linux")) return "linux";
  return undefined;
}

export function suggested(manifest: DownloadManifest, os?: DownloadOs) {
  return manifest.packages.find((p) => p.os === os);
}

export function sizeText(bytes: number) {
  return `${(bytes / 1_000_000).toLocaleString("de-DE", { maximumFractionDigits: 1 })} MB`;
}

export function downloadUrl(p: DownloadPackage) {
  return `/downloads/${encodeURIComponent(p.file)}`;
}
