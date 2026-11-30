//! Bounded no-camera C clock observations. Invalid rows stay rejected.
use crate::client::android_platform;
use jni::objects::JLongArray;
use slint::android::AndroidApp;

pub(super) fn exercise(app: &AndroidApp, reverse: bool) -> (bool, String) {
    let values = android_platform::call_on(app, |e, a| {
        let array = JLongArray::from(e.call_method(a, "localTakeClockProbe", "()[J", &[])?.l()?);
        if e.get_array_length(&array)? != 336 {
            return Err(jni::errors::Error::NullPtr("Clock probe shape"));
        }
        let mut out = [0i64; 336];
        e.get_long_array_region(&array, 0, &mut out)?;
        Ok(out)
    });
    let Some(values) = values else {
        return (
            false,
            "{\"stage\":\"clock-probe-call\",\"sourceJoined\":false,\"frames\":0}".into(),
        );
    };
    let header = &values[..16];
    let rows: Vec<&[i64]> = values[16..].chunks_exact(10).collect();
    let stats = super::clock_rows::validate(&values, reverse);
    let shape = stats.is_some();
    let accepted = stats
        .as_ref()
        .map(|s| s.accepted.to_string())
        .unwrap_or_else(|| "null".into());
    let rejected = stats
        .as_ref()
        .map(|s| s.rejected.to_string())
        .unwrap_or_else(|| "null".into());
    let facts = format!(
        "{{\"stage\":\"clock-only-observation\",\"complete\":{shape},\"sourceJoined\":false,\"sourceUsed\":false,\"cameraOpened\":false,\"prepared\":false,\"frames\":0,\"capacity\":32,\"reverse\":{reverse},\"acceptedClockSpans\":{accepted},\"rejectedClockSpans\":{rejected},\"allClockSpansValid\":{},\"invalidRowsQualified\":false,\"throughputQualified\":false,\"headerColumns\":\"version,capacity,samples,columns,wallClockId,cpuClockId,wallGetresStatus,wallReportedResolutionNs,wallErrno,cpuGetresStatus,cpuReportedResolutionNs,cpuErrno,reverse,workSinkLow63Bits,timespecBytes,reserved\",\"header\":{header:?},\"columns\":\"sample,workIterations,wallStart,cpuStart,cpuEnd,wallEnd,rawWallDelta,rawCpuDelta,guardAccepted,failureCode\",\"rows\":{rows:?},\"reportedResolutionIsNotEmpiricalPrecision\":true,\"clockReadCostIncluded\":true,\"resolutionQueriedBeforeSamples\":true,\"originalWriterUsed\":false,\"liveEncoderUsed\":false}}",
        stats.is_some_and(|s| s.rejected == 0)
    );
    (shape, facts)
}
