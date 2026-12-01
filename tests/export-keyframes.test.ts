import { readFile } from "node:fs/promises";
import {
  BufferSource,
  BufferTarget,
  EncodedPacketSink,
  EncodedVideoPacketSource,
  Input,
  MP4,
  Mp4OutputFormat,
  Output,
} from "mediabunny";
import { expect, it } from "vitest";
import { remuxFormat } from "../apps/client/src/export/mp4-remux.js";

// TASK-0264 (01.12.): a second key frame inside one fragment lost its sync
// flag in the export. Remux real H.264 packets with an extra key frame in the
// middle (0.5 s, inside the default 1 s fragment) and read the flags back.
async function remux(format: Mp4OutputFormat, keyAt: number[]) {
  const input = new Input({
    formats: [MP4],
    source: new BufferSource(await readFile("tests/fixtures/h264-2s.mp4")),
  });
  const video = (await input.getPrimaryVideoTrack())!;
  const decoderConfig = (await video.getDecoderConfig())!;
  const target = new BufferTarget();
  const output = new Output({ format, target });
  const source = new EncodedVideoPacketSource("avc");
  output.addVideoTrack(source);
  await output.start();
  let i = 0;
  for await (const packet of new EncodedPacketSink(video).packets())
    await source.add(
      packet.clone({ type: keyAt.includes(i++) ? "key" : "delta" }),
      { decoderConfig },
    );
  source.close();
  await output.finalize();
  input.dispose();
  return syncSamples(new Uint8Array(target.buffer!));
}

// Per-sample sync flags as players read them from moof/traf (tfhd default
// flags, trun first-sample or per-sample flags); mediabunny's own reader
// uses the mfra index instead and would hide the problem.
function syncSamples(bytes: Uint8Array) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const boxes = (start: number, end: number) => {
    const out: { type: string; start: number; end: number }[] = [];
    for (let at = start; at + 8 <= end; ) {
      const size = view.getUint32(at);
      const type = String.fromCharCode(...bytes.subarray(at + 4, at + 8));
      out.push({ type, start: at + 8, end: at + size });
      at += size;
    }
    return out;
  };
  const keys: number[] = [];
  let index = 0;
  for (const moof of boxes(0, bytes.length).filter((b) => b.type === "moof"))
    for (const traf of boxes(moof.start, moof.end).filter(
      (b) => b.type === "traf",
    )) {
      const inner = boxes(traf.start, traf.end);
      const tfhd = inner.find((b) => b.type === "tfhd")!;
      const tfFlags = view.getUint32(tfhd.start) & 0xffffff;
      let at = tfhd.start + 8;
      if (tfFlags & 0x1) at += 8;
      if (tfFlags & 0x2) at += 4;
      if (tfFlags & 0x8) at += 4;
      if (tfFlags & 0x10) at += 4;
      const fallback = tfFlags & 0x20 ? view.getUint32(at) : 0;
      const trun = inner.find((b) => b.type === "trun")!;
      const flags = view.getUint32(trun.start) & 0xffffff;
      const count = view.getUint32(trun.start + 4);
      let p = trun.start + 8 + (flags & 0x1 ? 4 : 0);
      const first = flags & 0x4 ? view.getUint32(p) : undefined;
      if (flags & 0x4) p += 4;
      for (let i = 0; i < count; i++) {
        if (flags & 0x100) p += 4;
        if (flags & 0x200) p += 4;
        let sample = fallback;
        if (flags & 0x400) {
          sample = view.getUint32(p);
          p += 4;
        } else if (i === 0 && first !== undefined) sample = first;
        if (flags & 0x800) p += 4;
        if (!(sample & 0x10000)) keys.push(index);
        index++;
      }
    }
  return keys;
}

it("keeps a key frame in the middle of a fragment a key frame", async () => {
  // The library default reproduces the loss; the export format does not.
  expect(
    await remux(new Mp4OutputFormat({ fastStart: "fragmented" }), [0, 5]),
  ).toEqual([0]);
  expect(await remux(remuxFormat(), [0, 5])).toEqual([0, 5]);
});
