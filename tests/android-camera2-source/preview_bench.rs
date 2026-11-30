//! Paired preview-only comparison on an owned normalized actual Camera2 frame.
//! Producer is stopped and the original lease released before these timings.
use super::{Color, Error, Settings, Transfer, preview, timing};
pub(super) struct Bench {
    normalization: [u64; 2],
    init: [u64; 2],
    legacy: [u64; 2],
    compiled: [u64; 2],
    static_first: bool,
    rows: Vec<[u64; 6]>,
    input_bytes: usize,
    bytes: usize,
    dimensions: (u32, u32),
}
type Result<T> = super::super::Result<T>;
fn same(a: &preview::Frame, b: &preview::Frame) -> bool {
    a.width == b.width
        && a.height == b.height
        && a.at_us == b.at_us
        && a.monochrome == b.monochrome
        && a.rgb == b.rgb
}
fn timed<T>(f: impl FnOnce() -> T) -> (T, [u64; 2]) {
    let timer = timing::Meter::new();
    let value = f();
    let (wall, cpu) = timer.finish();
    (value, [wall, cpu])
}
pub(super) fn run(
    settings: Settings,
    bytes: &[u8],
    normalization: [u64; 2],
    static_first: bool,
) -> Result<Bench> {
    let color = Color::Bt709Limited(Transfer::Bt709);
    let static_image =
        || preview::thumbnail(settings, color, 0, std::hint::black_box(bytes)).ok_or(Error::Input);
    let (compiled, compiled_time, reference, init, legacy, legacy_time) = if static_first {
        let (compiled, ct) = timed(static_image);
        let (reference, init) = timed(preview::reference_display_transfer);
        let (legacy, lt) = timed(|| {
            preview::probe_thumbnail(settings, color, 0, bytes, &reference).ok_or(Error::Input)
        });
        (compiled?, ct, reference, init, legacy?, lt)
    } else {
        let (reference, init) = timed(preview::reference_display_transfer);
        let (legacy, lt) = timed(|| {
            preview::probe_thumbnail(settings, color, 0, bytes, &reference).ok_or(Error::Input)
        });
        let (compiled, ct) = timed(static_image);
        (compiled?, ct, reference, init, legacy?, lt)
    };
    if !preview::probe_display_transfer_matches(&reference)
        || !same(&compiled, &legacy)
        || compiled.monochrome
        || compiled.width == 0
        || compiled.width > 320
        || compiled.height == 0
        || compiled.height > 180
        || compiled.rgb.len() != (compiled.width * compiled.height * 3) as usize
    {
        return Err(Error::Input);
    }
    let mut rows = Vec::with_capacity(4);
    for round in 0..4 {
        let first_static = (round % 2 == 0) == static_first;
        let legacy_image = || {
            preview::probe_thumbnail(settings, color, 0, std::hint::black_box(bytes), &reference)
                .ok_or(Error::Input)
        };
        let (old, ot, new, nt) = if first_static {
            let (new, nt) = timed(static_image);
            let (old, ot) = timed(legacy_image);
            (old?, ot, new?, nt)
        } else {
            let (old, ot) = timed(legacy_image);
            let (new, nt) = timed(static_image);
            (old?, ot, new?, nt)
        };
        if !same(&old, &compiled) || !same(&new, &compiled) {
            return Err(Error::Input);
        }
        rows.push([round, u64::from(first_static), ot[0], nt[0], ot[1], nt[1]]);
    }
    let spans = [normalization, init, legacy_time, compiled_time];
    if spans.iter().any(|a| a[1] > a[0]) || rows.iter().any(|a| a[4] > a[2] || a[5] > a[3]) {
        return Err(Error::Input);
    }
    Ok(Bench {
        normalization,
        init,
        legacy: legacy_time,
        compiled: compiled_time,
        static_first,
        rows,
        input_bytes: bytes.len(),
        bytes: compiled.rgb.len(),
        dimensions: (compiled.width, compiled.height),
    })
}
impl Bench {
    pub(super) fn json(&self) -> String {
        let input_bytes = self.input_bytes;
        let normalization = self.normalization;
        let init = self.init;
        let legacy = self.legacy;
        let compiled = self.compiled;
        let first = self.static_first;
        let rows = &self.rows;
        let size = self.bytes;
        let (w, h) = self.dimensions;
        format!(
            "{{\"scope\":\"owned normalized actual frame after producer stop and original lease release; preview-only, no throughput/physical claim\",\"producerStopped\":true,\"originalLeaseReleasedBeforeBenchmark\":true,\"normalizationUsed\":true,\"all4097TableSamplesExact\":true,\"all10RgbOutputsExact\":true,\"cpuClockValid\":true,\"staticFirst\":{first},\"normalizationWallCpuNs\":{normalization:?},\"referenceInitWallCpuNs\":{init:?},\"firstLegacyThumbnailWallCpuNs\":{legacy:?},\"firstStaticThumbnailWallCpuNs\":{compiled:?},\"capacity\":4,\"columns\":\"round,firstStatic,legacyWallNs,staticWallNs,legacyCpuNs,staticCpuNs\",\"rows\":{rows:?},\"inputBytes\":{input_bytes},\"rgbBytes\":{size},\"width\":{w},\"height\":{h},\"thumbnailTimestampUs\":0}}"
        )
    }
}
