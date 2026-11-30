//! ReplayKit-specific orientation; shared checked pixel read retains no sample.
use super::{Borrowed, frames};
use crate::ios_screen::{Result, native_pixel};
use frames::{Meta, Orientation};
use objc2_core_foundation::{CFNumber, CFString, CFType};
use std::{ptr, sync::Arc};
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMGetAttachment(
        target: native_pixel::Handle,
        key: *const CFString,
        mode: *mut u32,
    ) -> *const CFType;
}
#[link(name = "ReplayKit", kind = "framework")]
unsafe extern "C" {
    static RPVideoSampleOrientationKey: *const CFString;
}
fn orientation(sample: native_pixel::Handle) -> Orientation {
    // Get is borrowed from this same sample; only a checked scalar leaves.
    let raw = unsafe { CMGetAttachment(sample, RPVideoSampleOrientationKey, ptr::null_mut()) };
    let value = (!raw.is_null())
        .then(|| unsafe { &*raw })
        .and_then(|v| v.downcast_ref::<CFNumber>())
        .and_then(|v| (!v.is_float_type()).then(|| v.as_i64()).flatten());
    Orientation::from_tag(value)
}
pub(super) fn copy(sample: &Borrowed<'_>, pool: &Arc<frames::Pool>) -> Result<bool> {
    sample.video.copy_live(pool, || read(sample))
}
/// Prepared for a future strict native original constructor. The scoped budget
/// is claimed before touching metadata or pixels; no live active/latest gate.
/// This adapter does not qualify ReplayKit's acquisition clock or open a source.
pub(super) fn copy_original(sample: &Borrowed<'_>) -> Result<()> {
    sample.video.copy_original(|| read(sample))
}
fn read<'borrow>(
    sample: &'borrow Borrowed<'_>,
) -> Result<(Meta, native_pixel::NativePixel<'borrow>)> {
    let raw = sample.sample.as_ptr().cast();
    // SAFETY: sample is this synchronous ReplayKit callback's borrowed owner.
    let (pts, duration, pixel) = unsafe { native_pixel::read(raw, sample) }?;
    Ok((
        Meta {
            pts,
            duration,
            received: sample.received,
            orientation: orientation(raw),
        },
        pixel,
    ))
}
