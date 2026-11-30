//! Narrow SDK declarations, mirrored by tests/macos-camera-source/abi.m.
#![allow(non_snake_case)]
use super::Time;
#[cfg(target_os = "macos")]
pub(super) use crate::video_encoder::macos::ffi::{
    CMFormatDescriptionGetMediaSubType, CMSampleBufferDataIsReady, CMSampleBufferGetNumSamples,
    CMVideoFormatDescriptionGetDimensions, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferGetDataSize, CVPixelBufferGetHeight,
    CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType, CVPixelBufferGetPlaneCount,
    CVPixelBufferGetWidth, CVPixelBufferGetWidthOfPlane, CVPixelBufferLockBaseAddress,
    CVPixelBufferUnlockBaseAddress, Handle, kCVImageBufferColorPrimaries_ITU_R_709_2,
    kCVImageBufferColorPrimariesKey, kCVImageBufferTransferFunction_ITU_R_709_2,
    kCVImageBufferTransferFunctionKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2,
    kCVImageBufferYCbCrMatrixKey, kCVPixelBufferPixelFormatTypeKey,
};
#[cfg(target_os = "ios")]
#[path = "ios_media.rs"]
mod ios_media;
#[cfg(target_os = "ios")]
pub(super) use ios_media::*;
use objc2_core_foundation::{CFString, CFType};
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    pub fn CVBufferCopyAttachment(
        buffer: Handle,
        key: *const CFString,
        mode: *mut u32,
    ) -> *const CFType;
    pub static kCVImageBufferTransferFunction_sRGB: *const CFString;
    pub static kCVImageBufferYCbCrMatrix_ITU_R_601_4: *const CFString;
}
use objc2::{
    Encode, Encoding, RefEncode, extern_class, extern_methods, extern_protocol,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString};
