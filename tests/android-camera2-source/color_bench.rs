//! Full color JNI/C and nested C spans on an owned actual frame, no producer.
//! The ordinary call uses the existing facade with probe hooks disabled. This
//! is an instrumented debug/translated fixture, not normal-APK throughput.
use super::super::android_format;
use super::{Error, Settings, android, color_checks, quote, timing};
type Result<T> = super::super::Result<T>;
pub(super) struct Bench {
    settings: Settings,
    preparation: [u64; 2],
    reference: [u64; 2],
    rows: Vec<[u64; 14]>,
    bytes: usize,
    probe_first: bool,
}
/// One last attempt and fixed-size primitive facts, even when run() rejects.
/// No raw bytes, partial-success counters or serialization on the source path.
pub(super) struct Diagnosis {
    stage: &'static str,
    error: Option<Error>,
    round: Option<u64>,
    preparation: Option<[u64; 2]>,
    reference: Option<[u64; 2]>,
    last_row: Option<[u64; 14]>,
    c_spans_available: bool,
    c_report: Option<[i64; 18]>,
    differences: Option<[usize; 4]>,
    rejection_mask: u32,
    completed_pairs: usize,
}
impl Diagnosis {
    pub(super) fn json(&self) -> String {
        fn option<T: std::fmt::Debug>(v: &Option<T>) -> String {
            v.as_ref()
                .map(|v| format!("{v:?}"))
                .unwrap_or_else(|| "null".into())
        }
        format!(
            "{{\"version\":2,\"complete\":{},\"stage\":{},\"error\":{},\"round\":{},\"preparationWallCpuNs\":{},\"referenceWallCpuNs\":{},\"lastAttemptRow\":{},\"lastAttemptCSpansAvailable\":{},\"cReport\":{},\"differences\":{},\"rejectionMask\":{},\"completedPairsBeforeReturn\":{},\"capacity\":1,\"partialOutputsQualified\":false}}",
            self.error.is_none() && self.completed_pairs == 4,
            quote(self.stage),
            quote(&format!("{:?}", self.error)),
            option(&self.round),
            option(&self.preparation),
            option(&self.reference),
            option(&self.last_row),
            self.c_spans_available,
            option(&self.c_report),
            option(&self.differences),
            self.rejection_mask,
            self.completed_pairs
        )
    }
}
fn timed<T>(f: impl FnOnce() -> T) -> (T, [u64; 2]) {
    let meter = timing::Meter::new();
    let result = f();
    let (wall, cpu) = meter.finish();
    (result, [wall, cpu])
}
pub(super) fn run(
    capture: &android::Capture,
    data_space: i32,
    raw: &[u8],
    probe_first: bool,
) -> (Result<Bench>, Diagnosis) {
    let mut diagnosis = Diagnosis {
        stage: "settings",
        error: None,
        round: None,
        preparation: None,
        reference: None,
        last_row: None,
        c_spans_available: false,
        c_report: None,
        differences: None,
        rejection_mask: 0,
        completed_pairs: 0,
    };
    let result = run_inner(capture, data_space, raw, probe_first, &mut diagnosis);
    diagnosis.error = result.as_ref().err().copied();
    (result, diagnosis)
}
fn run_inner(
    capture: &android::Capture,
    data_space: i32,
    raw: &[u8],
    probe_first: bool,
    diagnosis: &mut Diagnosis,
) -> Result<Bench> {
    let (settings, preparation) = timed(|| capture.probe_color_settings(data_space));
    diagnosis.preparation = Some(preparation);
    let settings = settings?;
    diagnosis.stage = "input-length";
    if raw.len() != settings.frame_bytes().map_err(|_| Error::Input)? {
        return Err(Error::Input);
    }
    let mut expected = raw.to_vec();
    diagnosis.stage = "rust-reference";
    let (reference, reference_time) =
        timed(|| android_format::Route::CameraJfifSrgb.apply(settings, &mut expected));
    diagnosis.reference = Some(reference_time);
    reference?;
    let mut rows = Vec::with_capacity(4);
    for round in 0..4 {
        diagnosis.round = Some(round);
        diagnosis.c_spans_available = false;
        diagnosis.c_report = None;
        diagnosis.differences = None;
        diagnosis.rejection_mask = 0;
        // Neither allocation/reset nor byte comparison is inside a timed call.
        let mut ordinary = raw.to_vec();
        let mut measured = raw.to_vec();
        let first_probe = (round % 2 == 0) == probe_first;
        let (normal, nt, spans, mt) = if first_probe {
            let (spans, mt) = timed(|| capture.probe_color_report(settings, &mut measured, true));
            let (normal, nt) = timed(|| capture.probe_color_ordinary(&mut ordinary));
            (normal, nt, spans, mt)
        } else {
            let (normal, nt) = timed(|| capture.probe_color_ordinary(&mut ordinary));
            let (spans, mt) = timed(|| capture.probe_color_report(settings, &mut measured, true));
            (normal, nt, spans, mt)
        };
        let mut row = [0; 14];
        row[..6].copy_from_slice(&[round, u64::from(first_probe), nt[0], nt[1], mt[0], mt[1]]);
        diagnosis.last_row = Some(row);
        diagnosis.stage = "instrumented-call";
        let report = spans?;
        diagnosis.c_report = Some(report);
        diagnosis.stage = "instrumented-status";
        let spans = color_checks::spans(report).ok_or(Error::Input)?;
        row[6..].copy_from_slice(&spans);
        diagnosis.c_spans_available = true;
        diagnosis.last_row = Some(row);
        diagnosis.stage = "ordinary-call";
        normal?;
        diagnosis.stage = "output-and-clock-validation";
        let difference = |bytes: &[u8]| {
            let mut count = 0;
            let mut first = raw.len();
            for (i, (a, b)) in bytes.iter().zip(&expected).enumerate() {
                if a != b {
                    count += 1;
                    first = first.min(i);
                }
            }
            (count, first)
        };
        let (ordinary_count, ordinary_first) = difference(&ordinary);
        let (measured_count, measured_first) = difference(&measured);
        diagnosis.differences = Some([
            ordinary_count,
            ordinary_first,
            measured_count,
            measured_first,
        ]);
        diagnosis.rejection_mask = color_checks::clock_rejections(nt, mt, spans)
            | (u32::from(ordinary_count != 0) << 7)
            | (u32::from(measured_count != 0) << 8);
        if diagnosis.rejection_mask != 0 {
            return Err(Error::Input);
        }
        rows.push(row);
        diagnosis.completed_pairs = rows.len();
    }
    diagnosis.stage = "preparation-and-reference-clocks";
    diagnosis.rejection_mask = (u32::from(preparation[1] > preparation[0]) << 9)
        | (u32::from(reference_time[1] > reference_time[0]) << 10);
    if preparation[1] > preparation[0] || reference_time[1] > reference_time[0] {
        return Err(Error::Input);
    }
    diagnosis.stage = "complete";
    Ok(Bench {
        settings,
        preparation,
        reference: reference_time,
        rows,
        bytes: raw.len(),
        probe_first,
    })
}
impl Bench {
    pub(super) fn json(&self) -> String {
        let (width, height) = (self.settings.width, self.settings.height);
        let (preparation, reference, rows, bytes, first) = (
            &self.preparation,
            &self.reference,
            &self.rows,
            self.bytes,
            self.probe_first,
        );
        format!(
            "{{\"scope\":\"owned actual raw frame after producer stop and original lease release; Rust reference first; no normal-APK/throughput/physical claim\",\"producerStopped\":true,\"originalLeaseReleasedBeforeBenchmark\":true,\"all8COutputsMatchRustReference\":true,\"cpuClockValid\":true,\"probeFirst\":{first},\"preparationWallCpuNs\":{preparation:?},\"rustReferenceWallCpuNs\":{reference:?},\"capacity\":4,\"columns\":\"round,probeFirst,ordinaryWallNs,ordinaryCpuNs,outerProbeWallNs,outerProbeCpuNs,cWholeWallNs,cWholeCpuNs,cJniWallNs,cJniCpuNs,cValidationWallNs,cValidationCpuNs,cPixelsWallNs,cPixelsCpuNs\",\"rows\":{rows:?},\"inputBytes\":{bytes},\"width\":{width},\"height\":{height},\"normalFacadeProbeHooksDisabled\":true,\"clockAndHookOverheadIncluded\":true,\"allocationsAndComparisonOutsideTimings\":true,\"cResultAllocationOutsideCSpans\":true}}"
        )
    }
}
