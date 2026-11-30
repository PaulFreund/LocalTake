import { describe, expect, it } from "vitest";
import { randomUUID } from "node:crypto";
import {
  screenPreviewSource,
  previewSize,
  screenPreviewPixels,
  ScreenPreviewPainter,
} from "../apps/client/src/export/screen-preview-color.js";
import { exportScreenPreviews } from "../apps/client/src/export/exporter.js";
import { claimScreenPreview } from "../apps/client/src/studio/screen-preview-owner.js";
import type { TrackMeta } from "../packages/protocol/src/index.js";
import { MemoryDirectory } from "./helpers/memory-files.js";

const track: TrackMeta = {
  formatVersion: 1,
  trackId: randomUUID(),
  epochId: randomUUID(),
  label: "Generated screen",
  kind: "screen",
  codec: "avc",
  width: 1280,
  height: 720,
  localStartMs: 0,
  clock: {
    id: randomUUID(),
    epoch: "generated",
    localMs: 0,
    offsetMs: 0,
    drift: 1,
    uncertaintyMs: 1,
    samples: 3,
  },
  settings: {
    nativeScreenInput: "sdr-srgb-bgra8-to-bt709-limited-nv12-v1",
    nativeScreenGeometry: "exact-even-no-scaling",
    nativeScreenSps: "bt709-limited-centered-chroma-variable-cadence",
  },
};
const reference = (Y: number, U: number, V: number) => {
  const luma = (Y - 16) / 219,
    cb = (U - 128) / 224,
    cr = (V - 128) / 224;
  const r = luma + (2 - 2 * 0.2126) * cr,
    b = luma + (2 - 2 * 0.0722) * cb;
  const g = (luma - 0.2126 * r - 0.0722 * b) / 0.7152;
  return [r, g, b].map((code) => {
    const value = Math.max(0, Math.min(1, code)),
      linear =
        value < 0.081
          ? value / 4.5
          : Math.pow((value + 0.099) / 1.099, 1 / 0.45);
    return Math.round(
      255 *
        (linear <= 0.0031308
          ? linear * 12.92
          : 1.055 * Math.pow(linear, 1 / 2.4) - 0.055),
    );
  });
};
function fakeFrame(
  overrides: Record<string, unknown> = {},
  pending?: Promise<void>,
) {
  let closes = 0,
    copies = 0;
  const buffers: Uint8Array[] = [],
    value = {
      visibleRect: { x: 0, y: 0, width: 2, height: 2 },
      displayWidth: 2,
      displayHeight: 2,
      format: "NV12",
      colorSpace: {
        primaries: "bt709",
        transfer: "bt709",
        matrix: "bt709",
        fullRange: false,
      },
      allocationSize: () => 6,
      copyTo: async (
        target: Uint8Array,
        options: { layout: { offset: number; stride: number }[] },
      ) => {
        copies++;
        buffers.push(target);
        await pending;
        target.set([115, 115, 115, 115, 128, 128]);
        return options.layout;
      },
      close: () => {
        closes++;
      },
      ...overrides,
    };
  return {
    frame: value as unknown as VideoFrame,
    get closes() {
      return closes;
    },
    get copies() {
      return copies;
    },
    buffers,
  };
}
function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((r) => {
    resolve = r;
  });
  return { promise, resolve };
}
async function writeJson(
  folder: MemoryDirectory,
  name: string,
  value: unknown,
) {
  const file = await folder.getFileHandle(name, { create: true });
  const writable = await file.createWritable();
  await writable.write(new TextEncoder().encode(JSON.stringify(value)));
  await writable.close();
}
const timeline = () => ({
  formatVersion: 1,
  recording: {
    formatVersion: 1,
    recordingId: randomUUID(),
    participantId: randomUUID(),
    participantName: "Own generated",
    createdAt: "2026-11-16T00:00:00.000Z",
    appVersion: "test",
    trackIds: [track.trackId],
  },
  complete: true,
  issues: [],
  tracks: [track],
  outputs: [
    {
      file: "screen.mp4",
      trackId: track.trackId,
      epochId: track.epochId,
      mediaStartUs: 0,
      localStartMs: 0,
      durationUs: 1000000,
    },
  ],
});

