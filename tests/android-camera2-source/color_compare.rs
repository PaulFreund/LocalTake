//! Paired old-division/new-shift kernels in the same helper, after stop/release.
//! The preserved old header and both complete output buffers are independently
//! checked against the Rust reference. No raw media or capture-throughput claim.
use super::super::android_format;
use super::{Error, Settings, android, timing};
type Result<T> = super::super::Result<T>;
pub(super) struct Bench {
    settings: Settings,
    preparation: [u64; 2],
    reference: [u64; 2],
    rows: Vec<[u64; 22]>,
    bytes: usize,
    shift_first: bool,
}
fn timed<T>(f: impl FnOnce() -> T) -> (T, [u64; 2]) {
    let meter = timing::Meter::new();
    let result = f();
    let (wall, cpu) = meter.finish();
    (result, [wall, cpu])
}
fn valid(outer: [u64; 2], spans: [u64; 8]) -> bool {
    outer[1] <= outer[0]
        && spans.chunks_exact(2).all(|a| a[1] <= a[0])
        && spans[0] <= outer[0]
        && spans[1] <= outer[1]
        && spans[2] + spans[4] + spans[6] <= spans[0]
        && spans[3] + spans[5] + spans[7] <= spans[1]
}
pub(super) fn run(
    capture: &android::Capture,
    data_space: i32,
    raw: &[u8],
    shift_first: bool,
) -> Result<Bench> {
    let (settings, preparation) = timed(|| capture.probe_color_settings(data_space));
    let settings = settings?;
    if raw.len() != settings.frame_bytes().map_err(|_| Error::Input)? {
        return Err(Error::Input);
    }
    let mut expected = raw.to_vec();
    let (reference, reference_time) =
        timed(|| android_format::Route::CameraJfifSrgb.apply(settings, &mut expected));
    reference?;
    let mut rows = Vec::with_capacity(4);
    for round in 0..4 {
        let mut divide = raw.to_vec();
        let mut shift = raw.to_vec();
        let first_shift = (round % 2 == 0) == shift_first;
        let (dt, ds, st, ss) = if first_shift {
            let (ss, st) = timed(|| capture.probe_color_variant(settings, &mut shift, false));
            let (ds, dt) = timed(|| capture.probe_color_variant(settings, &mut divide, true));
            (dt, ds?, st, ss?)
        } else {
            let (ds, dt) = timed(|| capture.probe_color_variant(settings, &mut divide, true));
            let (ss, st) = timed(|| capture.probe_color_variant(settings, &mut shift, false));
            (dt, ds?, st, ss?)
        };
        if divide != expected || shift != expected || !valid(dt, ds) || !valid(st, ss) {
            return Err(Error::Input);
        }
        let mut row = [0; 22];
        row[..6].copy_from_slice(&[round, u64::from(first_shift), dt[0], dt[1], st[0], st[1]]);
        row[6..14].copy_from_slice(&ds);
        row[14..22].copy_from_slice(&ss);
        rows.push(row);
    }
    if preparation[1] > preparation[0] || reference_time[1] > reference_time[0] {
        return Err(Error::Input);
    }
    Ok(Bench {
        settings,
        preparation,
        reference: reference_time,
        rows,
        bytes: raw.len(),
        shift_first,
    })
}
impl Bench {
    pub(super) fn json(&self) -> String {
        let (width, height) = (self.settings.width, self.settings.height);
        let (prep, reference, rows, bytes, first) = (
            &self.preparation,
            &self.reference,
            &self.rows,
            self.bytes,
            self.shift_first,
        );
        format!(
            "{{\"scope\":\"owned actual raw frame after producer stop and exact original lease release; Rust reference first; both C variants instrumented in same helper\",\"producerStopped\":true,\"originalLeaseReleasedBeforeComparison\":true,\"all8OutputsMatchRustReference\":true,\"cpuClockValid\":true,\"shiftFirst\":{first},\"preparationWallCpuNs\":{prep:?},\"rustReferenceWallCpuNs\":{reference:?},\"capacity\":4,\"columns\":\"round,shiftFirst,divideOuterWallNs,divideOuterCpuNs,shiftOuterWallNs,shiftOuterCpuNs,divideCWholeWallNs,divideCWholeCpuNs,divideJniWallNs,divideJniCpuNs,divideValidationWallNs,divideValidationCpuNs,dividePixelsWallNs,dividePixelsCpuNs,shiftCWholeWallNs,shiftCWholeCpuNs,shiftJniWallNs,shiftJniCpuNs,shiftValidationWallNs,shiftValidationCpuNs,shiftPixelsWallNs,shiftPixelsCpuNs\",\"rows\":{rows:?},\"inputBytes\":{bytes},\"width\":{width},\"height\":{height},\"clockAndHookOverheadIncluded\":true,\"allocationsAndComparisonOutsideTimings\":true,\"cResultAllocationOutsideCSpans\":true,\"normalThroughputOrPhysicalClaim\":false}}"
        )
    }
}
