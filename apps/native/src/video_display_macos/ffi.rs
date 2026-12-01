//! Additional decode APIs. Shared CF/CoreVideo layouts and functions come from
//! the existing Mac encoder bridge; no duplicate CF owner or loader is added.
#![allow(non_snake_case, non_upper_case_globals)]
use super::MediaTime;
pub(super) use crate::video_encoder::macos::ffi::{
    CFRetain, CMVideoFormatDescriptionGetDimensions, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferGetDataSize, CVPixelBufferGetHeight,
    CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType, CVPixelBufferGetPlaneCount,
    CVPixelBufferGetWidth, CVPixelBufferGetWidthOfPlane, CVPixelBufferLockBaseAddress,
    CVPixelBufferUnlockBaseAddress, Handle, VTSessionCopyProperty,
    kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferColorPrimariesKey,
    kCVImageBufferTransferFunction_ITU_R_709_2, kCVImageBufferTransferFunctionKey,
    kCVImageBufferYCbCrMatrix_ITU_R_709_2, kCVImageBufferYCbCrMatrixKey,
    kCVPixelBufferPixelFormatTypeKey,
};
use block2::Block;
use objc2_core_foundation::{CFDictionary, CFString, CFType};
use std::ffi::c_void;
pub(super) type Handler = dyn Fn(i32, u32, Handle, MediaTime, MediaTime);

// SAFETY: repr(C), scalar signedness/offsets/size and the by-value callback are
// checked by the Apple-header fixture. Use the SDK's anonymous CMTime encoding.
unsafe impl objc2::Encode for MediaTime {
    const ENCODING: objc2::Encoding = crate::video_encoder::macos::ffi::CM_TIME_ENCODING;
}
#[repr(C)]
pub(super) struct SampleTiming {
    pub duration: MediaTime,
    pub pts: MediaTime,
    pub dts: MediaTime,
}
#[repr(C)]
pub(super) struct Size {
    pub width: f64,
    pub height: f64,
}
#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    pub fn VTDecompressionSessionCreate(
        allocator: *const c_void,
        format: Handle,
        specification: *const CFDictionary,
        attributes: *const CFDictionary,
        callback: *const c_void,
        out: *mut Handle,
    ) -> i32;
    pub fn VTDecompressionSessionDecodeFrameWithOutputHandler(
        session: Handle,
        sample: Handle,
        flags: u32,
        info: *mut u32,
        handler: *mut Block<Handler>,
    ) -> i32;
    pub fn VTDecompressionSessionWaitForAsynchronousFrames(session: Handle) -> i32;
    pub fn VTDecompressionSessionInvalidate(session: Handle);
    pub static kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder: *const CFString;
    pub static kVTDecompressionPropertyKey_UsingHardwareAcceleratedVideoDecoder: *const CFString;
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub fn CMVideoFormatDescriptionCreateFromH264ParameterSets(
        allocator: *const c_void,
        count: usize,
        pointers: *const *const u8,
        sizes: *const usize,
        nal_width: i32,
        out: *mut Handle,
    ) -> i32;
    pub fn CMVideoFormatDescriptionGetPresentationDimensions(
        format: Handle,
        pixel_aspect: u8,
        clean_aperture: u8,
    ) -> Size;
    pub fn CMBlockBufferCreateWithMemoryBlock(
        allocator: *const c_void,
        memory: Handle,
        length: usize,
        block_allocator: *const c_void,
        custom_source: *const c_void,
        offset: usize,
        size: usize,
        flags: u32,
        out: *mut Handle,
    ) -> i32;
    pub fn CMBlockBufferReplaceDataBytes(
        source: *const c_void,
        destination: Handle,
        offset: usize,
        size: usize,
    ) -> i32;
    pub fn CMSampleBufferCreateReady(
        allocator: *const c_void,
        data: Handle,
        format: Handle,
        samples: isize,
        timing_count: isize,
        timings: *const SampleTiming,
        size_count: isize,
        sizes: *const usize,
        out: *mut Handle,
    ) -> i32;
}
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    pub fn CVBufferCopyAttachment(
        buffer: Handle,
        key: *const CFString,
        mode: *mut u32,
    ) -> *const CFType;
    pub static kCVImageBufferTransferFunction_sRGB: *const CFString;
    pub static kCVImageBufferYCbCrMatrix_ITU_R_601_4: *const CFString;
    pub static kCVImageBufferColorPrimaries_SMPTE_C: *const CFString;
    pub static kCVImageBufferColorPrimaries_EBU_3213: *const CFString;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFEqual(a: *const c_void, b: *const c_void) -> u8;
}
