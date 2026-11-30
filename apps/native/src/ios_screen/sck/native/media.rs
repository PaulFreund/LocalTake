//! Borrowed SCK metadata. Runtime symbols preserve the iOS17 deployment target.
#![allow(non_snake_case)]
use super::{Borrowed, Error, Result, framework};
use crate::ios_screen::{
    frames::{Meta, Orientation, bgra::Storage, ordered::Port},
    native_pixel::{self, Handle},
};
use objc2_core_foundation::{CFGetTypeID, CFNumber, CFString, CFType};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy)]
pub(super) struct Keys {
    status: usize,
    orientation: usize,
}
pub(super) fn keys() -> Result<Keys> {
    static KEYS: OnceLock<Result<Keys>> = OnceLock::new();
    *KEYS.get_or_init(|| {
        let library = framework()? as *mut std::ffi::c_void;
        let key = |name: &std::ffi::CStr| -> Result<usize> {
            let symbol = unsafe { libc::dlsym(library, name.as_ptr()) };
            if symbol.is_null() {
                return Err(Error::Unavailable);
            }
            // dlsym returns the address of the exported NSString* constant.
            let value = unsafe { *symbol.cast::<*const CFType>() };
            let text = (!value.is_null())
                .then(|| unsafe { &*value })
                .and_then(|value| value.downcast_ref::<CFString>())
                .ok_or(Error::Unavailable)?;
            if !(1..=128).contains(&text.length()) {
                return Err(Error::Unavailable);
            }
            Ok(value as usize)
        };
        Ok(Keys {
            status: key(c"SCStreamFrameInfoStatus")?,
            orientation: key(c"SCStreamFrameInfoVideoOrientation")?,
        })
    })
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetSampleAttachmentsArray(sample: Handle, create_if_needed: u8) -> Handle;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetTypeID() -> usize;
    fn CFArrayGetCount(array: Handle) -> isize;
    fn CFArrayGetValueAtIndex(array: Handle, index: isize) -> Handle;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFDictionaryGetCount(dictionary: Handle) -> isize;
    fn CFDictionaryGetValue(dictionary: Handle, key: Handle) -> Handle;
}
unsafe fn integer(raw: Handle) -> Option<i64> {
    let value = (!raw.is_null()).then(|| unsafe { &*raw.cast::<CFType>() })?;
    let number = value.downcast_ref::<CFNumber>()?;
    (!number.is_float_type()).then(|| number.as_i64()).flatten()
}
/// # Safety
/// raw is the actual live CMSampleBuffer borrowed by this SCK output callback.
/// Only checked scalar metadata escapes; Get never creates attachment records.
pub(super) unsafe fn orientation(raw: Handle) -> Result<Option<Orientation>> {
    if unsafe { native_pixel::CMSampleBufferIsValid(raw) } == 0 {
        return Err(Error::Sample);
    }
    let keys = keys()?;
    let array = unsafe { CMSampleBufferGetSampleAttachmentsArray(raw, 0) };
    if array.is_null()
        || CFGetTypeID(Some(unsafe { &*array.cast::<CFType>() })) != unsafe { CFArrayGetTypeID() }
        || unsafe { CFArrayGetCount(array) } != 1
    {
        return Err(Error::Sample);
    }
    let dictionary = unsafe { CFArrayGetValueAtIndex(array, 0) };
    if dictionary.is_null()
        || CFGetTypeID(Some(unsafe { &*dictionary.cast::<CFType>() }))
            != unsafe { CFDictionaryGetTypeID() }
        || !(1..=64).contains(&unsafe { CFDictionaryGetCount(dictionary) })
    {
        return Err(Error::Sample);
    }
    let status = unsafe { integer(CFDictionaryGetValue(dictionary, keys.status as Handle)) };
    let exif = unsafe { integer(CFDictionaryGetValue(dictionary, keys.orientation as Handle)) };
    super::super::sample::orientation(status, exif)
}
pub(super) fn copy(
    sample: &Borrowed<'_>,
    port: &Arc<Port>,
    validate: impl FnOnce() -> Result<()>,
) -> Result<()> {
    // SAFETY: sample cannot escape this SDK callback; the pixel borrow is tied
    // to it. The copy finishes and unlocks before this function returns.
    let meta = |pts, duration| Meta {
        pts,
        duration,
        received: sample.received,
        orientation: sample.orientation,
    };
    let accepted = match port.storage() {
        Storage::Nv12 => {
            let (pts, duration, pixel) =
                unsafe { native_pixel::read(sample.sample.as_ptr().cast(), sample) }?;
            port.submit_timed(meta(pts, duration), &pixel, sample.stamp, validate)?
        }
        Storage::BgraSrgb => {
            let (pts, duration, pixel) =
                unsafe { native_pixel::read_bgra(sample.sample.as_ptr().cast(), sample) }?;
            port.submit_timed_bgra(meta(pts, duration), &pixel, sample.stamp, validate)?
        }
    };
    if accepted { Ok(()) } else { Err(Error::Loss) }
}
