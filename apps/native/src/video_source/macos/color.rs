//! Native per-image reads over the shared pure attachment classification.
#[cfg(any(target_os = "macos", target_os = "ios"))]
use super::Color;
pub(super) use crate::video_source::color_tags::*;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) unsafe fn native(pixel: super::ffi::Handle) -> Color {
    use super::ffi::*;
    use objc2_core_foundation::{CFRetained, CFString, CFType};
    use std::ptr::{self, NonNull};
    let format = unsafe { CVPixelBufferGetPixelFormatType(pixel) };
    read(format, |key| {
        let (key, first, first_tag, second, second_tag) = unsafe {
            match key {
                Key::Primaries => (
                    kCVImageBufferColorPrimariesKey,
                    kCVImageBufferColorPrimaries_ITU_R_709_2,
                    Tag::Bt709,
                    ptr::null(),
                    Tag::Unknown,
                ),
                Key::Transfer => (
                    kCVImageBufferTransferFunctionKey,
                    kCVImageBufferTransferFunction_ITU_R_709_2,
                    Tag::Bt709,
                    kCVImageBufferTransferFunction_sRGB,
                    Tag::Srgb,
                ),
                Key::Matrix => (
                    kCVImageBufferYCbCrMatrixKey,
                    kCVImageBufferYCbCrMatrix_ITU_R_709_2,
                    Tag::Bt709,
                    kCVImageBufferYCbCrMatrix_ITU_R_601_4,
                    Tag::Bt601,
                ),
            }
        };
        // Copy returns +1 CFType, not necessarily a string. Every exit releases
        // it; no VideoToolbox encoder is needed to own a camera attachment.
        let Some(owned) = (unsafe {
            NonNull::new(CVBufferCopyAttachment(pixel, key, ptr::null_mut()).cast_mut())
                .map(|p| CFRetained::<CFType>::from_raw(p))
        }) else {
            return Tag::Unknown;
        };
        let Some(text) = owned.downcast_ref::<CFString>() else {
            return bounded_tag(false, 0, || unreachable!());
        };
        bounded_tag(true, text.length(), || {
            if !first.is_null() && text == unsafe { &*first } {
                first_tag
            } else if !second.is_null() && text == unsafe { &*second } {
                second_tag
            } else {
                Tag::Unknown
            }
        })
    })
}
