//! Runtime-only SCK declarations; real SDK fixture lives in macos-screen-stream.
#![allow(non_snake_case)]
use super::Time;
pub(super) use crate::video_encoder::macos::ffi::{
    CFRelease, CMSampleBufferDataIsReady, CMSampleBufferGetNumSamples, CVPixelBufferGetDataSize,
    CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetPlaneCount,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferUnlockBaseAddress, Handle,
};
use objc2::{Encode, Encoding, RefEncode, extern_class, extern_protocol};
use objc2_core_foundation::{CFString, CFType};
use objc2_foundation::{NSObject, NSObjectProtocol};
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct SCStream;
);
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct SCStreamConfiguration;
);
extern_protocol!(
    pub(super) unsafe trait SCStreamOutput: NSObjectProtocol {}
);
extern_protocol!(
    pub(super) unsafe trait SCStreamDelegate: NSObjectProtocol {}
);
#[repr(C)]
pub(super) struct Sample {
    _private: [u8; 0],
}
#[repr(C)]
pub(super) struct ClockObject {
    _private: [u8; 0],
}
#[repr(C)]
pub(super) struct ColorObject {
    _private: [u8; 0],
}
unsafe impl RefEncode for ColorObject {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
}
unsafe impl RefEncode for ClockObject {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("OpaqueCMClock", &[]));
}
unsafe impl RefEncode for Sample {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}
unsafe impl Encode for Time {
    const ENCODING: Encoding = crate::video_encoder::macos::ffi::CM_TIME_ENCODING;
}
#[link(name = "System")]
unsafe extern "C" {
    pub(super) fn dlsym(
        library: *mut std::ffi::c_void,
        name: *const std::ffi::c_char,
    ) -> *mut std::ffi::c_void;
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CMSampleBufferGetPresentationTimeStamp(sample: Handle) -> Time;
    pub(super) fn CMClockGetTypeID() -> usize;
    pub(super) fn CMClockGetHostTimeClock() -> *mut ClockObject;
    pub(super) fn CMClockGetTime(clock: *mut ClockObject) -> Time;
    pub(super) fn CMSyncGetRelativeRateAndAnchorTime(
        clock: Handle,
        relative: Handle,
        rate: *mut f64,
        source_anchor: *mut Time,
        host_anchor: *mut Time,
    ) -> i32;
    pub(super) fn CMSampleBufferGetDuration(sample: Handle) -> Time;
    pub(super) fn CMSampleBufferGetImageBuffer(sample: Handle) -> Handle;
    pub(super) fn CMSampleBufferGetSampleAttachmentsArray(
        sample: Handle,
        create_if_needed: u8,
    ) -> Handle;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CFGetTypeID(value: *const std::ffi::c_void) -> usize;
    pub(super) fn CFArrayGetTypeID() -> usize;
    pub(super) fn CFArrayGetCount(array: Handle) -> isize;
    pub(super) fn CFArrayGetValueAtIndex(array: Handle, index: isize) -> Handle;
    pub(super) fn CFDictionaryGetTypeID() -> usize;
    pub(super) fn CFDictionaryGetCount(dictionary: Handle) -> isize;
    pub(super) fn CFDictionaryGetValue(dictionary: Handle, key: Handle) -> Handle;
}
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CVPixelBufferGetBaseAddress(pixel: Handle) -> Handle;
    pub(super) fn CVPixelBufferGetBytesPerRow(pixel: Handle) -> usize;
    pub(super) fn CVBufferCopyAttachment(
        pixel: Handle,
        key: *const CFString,
        mode: *mut u32,
    ) -> *const CFType;
    pub(super) static kCVImageBufferCGColorSpaceKey: *const CFString;
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub(super) static kCGColorSpaceSRGB: *const CFString;
    pub(super) static kCGColorBlack: *const CFString;
    pub(super) fn CGColorGetConstantColor(name: *const CFString) -> *const ColorObject;
    pub(super) fn CGColorGetAlpha(color: *const ColorObject) -> f64;
    pub(super) fn CGColorSpaceGetTypeID() -> usize;
    pub(super) fn CGColorSpaceCopyName(space: Handle) -> *const CFString;
}
