import type { TrackMeta } from "../../../../packages/protocol/src/index.js";

export type ScreenPreviewSource = Readonly<{ width: number; height: number }>;
export const SCREEN_PREVIEW_INTERVAL_MS = 200;
const MAX_WIDTH = 3840;
const MAX_HEIGHT = 2160;

export function screenPreviewSource(
  track: TrackMeta,
): ScreenPreviewSource | undefined {
  const { width, height, settings } = track;
  if (
    track.kind !== "screen" ||
    track.codec !== "avc" ||
    !width ||
    !height ||
    !Number.isInteger(width) ||
    !Number.isInteger(height) ||
    width < 2 ||
    height < 2 ||
    width % 2 ||
    height % 2 ||
    width > MAX_WIDTH ||
    height > MAX_HEIGHT ||
    settings.nativeScreenInput !== "sdr-srgb-bgra8-to-bt709-limited-nv12-v1" ||
    settings.nativeScreenGeometry !== "exact-even-no-scaling" ||
    settings.nativeScreenSps !==
      "bt709-limited-centered-chroma-variable-cadence"
  )
    return;
  return { width, height };
}

const transfer = Uint8Array.from({ length: 4097 }, (_, i) => {
  const code = i / 4096;
  const linear =
    code < 0.081 ? code / 4.5 : ((code + 0.099) / 1.099) ** (1 / 0.45);
  return Math.round(
    255 *
      (linear <= 0.0031308
        ? 12.92 * linear
        : 1.055 * linear ** (1 / 2.4) - 0.055),
  );
});
const display = (code: number) =>
  transfer[Math.round(Math.max(0, Math.min(1, code)) * 4096)];

export function previewSize(source: ScreenPreviewSource) {
  const scale = Math.min(1, 640 / source.width, 360 / source.height);
  return {
    width: Math.max(1, Math.floor(source.width * scale)),
    height: Math.max(1, Math.floor(source.height * scale)),
  };
}

// Packed raw 4:2:0 only. Canvas/VideoFrame RGB conversion is deliberately absent:
// browser BT.709 rendering need not invert the source's BT.709 transfer.
export function screenPreviewPixels(
  source: ScreenPreviewSource,
  format: "I420" | "NV12",
  raw: Uint8Array,
  rgba: Uint8ClampedArray<ArrayBuffer>,
) {
  const { width, height } = source,
    size = previewSize(source),
    plane = width * height;
  if (
    !Number.isInteger(width) ||
    !Number.isInteger(height) ||
    width < 2 ||
    height < 2 ||
    width % 2 ||
    height % 2 ||
    width > MAX_WIDTH ||
    height > MAX_HEIGHT ||
    raw.length !== (plane * 3) / 2 ||
    rgba.length !== size.width * size.height * 4 ||
    (format !== "I420" && format !== "NV12")
  )
    throw Error("Ungültiges Vorschauformat.");
  for (let y = 0; y < size.height; y++) {
    const sy = Math.floor(((y + 0.5) * height) / size.height);
    for (let x = 0; x < size.width; x++) {
      const sx = Math.floor(((x + 0.5) * width) / size.width),
        chroma = (sy >> 1) * (width >> 1) + (sx >> 1);
      const luma = (raw[sy * width + sx] - 16) / 219;
      const u =
        (raw[plane + (format === "I420" ? chroma : 2 * chroma)] - 128) / 224;
      const v =
        (raw[
          format === "I420" ? (plane * 5) / 4 + chroma : plane + 2 * chroma + 1
        ] -
          128) /
        224;
      const index = (y * size.width + x) * 4;
      rgba[index] = display(luma + 1.5748 * v);
      rgba[index + 1] = display(
        luma -
          ((0.0722 * 1.8556) / 0.7152) * u -
          ((0.2126 * 1.5748) / 0.7152) * v,
      );
      rgba[index + 2] = display(luma + 1.8556 * u);
      rgba[index + 3] = 255;
    }
  }
  return { ...size, pixels: rgba };
}

export class ScreenPreviewPainter {
  private generation = 0;
  private busy = false;
  private raw?: Uint8Array<ArrayBuffer>;
  private rgba?: Uint8ClampedArray<ArrayBuffer>;
  constructor(private readonly source: ScreenPreviewSource) {}
  stop() {
    this.generation++;
    this.raw = undefined;
    this.rgba = undefined;
  }
  // Takes ownership, including rejected/busy/stale inputs. One pending copy,
  // no queue. stop() prevents late pixels/errors from reaching a new view.
  async paint(
    frame: VideoFrame & { rotation?: number; flip?: boolean },
    publish: (image: ReturnType<typeof screenPreviewPixels>) => void,
  ) {
    if (this.busy) {
      frame.close();
      return false;
    }
    this.busy = true;
    const generation = this.generation;
    try {
      const { width, height } = this.source,
        rect = frame.visibleRect,
        color = frame.colorSpace;
      if (
        !rect ||
        rect.x !== 0 ||
        rect.y !== 0 ||
        rect.width !== width ||
        rect.height !== height ||
        frame.displayWidth !== width ||
        frame.displayHeight !== height ||
        (frame.rotation ?? 0) !== 0 ||
        frame.flip ||
        color.primaries !== "bt709" ||
        color.transfer !== "bt709" ||
        color.matrix !== "bt709" ||
        color.fullRange !== false ||
        (frame.format !== "I420" && frame.format !== "NV12")
      )
        throw Error("Bildformat oder Farben der Vorschau nicht bestätigt.");
      const plane = width * height;
      if (
        !Number.isInteger(width) ||
        !Number.isInteger(height) ||
        width < 2 ||
        height < 2 ||
        width % 2 ||
        height % 2 ||
        width > MAX_WIDTH ||
        height > MAX_HEIGHT
      )
        throw Error("Vorschaumaße nicht unterstützt.");
      const layout =
        frame.format === "I420"
          ? [
              { offset: 0, stride: width },
              { offset: plane, stride: width / 2 },
              { offset: (plane * 5) / 4, stride: width / 2 },
            ]
          : [
              { offset: 0, stride: width },
              { offset: plane, stride: width },
            ];
      const options = { rect: { x: 0, y: 0, width, height }, layout };
      if (frame.allocationSize(options) !== (plane * 3) / 2)
        throw Error("Unerwartete Vorschaugröße.");
      const raw = (this.raw ??= new Uint8Array((plane * 3) / 2));
      const size = previewSize(this.source),
        rgba = (this.rgba ??= new Uint8ClampedArray(
          size.width * size.height * 4,
        ));
      const copied = await frame.copyTo(raw, options);
      if (generation !== this.generation) return false;
      if (
        copied.length !== layout.length ||
        copied.some(
          (p, i) =>
            p.offset !== layout[i].offset || p.stride !== layout[i].stride,
        )
      )
        throw Error("Unbestätigte Vorschauebenen.");
      publish(screenPreviewPixels(this.source, frame.format, raw, rgba));
      return true;
    } catch (error) {
      if (generation === this.generation) throw error;
      return false;
    } finally {
      frame.close();
      this.busy = false;
    }
  }
}
