//! Apple SDK contracts, checked by tests/macos-video-encoder/abi.c on Mac.
//! All handles are CF objects; only opaque pointers cross these declarations.
#![allow(non_snake_case, non_upper_case_globals)]

// CMTime is an anonymous SDK structure. Keep the same encoding across the
// screen, camera and decoder bridges; the real SCK setter/getter tests it.
pub(crate) const CM_TIME_ENCODING: objc2::Encoding = objc2::Encoding::Struct(
    "?",
    &[
        <i64 as objc2::Encode>::ENCODING,
        <i32 as objc2::Encode>::ENCODING,
        <u32 as objc2::Encode>::ENCODING,
        <i64 as objc2::Encode>::ENCODING,
    ],
);
use super::MediaTime;
use block2::Block;
use objc2_core_foundation::{CFDictionary, CFString, CFType};
use std::ffi::c_void;

pub(crate) type Handle = *mut c_void;
pub(crate) type Handler = dyn Fn(i32, u32, Handle);
#[repr(C)]
pub(crate) struct Dimensions {
    pub width: i32,
    pub height: i32,
}

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    pub fn VTCompressionSessionCreate(
        allocator: *const c_void,
        width: i32,
        height: i32,
        codec: u32,
        specification: *const CFDictionary,
        attributes: *const CFDictionary,
        compressed_allocator: *const c_void,
        callback: Option<unsafe extern "C" fn(Handle, Handle, i32, u32, Handle)>,
        context: Handle,
        out: *mut Handle,
    ) -> i32;
    pub fn VTSessionSetProperty(session: Handle, key: *const CFString, value: *const CFType)
    -> i32;
    pub fn VTSessionCopyProperty(
        session: Handle,
        key: *const CFString,
        allocator: *const c_void,
        value: *mut *const CFType,
    ) -> i32;
    pub fn VTCompressionSessionPrepareToEncodeFrames(session: Handle) -> i32;
    pub fn VTCompressionSessionGetPixelBufferPool(session: Handle) -> Handle;
    pub fn VTCompressionSessionEncodeFrameWithOutputHandler(
        session: Handle,
        image: Handle,
        pts: MediaTime,
        duration: MediaTime,
        properties: *const CFDictionary,
        flags: *mut u32,
        handler: *mut Block<Handler>,
    ) -> i32;
    pub fn VTCompressionSessionCompleteFrames(session: Handle, until: MediaTime) -> i32;
    pub fn VTCompressionSessionInvalidate(session: Handle);
    #[cfg(target_os = "macos")]
    pub static kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder: *const CFString;
    #[cfg(target_os = "macos")]
    pub static kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder: *const CFString;
    pub static kVTCompressionPropertyKey_ProfileLevel: *const CFString;
    pub static kVTProfileLevel_H264_Baseline_AutoLevel: *const CFString;
    /// macOS 12 / iOS 15 and later (the deployment floor). Live only.
    pub static kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel: *const CFString;
    pub static kVTCompressionPropertyKey_AllowFrameReordering: *const CFString;
    pub static kVTCompressionPropertyKey_RealTime: *const CFString;
    pub static kVTCompressionPropertyKey_AverageBitRate: *const CFString;
    pub static kVTCompressionPropertyKey_ExpectedFrameRate: *const CFString;
    pub static kVTCompressionPropertyKey_MaxKeyFrameInterval: *const CFString;
    pub static kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration: *const CFString;
    pub static kVTCompressionPropertyKey_ColorPrimaries: *const CFString;
    pub static kVTCompressionPropertyKey_TransferFunction: *const CFString;
    pub static kVTCompressionPropertyKey_YCbCrMatrix: *const CFString;
    pub static kVTEncodeFrameOptionKey_ForceKeyFrame: *const CFString;
}
// Both hardware keys were introduced on iOS 17.4. Never import these data
// symbols into an iOS binary that still supports 17.0, even behind a branch.
#[cfg(target_os = "ios")]
pub(super) fn ios_hardware_encoder_keys() -> Option<(*const CFString, *const CFString)> {
    // VideoToolbox is process-loaded by the framework link above. dlsym returns
    // the address of each exported CFStringRef global, not the CFString itself.
    // SAFETY: present symbols have the SDK-checked CFStringRef data type.
    // The linked framework stays loaded for this process.
    unsafe {
        super::hardware_keys::resolve(objc2::available!(ios = 17.4), |name| {
            libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr())
        })
    }
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    pub fn CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(
        allocator: *const c_void,
        pool: Handle,
        attributes: *const CFDictionary,
        out: *mut Handle,
    ) -> i32;
    pub fn CVPixelBufferLockBaseAddress(pixel: Handle, flags: u64) -> i32;
    pub fn CVPixelBufferUnlockBaseAddress(pixel: Handle, flags: u64) -> i32;
    pub fn CVPixelBufferGetWidth(pixel: Handle) -> usize;
    pub fn CVPixelBufferGetHeight(pixel: Handle) -> usize;
    pub fn CVPixelBufferGetPixelFormatType(pixel: Handle) -> u32;
    pub fn CVPixelBufferGetPlaneCount(pixel: Handle) -> usize;
    pub fn CVPixelBufferGetWidthOfPlane(pixel: Handle, plane: usize) -> usize;
    pub fn CVPixelBufferGetHeightOfPlane(pixel: Handle, plane: usize) -> usize;
    pub fn CVPixelBufferGetBytesPerRowOfPlane(pixel: Handle, plane: usize) -> usize;
    pub fn CVPixelBufferGetBaseAddressOfPlane(pixel: Handle, plane: usize) -> Handle;
    pub fn CVPixelBufferGetDataSize(pixel: Handle) -> usize;
    pub fn CVBufferSetAttachment(
        buffer: Handle,
        key: *const CFString,
        value: *const CFType,
        mode: u32,
    );
    /// Returns a nullable +1 CF object, adopted and released by the caller.
    pub fn CVBufferCopyAttachment(
        buffer: Handle,
        key: *const CFString,
        mode: *mut u32,
    ) -> *const CFType;
    pub static kCVPixelBufferPixelFormatTypeKey: *const CFString;
    pub static kCVPixelBufferWidthKey: *const CFString;
    pub static kCVPixelBufferHeightKey: *const CFString;
    pub static kCVPixelBufferPoolAllocationThresholdKey: *const CFString;
    pub static kCVImageBufferColorPrimariesKey: *const CFString;
    pub static kCVImageBufferTransferFunctionKey: *const CFString;
    pub static kCVImageBufferYCbCrMatrixKey: *const CFString;
    pub static kCVImageBufferChromaLocationTopFieldKey: *const CFString;
    pub static kCVImageBufferChromaLocation_Center: *const CFString;
    pub static kCVImageBufferColorPrimaries_ITU_R_709_2: *const CFString;
    pub static kCVImageBufferTransferFunction_ITU_R_709_2: *const CFString;
    pub static kCVImageBufferYCbCrMatrix_ITU_R_709_2: *const CFString;
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub fn CMSampleBufferDataIsReady(sample: Handle) -> u8;
    pub fn CMSampleBufferGetNumSamples(sample: Handle) -> isize;
    pub fn CMSampleBufferGetPresentationTimeStamp(sample: Handle) -> MediaTime;
    pub fn CMSampleBufferGetDecodeTimeStamp(sample: Handle) -> MediaTime;
    pub fn CMSampleBufferGetDuration(sample: Handle) -> MediaTime;
    pub fn CMSampleBufferGetFormatDescription(sample: Handle) -> Handle;
    pub fn CMSampleBufferGetDataBuffer(sample: Handle) -> Handle;
    pub fn CMFormatDescriptionGetMediaSubType(format: Handle) -> u32;
    pub fn CMVideoFormatDescriptionGetDimensions(format: Handle) -> Dimensions;
    pub fn CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
        format: Handle,
        index: usize,
        pointer: *mut *const u8,
        size: *mut usize,
        count: *mut usize,
        nal_width: *mut i32,
    ) -> i32;
    pub fn CMBlockBufferGetDataLength(buffer: Handle) -> usize;
    pub fn CMBlockBufferCopyDataBytes(
        buffer: Handle,
        offset: usize,
        size: usize,
        destination: Handle,
    ) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFEqual(left: *const c_void, right: *const c_void) -> u8;
    pub fn CFRetain(value: *const c_void) -> *const c_void;
    pub fn CFRelease(value: *const c_void);
}
