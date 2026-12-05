//! Read the actual queue's UID and application stream format. AudioQueue's CF
//! GetProperty outputs are +1 despite the Get name (Apple's documented rule).
//! This runs only on the source owner, never in the input callback.
use super::{Error, Result, ffi, input};
use ffi::{CURRENT_DEVICE, IS_RUNNING, Queue, Range, STREAM_DESCRIPTION, StreamFormat};
use std::{ffi::c_void, mem::size_of, ptr};

const MAX_UID: usize = 4096;
pub(super) struct Api {
    pub get: unsafe extern "C" fn(*mut Queue, u32, *mut c_void, *mut u32) -> i32,
    pub type_id: unsafe extern "C" fn(*const c_void) -> usize,
    pub string_type_id: unsafe extern "C" fn() -> usize,
    pub length: unsafe extern "C" fn(*const c_void) -> isize,
    pub characters: unsafe extern "C" fn(*const c_void, Range, *mut u16),
    pub release: unsafe extern "C" fn(*const c_void),
}

// Fixed source-owned identity, never Debug/Serialize or part of an error string.
// At most 8192 UID bytes in addition to the already retained setter CFString.
pub(super) struct Route {
    uid: Box<[u16]>,
    stream: StreamFormat,
}
impl Route {
    pub(super) fn bind(
        api: &Api,
        queue: *mut Queue,
        uid: &str,
        stream: StreamFormat,
    ) -> Result<Self> {
        if uid.is_empty() || uid.contains('\0') || uid.encode_utf16().count() > MAX_UID {
            return Err(Error::Input);
        }
        input::Layout::from_stream(stream)?;
        let route = Self {
            uid: uid.encode_utf16().collect(),
            stream,
        };
        route.check(api, queue, false)?;
        Ok(route)
    }
    pub(super) fn check(&self, api: &Api, queue: *mut Queue, running: bool) -> Result<()> {
        if queue.is_null() {
            return Err(Error::Unavailable);
        }
        self.uid(api, queue)?;
        let mut actual = StreamFormat::default();
        fixed(api, queue, STREAM_DESCRIPTION, &mut actual)?;
        if actual != self.stream {
            return Err(Error::Unavailable);
        }
        if running {
            let mut value = 0u32;
            fixed(api, queue, IS_RUNNING, &mut value)?;
            // Apple defines any nonzero UInt32 as running. Start can complete
            // before this property changes, so do not ask at the Start call.
            if value == 0 {
                return Err(Error::Unavailable);
            }
        }
        Ok(())
    }
    fn uid(&self, api: &Api, queue: *mut Queue) -> Result<()> {
        check_uid(api, queue, &self.uid)
    }
}
fn check_uid(api: &Api, queue: *mut Queue, expected: &[u16]) -> Result<()> {
    let mut value: *const c_void = ptr::null();
    let mut bytes = size_of::<*const c_void>() as u32;
    let status = unsafe {
        (api.get)(
            queue,
            CURRENT_DEVICE,
            ptr::from_mut(&mut value).cast(),
            &mut bytes,
        )
    };
    struct Owned<'a>(*const c_void, &'a Api);
    impl Drop for Owned<'_> {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { (self.1.release)(self.0) };
            }
        }
    }
    // Initialize output to null and adopt a returned CF reference before
    // status/size/type/length/equality validation, including partial errors.
    let owned = Owned(value, api);
    status_result(status)?;
    if bytes as usize != size_of::<*const c_void>() || owned.0.is_null() {
        return Err(Error::Input);
    }
    if unsafe { (api.type_id)(owned.0) != (api.string_type_id)() } {
        return Err(Error::Input);
    }
    let length = unsafe { (api.length)(owned.0) };
    if !(1..=MAX_UID as isize).contains(&length) {
        return Err(Error::Input);
    }
    if length as usize != expected.len() {
        return Err(Error::Unavailable);
    }
    let mut units = [0u16; MAX_UID];
    unsafe {
        (api.characters)(
            owned.0,
            Range {
                location: 0,
                length,
            },
            units.as_mut_ptr(),
        )
    };
    if &units[..length as usize] != expected {
        return Err(Error::Unavailable);
    }
    Ok(())
}

/// Verify the actual UID of a live AudioQueue owned by the calling thread.
#[cfg(target_os = "macos")]
pub(crate) unsafe fn verify_queue_uid(queue: *mut Queue, uid: &str) -> Result<()> {
    let expected: Vec<_> = uid.encode_utf16().take(MAX_UID + 1).collect();
    if queue.is_null() || expected.is_empty() || expected.len() > MAX_UID || expected.contains(&0) {
        return Err(Error::Input);
    }
    check_uid(&API, queue, &expected)
}
fn status_result(value: i32) -> Result<()> {
    if value == 0 {
        Ok(())
    } else {
        Err(Error::Platform("AudioQueue-Geräteprüfung", value))
    }
}
fn fixed<T>(api: &Api, queue: *mut Queue, property: u32, value: &mut T) -> Result<()> {
    // Called only with initialized, all-bit-pattern-valid ASBD/UInt32 storage.
    let mut bytes = size_of::<T>() as u32;
    status_result(unsafe { (api.get)(queue, property, ptr::from_mut(value).cast(), &mut bytes) })?;
    if bytes as usize != size_of::<T>() {
        return Err(Error::Input);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFGetTypeID(value: *const c_void) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFStringGetLength(value: *const c_void) -> isize;
        fn CFStringGetCharacters(value: *const c_void, range: Range, output: *mut u16);
        fn CFRelease(value: *const c_void);
    }
    pub static API: Api = Api {
        get: ffi::os::AudioQueueGetProperty,
        type_id: CFGetTypeID,
        string_type_id: CFStringGetTypeID,
        length: CFStringGetLength,
        characters: CFStringGetCharacters,
        release: CFRelease,
    };
}
#[cfg(target_os = "macos")]
pub(super) use native::API;

#[cfg(test)]
mod tests;
