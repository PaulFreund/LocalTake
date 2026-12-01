import { Mp4OutputFormat } from "mediabunny";

/**
 * Fragmented MP4 for remuxed video exports. Every key frame starts its own
 * fragment: mediabunny (1.60) writes per-sample flags of a fragment only for
 * the first sample when exactly two flag values occur, so a second key frame
 * inside one fragment (e.g. the forced IDR after a camera mute) was stored as
 * a non-sync sample (TASK-0264, 01.12.: two IDRs in a laptop export).
 */
export const remuxFormat = () =>
  new Mp4OutputFormat({ fastStart: "fragmented", minimumFragmentDuration: 0 });
