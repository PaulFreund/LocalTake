//! iOS-only SDK policy. Video input only; the existing audio owner keeps the
//! shared AVAudioSession. No microphone query, permission prompt or audio API.
use super::{Error, Result, ffi::*};
use crate::video_source::ios::orientation::Orientation;
use crate::video_source::ios::{Session, SessionState};
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSBundle, NSString};
use std::ptr;

pub(super) fn authorized() -> bool {
    autoreleasepool(|_| {
        let purpose = NSBundle::mainBundle()
            .objectForInfoDictionaryKey(&NSString::from_str("NSCameraUsageDescription"));
        let purpose = purpose.as_ref().and_then(|v| v.downcast_ref::<NSString>());
        let valid = purpose.is_some_and(|v| {
            v.length() > 0 && v.length() <= 4096 && !v.to_string().trim().is_empty()
        });
        valid && unsafe { AVCaptureDevice::authorizationStatusForMediaType(AVMediaTypeVideo) } == 3
    })
}
impl Session for AVCaptureSession {
    fn automatic_audio(&self, enabled: bool) {
        unsafe { self.setAutomaticallyConfiguresApplicationAudioSession(enabled.into()) }
    }
    fn shared_audio(&self, enabled: bool) {
        unsafe { self.setUsesApplicationAudioSession(enabled.into()) }
    }
    fn input_priority(&self) -> Result<()> {
        unsafe {
            if !self
                .canSetSessionPreset(AVCaptureSessionPresetInputPriority)
                .as_bool()
            {
                return Err(Error::Format);
            }
            self.setSessionPreset(AVCaptureSessionPresetInputPriority);
        }
        Ok(())
    }
    fn state(&self) -> SessionState {
        unsafe {
            SessionState {
                shared_audio: self.usesApplicationAudioSession().as_bool(),
                automatic_audio: self
                    .automaticallyConfiguresApplicationAudioSession()
                    .as_bool(),
                input_priority: &*self.sessionPreset() == AVCaptureSessionPresetInputPriority,
                interrupted: self.isInterrupted().as_bool(),
            }
        }
    }
}
pub(super) fn check(connection: &AVCaptureConnection, orientation: Orientation) -> Result<()> {
    unsafe {
        orientation.check_connection(
            connection.videoRotationAngle(),
            connection.automaticallyAdjustsVideoMirroring().as_bool(),
            connection.isVideoMirrored().as_bool(),
        )
    }
}
pub(super) fn configure_connection(
    connection: &AVCaptureConnection,
    orientation: Orientation,
) -> Result<()> {
    unsafe {
        if !connection
            .isVideoRotationAngleSupported(orientation.angle())
            .as_bool()
        {
            return Err(Error::Format);
        }
        connection.setVideoRotationAngle(orientation.angle());
        connection.setAutomaticallyAdjustsVideoMirroring(false.into());
        if connection.isVideoMirroringSupported().as_bool() {
            connection.setVideoMirrored(false.into());
        }
    }
    check(connection, orientation)
}
pub(super) fn check_connection(
    output: &AVCaptureVideoDataOutput,
    expected: &AVCaptureConnection,
    orientation: Orientation,
) -> Result<()> {
    let actual =
        unsafe { output.connectionWithMediaType(AVMediaTypeVideo) }.ok_or(Error::Changed)?;
    if !ptr::eq(&*actual, expected) {
        return Err(Error::Changed);
    }
    check(expected, orientation)
}
