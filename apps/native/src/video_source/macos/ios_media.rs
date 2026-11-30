//! Only CoreMedia/CoreVideo declarations used by the shared camera adapter.
//! Keeps iOS camera capture independent of the gated macOS encoder module.
#![allow(non_snake_case, non_upper_case_globals)]
use objc2_core_foundation::CFString;
pub(crate) type Handle = *mut std::ffi::c_void;
#[repr(C)]
pub(crate) struct Dimensions {
    pub width: i32,
    pub height: i32,
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub(crate) fn CMSampleBufferDataIsReady(sample: Handle) -> u8;
    pub(crate) fn CMSampleBufferGetNumSamples(sample: Handle) -> isize;
    pub(crate) fn CMFormatDescriptionGetMediaSubType(format: Handle) -> u32;
    pub(crate) fn CMVideoFormatDescriptionGetDimensions(format: Handle) -> Dimensions;
}
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    pub(crate) fn CVPixelBufferLockBaseAddress(pixel: Handle, flags: u64) -> i32;
    pub(crate) fn CVPixelBufferUnlockBaseAddress(pixel: Handle, flags: u64) -> i32;
    pub(crate) fn CVPixelBufferGetWidth(pixel: Handle) -> usize;
    pub(crate) fn CVPixelBufferGetHeight(pixel: Handle) -> usize;
    pub(crate) fn CVPixelBufferGetPixelFormatType(pixel: Handle) -> u32;
    pub(crate) fn CVPixelBufferGetPlaneCount(pixel: Handle) -> usize;
    pub(crate) fn CVPixelBufferGetWidthOfPlane(pixel: Handle, plane: usize) -> usize;
    pub(crate) fn CVPixelBufferGetHeightOfPlane(pixel: Handle, plane: usize) -> usize;
    pub(crate) fn CVPixelBufferGetBytesPerRowOfPlane(pixel: Handle, plane: usize) -> usize;
    pub(crate) fn CVPixelBufferGetBaseAddressOfPlane(pixel: Handle, plane: usize) -> Handle;
    pub(crate) fn CVPixelBufferGetDataSize(pixel: Handle) -> usize;
    pub(crate) static kCVPixelBufferPixelFormatTypeKey: *const CFString;
    pub(crate) static kCVImageBufferColorPrimariesKey: *const CFString;
    pub(crate) static kCVImageBufferTransferFunctionKey: *const CFString;
    pub(crate) static kCVImageBufferYCbCrMatrixKey: *const CFString;
    pub(crate) static kCVImageBufferColorPrimaries_ITU_R_709_2: *const CFString;
    pub(crate) static kCVImageBufferTransferFunction_ITU_R_709_2: *const CFString;
    pub(crate) static kCVImageBufferYCbCrMatrix_ITU_R_709_2: *const CFString;
}
