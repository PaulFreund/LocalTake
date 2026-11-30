//! Shared checked CoreVideo NV12 read for borrowed ReplayKit/SCK samples.
#![allow(non_snake_case, non_upper_case_globals)]
use super::{Error, Result, frames};
pub(in crate::ios_screen) use crate::video_encoder::macos::ffi::{
    CMFormatDescriptionGetMediaSubType, CMSampleBufferDataIsReady, CMSampleBufferGetNumSamples,
    CMVideoFormatDescriptionGetDimensions, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferGetDataSize, CVPixelBufferGetHeight,
    CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType, CVPixelBufferGetPlaneCount,
    CVPixelBufferGetWidth, CVPixelBufferGetWidthOfPlane, CVPixelBufferLockBaseAddress,
    CVPixelBufferUnlockBaseAddress, Handle, kCVImageBufferColorPrimaries_ITU_R_709_2,
    kCVImageBufferColorPrimariesKey, kCVImageBufferTransferFunction_ITU_R_709_2,
    kCVImageBufferTransferFunctionKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2,
    kCVImageBufferYCbCrMatrixKey,
};
use frames::{
    Chroma, Key, Tag, Time,
    pixels::{Info, Pixel},
};
use objc2_core_foundation::{CFGetTypeID, CFRetained, CFString, CFType};
use std::{
    marker::PhantomData,
    ptr::{self, NonNull},
    rc::Rc,
};
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CMSampleBufferIsValid(sample: Handle) -> u8;
    fn CMSampleBufferGetPresentationTimeStamp(sample: Handle) -> Time;
    fn CMSampleBufferGetDuration(sample: Handle) -> Time;
    fn CMSampleBufferGetImageBuffer(sample: Handle) -> Handle;
    fn CMSampleBufferGetFormatDescription(sample: Handle) -> Handle;
    fn CMFormatDescriptionGetMediaType(description: Handle) -> u32;
}
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferGetTypeID() -> usize;
    pub(in crate::ios_screen) fn CVBufferCopyAttachment(
        pixel: Handle,
        key: *const CFString,
        mode: *mut u32,
    ) -> *const CFType;
    pub(in crate::ios_screen) static kCVImageBufferTransferFunction_sRGB: *const CFString;
    pub(in crate::ios_screen) static kCVImageBufferYCbCrMatrix_ITU_R_601_4: *const CFString;
    static kCVImageBufferChromaLocationTopFieldKey: *const CFString;
    static kCVImageBufferChromaLocation_Center: *const CFString;
    fn CVPixelBufferGetBaseAddress(pixel: Handle) -> Handle;
    fn CVPixelBufferGetBytesPerRow(pixel: Handle) -> usize;
    static kCVImageBufferCGColorSpaceKey: *const CFString;
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceGetTypeID() -> usize;
    fn CGColorSpaceCopyName(space: Handle) -> *const CFString;
    static kCGColorSpaceSRGB: *const CFString;
}
fn status(code: i32) -> Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(Error::PixelStatus(code))
    }
}
pub(super) struct NativePixel<'sample> {
    raw: Handle,
    _sample: PhantomData<&'sample ()>,
    _callback_only: PhantomData<Rc<()>>,
}
// SAFETY: Created only inside the SDK's borrowed sample callback after sample
// and image type checks. CoreVideo owns these plane allocations through that
// callback; shared copy validates all dimensions/extents before creating slices.
unsafe impl Pixel for NativePixel<'_> {
    fn info(&self) -> Info {
        unsafe {
            Info {
                format: CVPixelBufferGetPixelFormatType(self.raw),
                width: CVPixelBufferGetWidth(self.raw),
                height: CVPixelBufferGetHeight(self.raw),
                planes: CVPixelBufferGetPlaneCount(self.raw),
                y_width: CVPixelBufferGetWidthOfPlane(self.raw, 0),
                y_height: CVPixelBufferGetHeightOfPlane(self.raw, 0),
                uv_width: CVPixelBufferGetWidthOfPlane(self.raw, 1),
                uv_height: CVPixelBufferGetHeightOfPlane(self.raw, 1),
                y_stride: CVPixelBufferGetBytesPerRowOfPlane(self.raw, 0),
                uv_stride: CVPixelBufferGetBytesPerRowOfPlane(self.raw, 1),
                bytes: CVPixelBufferGetDataSize(self.raw),
            }
        }
    }
    fn lock(&self) -> Result<()> {
        status(unsafe { CVPixelBufferLockBaseAddress(self.raw, 1) })
    }
    fn unlock(&self) -> Result<()> {
        status(unsafe { CVPixelBufferUnlockBaseAddress(self.raw, 1) })
    }
    unsafe fn plane(&self, index: usize) -> *const u8 {
        unsafe { CVPixelBufferGetBaseAddressOfPlane(self.raw, index).cast() }
    }
    fn tag(&self, key: Key) -> Tag {
        attachment(self.raw, key)
    }
    fn chroma(&self) -> Chroma {
        let raw = unsafe {
            CVBufferCopyAttachment(
                self.raw,
                kCVImageBufferChromaLocationTopFieldKey,
                ptr::null_mut(),
            )
        };
        let Some(value) =
            (unsafe { NonNull::new(raw.cast_mut()).map(|p| CFRetained::<CFType>::from_raw(p)) })
        else {
            return Chroma::Unknown;
        };
        match value.downcast_ref::<CFString>() {
            Some(text)
                if (1..=128).contains(&text.length())
                    && text == unsafe { &*kCVImageBufferChromaLocation_Center } =>
            {
                Chroma::Center
            }
            _ => Chroma::Unknown,
        }
    }
}
fn attachment(raw: Handle, key: Key) -> Tag {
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
    let Some(value) = (unsafe {
        NonNull::new(CVBufferCopyAttachment(raw, key, ptr::null_mut()).cast_mut())
            .map(|p| CFRetained::<CFType>::from_raw(p))
    }) else {
        return Tag::Unknown;
    };
    let Some(text) = value.downcast_ref::<CFString>() else {
        return Tag::Unknown;
    };
    if !(1..=128).contains(&text.length()) {
        return Tag::Unknown;
    }
    if !first.is_null() && text == unsafe { &*first } {
        first_tag
    } else if !second.is_null() && text == unsafe { &*second } {
        second_tag
    } else {
        Tag::Unknown
    }
}
/// # Safety
/// raw is a live borrowed CMSampleBuffer owned by the SDK callback, and owner
/// keeps that same sample valid through this function and the returned pixel.
/// Neither the sample nor its image is retained or made Send.
pub(super) unsafe fn read<'sample, T: ?Sized>(
    raw: Handle,
    owner: &'sample T,
) -> Result<(Time, Time, NativePixel<'sample>)> {
    unsafe { read_format(raw, owner, false) }
}
pub(super) struct NativeBgra<'sample>(NativePixel<'sample>);
// SAFETY: same borrowed CVPixelBuffer and lock lifetime as NativePixel. The
// checked nonplanar format uses the chunky base address, never plane pointers.
unsafe impl frames::bgra::Pixel for NativeBgra<'_> {
    fn info(&self) -> frames::bgra::Info {
        unsafe {
            frames::bgra::Info {
                format: CVPixelBufferGetPixelFormatType(self.0.raw),
                width: CVPixelBufferGetWidth(self.0.raw),
                height: CVPixelBufferGetHeight(self.0.raw),
                planes: CVPixelBufferGetPlaneCount(self.0.raw),
                stride: CVPixelBufferGetBytesPerRow(self.0.raw),
                bytes: CVPixelBufferGetDataSize(self.0.raw),
            }
        }
    }
    fn srgb(&self) -> bool {
        let Some(value) = (unsafe {
            NonNull::new(
                CVBufferCopyAttachment(self.0.raw, kCVImageBufferCGColorSpaceKey, ptr::null_mut())
                    .cast_mut(),
            )
            .map(|p| CFRetained::<CFType>::from_raw(p))
        }) else {
            return false;
        };
        if CFGetTypeID(Some(&value)) != unsafe { CGColorSpaceGetTypeID() } {
            return false;
        }
        let Some(name) = (unsafe {
            NonNull::new(CGColorSpaceCopyName(ptr::from_ref(&*value).cast_mut().cast()).cast_mut())
                .map(|p| CFRetained::<CFString>::from_raw(p))
        }) else {
            return false;
        };
        (1..=128).contains(&name.length()) && &*name == unsafe { &*kCGColorSpaceSRGB }
    }
    fn lock(&self) -> Result<()> {
        self.0.lock()
    }
    fn unlock(&self) -> Result<()> {
        self.0.unlock()
    }
    unsafe fn base(&self) -> *const u8 {
        unsafe { CVPixelBufferGetBaseAddress(self.0.raw).cast() }
    }
}
/// # Safety
/// Same actual callback-owned sample/lifetime contract as read(); no SDK media
/// retain or Send escape. Explicit named sRGB and alpha are checked on copy.
pub(super) unsafe fn read_bgra<'sample, T: ?Sized>(
    raw: Handle,
    owner: &'sample T,
) -> Result<(Time, Time, NativeBgra<'sample>)> {
    let (pts, duration, pixel) = unsafe { read_format(raw, owner, true) }?;
    Ok((pts, duration, NativeBgra(pixel)))
}
unsafe fn read_format<'sample, T: ?Sized>(
    raw: Handle,
    _owner: &'sample T,
    bgra: bool,
) -> Result<(Time, Time, NativePixel<'sample>)> {
    unsafe {
        if CMSampleBufferIsValid(raw) == 0
            || CMSampleBufferDataIsReady(raw) == 0
            || CMSampleBufferGetNumSamples(raw) != 1
        {
            return Err(Error::Sample);
        }
    }
    let description = unsafe { CMSampleBufferGetFormatDescription(raw) };
    let pixel = unsafe { CMSampleBufferGetImageBuffer(raw) };
    if description.is_null()
        || pixel.is_null()
        || CFGetTypeID(Some(unsafe { &*pixel.cast::<CFType>() }))
            != unsafe { CVPixelBufferGetTypeID() }
        || unsafe { CMFormatDescriptionGetMediaType(description) } != u32::from_be_bytes(*b"vide")
    {
        return Err(Error::Format);
    }
    let format = unsafe { CMFormatDescriptionGetMediaSubType(description) };
    let dimensions = unsafe { CMVideoFormatDescriptionGetDimensions(description) };
    let format_matches = if bgra {
        format == frames::bgra::FORMAT
    } else {
        matches!(format, frames::VIDEO | frames::FULL)
    };
    if !format_matches
        || unsafe { CVPixelBufferGetPlaneCount(pixel) } != if bgra { 0 } else { 2 }
        || format != unsafe { CVPixelBufferGetPixelFormatType(pixel) }
        || dimensions.width <= 0
        || dimensions.height <= 0
        || dimensions.width as usize != unsafe { CVPixelBufferGetWidth(pixel) }
        || dimensions.height as usize != unsafe { CVPixelBufferGetHeight(pixel) }
    {
        return Err(Error::Format);
    }
    Ok((
        unsafe { CMSampleBufferGetPresentationTimeStamp(raw) },
        unsafe { CMSampleBufferGetDuration(raw) },
        NativePixel {
            raw: pixel,
            _sample: PhantomData,
            _callback_only: PhantomData,
        },
    ))
}