describe("native screen export preview", () => {
  it("requires exact native source provenance, even bounded geometry and a screen AVC track", () => {
    const before = structuredClone(track);
    expect(screenPreviewSource(track)).toEqual({ width: 1280, height: 720 });
    expect(track).toEqual(before);
    for (const change of [
      { kind: "video" },
      { codec: "pcm-f32" },
      { width: 1279 },
      { height: 2162 },
      { width: 3842 },
      { width: -2 },
      { width: 2.5 },
      { settings: {} },
      { settings: { ...track.settings, nativeScreenSps: "future" } },
    ])
      expect(
        screenPreviewSource({ ...track, ...change } as TrackMeta),
      ).toBeUndefined();
    expect(previewSize({ width: 3840, height: 2160 })).toEqual({
      width: 640,
      height: 360,
    });
    expect(previewSize({ width: 1080, height: 1920 })).toEqual({
      width: 202,
      height: 360,
    });
  });
  it("matches independent normalized equations for 1024 color tuples in both packed layouts without changing input", () => {
    let seed = 155464;
    for (let i = 0; i < 1024; i++) {
      const tuple = Array.from({ length: 3 }, () => {
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
        return seed >>> 24;
      });
      for (const format of ["I420", "NV12"] as const) {
        const raw = Uint8Array.from([
            tuple[0],
            tuple[0],
            tuple[0],
            tuple[0],
            tuple[1],
            tuple[2],
          ]),
          old = raw.slice(),
          rgba = new Uint8ClampedArray(16);
        screenPreviewPixels({ width: 2, height: 2 }, format, raw, rgba);
        const expected = reference(...(tuple as [number, number, number]));
        for (let p = 0; p < 4; p++)
          for (let c = 0; c < 3; c++)
            expect(Math.abs(rgba[p * 4 + c] - expected[c])).toBeLessThanOrEqual(
              1,
            );
        expect(rgba[3]).toBe(255);
        expect(raw).toEqual(old);
      }
    }
  });
  it("maps all neutral code values monotonically, including the observed gray115 -> sRGB128", () => {
    let previous = -1;
    for (let y = 0; y <= 255; y++) {
      const out = screenPreviewPixels(
        { width: 2, height: 2 },
        "NV12",
        Uint8Array.from([y, y, y, y, 128, 128]),
        new Uint8ClampedArray(16),
      );
      expect(out.pixels[0]).toBeGreaterThanOrEqual(previous);
      expect(
        Math.abs(out.pixels[0] - reference(y, 128, 128)[0]),
      ).toBeLessThanOrEqual(1);
      previous = out.pixels[0];
      if (y === 115) expect(out.pixels[0]).toBe(128);
    }
  });
  it("uses the correct spatial luma and shared 2x2 chroma; rejects malformed buffers and geometry", () => {
    const luma = [50, 70, 100, 130, 60, 80, 110, 140],
      i420 = Uint8Array.from([...luma, 128, 150, 128, 110]),
      nv12 = Uint8Array.from([...luma, 128, 128, 150, 110]);
    const a = screenPreviewPixels(
        { width: 4, height: 2 },
        "I420",
        i420,
        new Uint8ClampedArray(32),
      ),
      b = screenPreviewPixels(
        { width: 4, height: 2 },
        "NV12",
        nv12,
        new Uint8ClampedArray(32),
      );
    expect(a.pixels).toEqual(b.pixels);
    for (let i = 0; i < 8; i++) {
      const expected = reference(
        luma[i],
        i % 4 < 2 ? 128 : 150,
        i % 4 < 2 ? 128 : 110,
      );
      expected.forEach((n, c) =>
        expect(Math.abs(a.pixels[4 * i + c] - n)).toBeLessThanOrEqual(1),
      );
    }
    for (const source of [
      { width: 3, height: 2 },
      { width: 2, height: 0 },
      { width: 3842, height: 2160 },
    ])
      expect(() =>
        screenPreviewPixels(source, "NV12", nv12, new Uint8ClampedArray(32)),
      ).toThrow();
    expect(() =>
      screenPreviewPixels(
        { width: 4, height: 2 },
        "NV12",
        nv12.subarray(1),
        new Uint8ClampedArray(32),
      ),
    ).toThrow();
  });
  it("closes busy and invalidated frames exactly once; late copies never publish into another view", async () => {
    const painter = new ScreenPreviewPainter({ width: 2, height: 2 }),
      gate = deferred(),
      first = fakeFrame({}, gate.promise),
      busy = fakeFrame();
    const output: unknown[] = [];
    const pending = painter.paint(first.frame, (value) => output.push(value));
    expect(first.copies).toBe(1);
    expect(await painter.paint(busy.frame, (value) => output.push(value))).toBe(
      false,
    );
    expect(busy.closes).toBe(1);
    expect(busy.copies).toBe(0);
    painter.stop();
    gate.resolve();
    expect(await pending).toBe(false);
    expect(first.closes).toBe(1);
    expect(output).toEqual([]);
    const next = fakeFrame();
    expect(
      await painter.paint(next.frame, (value) =>
        output.push([...value.pixels]),
      ),
    ).toBe(true);
    expect(next.closes).toBe(1);
    expect(output).toHaveLength(1);
  });
  it("rejects unconfirmed colors, transformations and layouts before publishing and releases on exceptions", async () => {
    for (const change of [
      { format: "RGBA" },
      {
        colorSpace: {
          primaries: "bt709",
          transfer: "smpte2084",
          matrix: "bt709",
          fullRange: false,
        },
      },
      { colorSpace: {} },
      {
        colorSpace: {
          primaries: "bt709",
          transfer: "bt709",
          matrix: "bt709",
          fullRange: true,
        },
      },
      { rotation: 90 },
      { flip: true },
      { displayWidth: 4 },
      { allocationSize: () => 100000000 },
      { copyTo: async () => [{ offset: 999, stride: 2 }] },
      {
        copyTo: async () => {
          throw Error("copy rejected");
        },
      },
    ]) {
      const frame = fakeFrame(change),
        painter = new ScreenPreviewPainter({ width: 2, height: 2 });
      await expect(
        painter.paint(frame.frame, () => {
          throw Error("unexpected publish");
        }),
      ).rejects.toThrow();
      expect(frame.closes).toBe(1);
    }
    const painter = new ScreenPreviewPainter({ width: 2, height: 2 }),
      frame = fakeFrame();
    await expect(
      painter.paint(frame.frame, () => {
        throw Error("view removed");
      }),
    ).rejects.toThrow("view removed");
    expect(frame.closes).toBe(1);
    const next = fakeFrame();
    expect(await painter.paint(next.frame, () => undefined)).toBe(true);
  });
  it("reuses one packed copy buffer until stopped", async () => {
    const painter = new ScreenPreviewPainter({ width: 2, height: 2 }),
      a = fakeFrame(),
      b = fakeFrame();
    await painter.paint(a.frame, () => undefined);
    await painter.paint(b.frame, () => undefined);
    expect(a.buffers[0]).toBe(b.buffers[0]);
    expect(a.buffers[0].byteLength).toBe(6);
    painter.stop();
    const c = fakeFrame();
    await painter.paint(c.frame, () => undefined);
    expect(c.buffers[0]).not.toBe(a.buffers[0]);
  });
  it("ties a preview to an exact validated output track and epoch; conflicts and unknown metadata do not opt in", async () => {
    const root = new MemoryDirectory(),
      metadata = await root.getDirectoryHandle("metadata", { create: true }),
      valid = timeline();
    await writeJson(metadata, "one.timeline.json", valid);
    const before = [
      ...(await metadata.getFileHandle("one.timeline.json")).bytes,
    ];
    expect([
      ...(await exportScreenPreviews(
        root as unknown as FileSystemDirectoryHandle,
      )),
    ]).toEqual([["screen.mp4", { width: 1280, height: 720 }]]);
    expect([
      ...(await metadata.getFileHandle("one.timeline.json")).bytes,
    ]).toEqual(before);
    await writeJson(metadata, "two.timeline.json", valid);
    expect(
      (await exportScreenPreviews(root as unknown as FileSystemDirectoryHandle))
        .size,
    ).toBe(0);
    await metadata.removeEntry("two.timeline.json");
    valid.outputs[0].epochId = randomUUID();
    await writeJson(metadata, "one.timeline.json", valid);
    expect(
      (await exportScreenPreviews(root as unknown as FileSystemDirectoryHandle))
        .size,
    ).toBe(0);
    await writeJson(metadata, "one.timeline.json", { future: true });
    expect(
      (await exportScreenPreviews(root as unknown as FileSystemDirectoryHandle))
        .size,
    ).toBe(0);
    expect(
      (
        await exportScreenPreviews(
          new MemoryDirectory() as unknown as FileSystemDirectoryHandle,
        )
      ).size,
    ).toBe(0);
  });
  it("allows one active preview and an old release cannot detach the newer owner", () => {
    let first = 0,
      second = 0;
    const releaseFirst = claimScreenPreview(() => first++),
      releaseSecond = claimScreenPreview(() => second++);
    expect(first).toBe(1);
    releaseFirst();
    const releaseThird = claimScreenPreview(() => undefined);
    expect(second).toBe(1);
    releaseSecond();
    releaseThird();
  });
});