unsafe impl Encode for Time {
    const ENCODING: Encoding = crate::video_encoder::macos::ffi::CM_TIME_ENCODING;
}
#[repr(C)]
pub(super) struct Sample {
    _private: [u8; 0],
}
unsafe impl RefEncode for Sample {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}
#[repr(C)]
pub(super) struct Description {
    _private: [u8; 0],
}
unsafe impl RefEncode for Description {
    const ENCODING_REF: Encoding =
        Encoding::Pointer(&Encoding::Struct("opaqueCMFormatDescription", &[]));
}
#[repr(C)]
pub(crate) struct ClockObject {
    _private: [u8; 0],
}
unsafe impl RefEncode for ClockObject {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("OpaqueCMClock", &[]));
}
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct AVCaptureDevice;
);
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct AVCaptureDeviceFormat;
);
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct AVFrameRateRange;
);
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct AVCaptureDeviceInput;
);
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct AVCaptureSession;
);
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct AVCaptureVideoDataOutput;
);
#[cfg(target_os = "ios")]
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct AVCaptureConnection;
);
extern_protocol!(
    pub(super) unsafe trait AVCaptureVideoDataOutputSampleBufferDelegate:
        NSObjectProtocol
    {
    }
);
impl AVCaptureDevice {
    extern_methods!(
        #[cfg(target_os = "ios")]
        #[unsafe(method(authorizationStatusForMediaType:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn authorizationStatusForMediaType(media: &NSString) -> isize;
        #[unsafe(method(deviceWithUniqueID:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn deviceWithUniqueID(id: &NSString) -> Option<Retained<Self>>;
        #[unsafe(method(uniqueID))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn uniqueID(&self) -> Option<Retained<NSString>>;
        #[unsafe(method(hasMediaType:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn hasMediaType(&self, media: &NSString) -> Bool;
        #[unsafe(method(isConnected))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn isConnected(&self) -> Bool;
        #[cfg(target_os = "macos")]
        #[unsafe(method(isSuspended))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn isSuspended(&self) -> Bool;
        #[unsafe(method(formats))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn formats(&self) -> Retained<NSArray<AVCaptureDeviceFormat>>;
        #[unsafe(method(activeFormat))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn activeFormat(&self) -> Retained<AVCaptureDeviceFormat>;
        #[unsafe(method(setActiveFormat:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setActiveFormat(&self, format: &AVCaptureDeviceFormat);
        #[unsafe(method(activeVideoMinFrameDuration))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn activeVideoMinFrameDuration(&self) -> Time;
        #[unsafe(method(activeVideoMaxFrameDuration))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn activeVideoMaxFrameDuration(&self) -> Time;
        #[unsafe(method(setActiveVideoMinFrameDuration:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setActiveVideoMinFrameDuration(&self, duration: Time);
        #[unsafe(method(setActiveVideoMaxFrameDuration:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setActiveVideoMaxFrameDuration(&self, duration: Time);
        #[unsafe(method(lockForConfiguration:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn lockForConfiguration(&self, error: *mut *mut AnyObject) -> Bool;
        #[unsafe(method(unlockForConfiguration))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn unlockForConfiguration(&self);
    );
}
impl AVCaptureDeviceFormat {
    extern_methods!(
        #[unsafe(method(formatDescription))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn formatDescription(&self) -> *mut Description;
        #[unsafe(method(videoSupportedFrameRateRanges))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn videoSupportedFrameRateRanges(
            &self,
        ) -> Retained<NSArray<AVFrameRateRange>>;
    );
}
impl AVFrameRateRange {
    extern_methods!(
        #[unsafe(method(minFrameDuration))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn minFrameDuration(&self) -> Time;
        #[unsafe(method(maxFrameDuration))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn maxFrameDuration(&self) -> Time;
    );
}
impl AVCaptureDeviceInput {
    extern_methods!(
        #[unsafe(method(deviceInputWithDevice:error:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn deviceInputWithDevice(
            device: &AVCaptureDevice,
            error: *mut *mut AnyObject,
        ) -> Option<Retained<Self>>;
    );
}
impl AVCaptureSession {
    extern_methods!(
        #[unsafe(method(synchronizationClock))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn synchronizationClock(&self) -> *mut ClockObject;
        #[cfg(target_os = "macos")]
        #[unsafe(method(masterClock))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn masterClock(&self) -> *mut ClockObject;
        #[unsafe(method(new))]
        #[unsafe(method_family=new)]
        pub(super) fn new() -> Retained<Self>;
        #[unsafe(method(beginConfiguration))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn beginConfiguration(&self);
        #[unsafe(method(commitConfiguration))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn commitConfiguration(&self);
        #[unsafe(method(canAddInput:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn canAddInput(&self, input: &AVCaptureDeviceInput) -> Bool;
        #[unsafe(method(addInput:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn addInput(&self, input: &AVCaptureDeviceInput);
        #[unsafe(method(canAddOutput:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn canAddOutput(&self, output: &AVCaptureVideoDataOutput) -> Bool;
        #[unsafe(method(addOutput:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn addOutput(&self, output: &AVCaptureVideoDataOutput);
        #[unsafe(method(startRunning))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn startRunning(&self);
        #[unsafe(method(stopRunning))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn stopRunning(&self);
        #[unsafe(method(isRunning))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn isRunning(&self) -> Bool;
        #[cfg(target_os = "ios")]
        #[unsafe(method(isInterrupted))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn isInterrupted(&self) -> Bool;
        #[cfg(target_os = "ios")]
        #[unsafe(method(usesApplicationAudioSession))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn usesApplicationAudioSession(&self) -> Bool;
        #[cfg(target_os = "ios")]
        #[unsafe(method(setUsesApplicationAudioSession:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setUsesApplicationAudioSession(&self, value: Bool);
        #[cfg(target_os = "ios")]
        #[unsafe(method(automaticallyConfiguresApplicationAudioSession))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn automaticallyConfiguresApplicationAudioSession(&self) -> Bool;
        #[cfg(target_os = "ios")]
        #[unsafe(method(setAutomaticallyConfiguresApplicationAudioSession:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setAutomaticallyConfiguresApplicationAudioSession(&self, value: Bool);
        #[cfg(target_os = "ios")]
        #[unsafe(method(sessionPreset))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn sessionPreset(&self) -> Retained<NSString>;
        #[cfg(target_os = "ios")]
        #[unsafe(method(setSessionPreset:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setSessionPreset(&self, value: &NSString);
        #[cfg(target_os = "ios")]
        #[unsafe(method(canSetSessionPreset:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn canSetSessionPreset(&self, value: &NSString) -> Bool;
    );
}
#[cfg(target_os = "ios")]
impl AVCaptureConnection {
    extern_methods!(
        #[unsafe(method(isVideoRotationAngleSupported:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn isVideoRotationAngleSupported(&self, angle: f64) -> Bool;
        #[unsafe(method(videoRotationAngle))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn videoRotationAngle(&self) -> f64;
        #[unsafe(method(setVideoRotationAngle:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setVideoRotationAngle(&self, angle: f64);
        #[unsafe(method(automaticallyAdjustsVideoMirroring))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn automaticallyAdjustsVideoMirroring(&self) -> Bool;
        #[unsafe(method(setAutomaticallyAdjustsVideoMirroring:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setAutomaticallyAdjustsVideoMirroring(&self, value: Bool);
        #[unsafe(method(isVideoMirrored))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn isVideoMirrored(&self) -> Bool;
        #[unsafe(method(isVideoMirroringSupported))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn isVideoMirroringSupported(&self) -> Bool;
        #[unsafe(method(setVideoMirrored:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setVideoMirrored(&self, value: Bool);
    );
}
impl AVCaptureVideoDataOutput {
    extern_methods!(
        #[cfg(target_os = "ios")]
        #[unsafe(method(connectionWithMediaType:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn connectionWithMediaType(
            &self,
            media: &NSString,
        ) -> Option<Retained<AVCaptureConnection>>;
        #[unsafe(method(new))]
        #[unsafe(method_family=new)]
        pub(super) fn new() -> Retained<Self>;
        #[unsafe(method(setVideoSettings:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setVideoSettings(&self, settings: &AnyObject);
        #[unsafe(method(setAlwaysDiscardsLateVideoFrames:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setAlwaysDiscardsLateVideoFrames(&self, discard: Bool);
        #[unsafe(method(setSampleBufferDelegate:queue:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setSampleBufferDelegate(
            &self,
            delegate: Option<&AnyObject>,
            queue: Option<&AnyObject>,
        );
    );
}
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    pub(super) static AVMediaTypeVideo: &'static NSString;
    #[cfg(target_os = "ios")]
    pub(super) static AVMediaTypeAudio: &'static NSString;
    #[cfg(target_os = "ios")]
    pub(super) static AVCaptureSessionPresetInputPriority: &'static NSString;
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CMSampleBufferGetImageBuffer(sample: Handle) -> Handle;
    pub(super) fn CMSampleBufferGetPresentationTimeStamp(sample: Handle) -> Time;
    pub(super) fn CMSampleBufferGetDuration(sample: Handle) -> Time;
    pub(super) fn CMClockGetHostTimeClock() -> *mut ClockObject;
    pub(super) fn CMClockGetTypeID() -> usize;
    pub(super) fn CMClockGetTime(clock: *mut ClockObject) -> Time;
    pub(super) fn CMSyncGetRelativeRateAndAnchorTime(
        source: Handle,
        host: Handle,
        rate: *mut f64,
        source_anchor: *mut Time,
        host_anchor: *mut Time,
    ) -> i32;
}
