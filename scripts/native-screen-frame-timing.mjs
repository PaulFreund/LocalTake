// The fixture compares decoded microseconds with an MP4 clock. A boundary may
// differ by one container tick plus rounding to integer WebCodecs microseconds.
// Still reject duplicate/reordered presentation times and larger overlaps.
export function checkScreenFrameTiming({
  atUs,
  durationUs,
  previousAtUs,
  previousEndUs,
  resolution,
}) {
  const values = [atUs, durationUs, previousAtUs, previousEndUs, resolution];
  if (
    !values.every(Number.isFinite) ||
    resolution < 1000 ||
    durationUs <= 0 ||
    atUs < 0 ||
    atUs <= previousAtUs
  )
    throw Error("Invalid or reordered decoded frame timing");
  const toleranceUs = Math.ceil(1e6 / resolution) + 2;
  const overlapUs = Math.max(0, previousEndUs - atUs);
  if (overlapUs > toleranceUs)
    throw Error(
      "Decoded frame overlap exceeds container clock: " +
        JSON.stringify({
          atUs,
          previousEndUs,
          overlapUs,
          resolution,
          toleranceUs,
        }),
    );
  return {
    endUs: Math.max(previousEndUs, atUs + durationUs),
    toleranceUs,
    overlapUs,
  };
}
