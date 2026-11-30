//! Narrow read-only HAL/CoreFoundation ABI. No stream, listener, permission
//! request, route or device-configuration functions are linked here.
use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Address {
    pub selector: u32,
    pub scope: u32,
    pub element: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct StreamFormat {
    pub sample_rate: f64,
    pub format: u32,
    pub flags: u32,
    pub bytes_per_packet: u32,
    pub frames_per_packet: u32,
    pub bytes_per_frame: u32,
    pub channels: u32,
    pub bits: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Range {
    pub location: isize,
    pub length: isize,
}

// Function pointers let synthetic tests exercise the actual buffer/CF ownership
// boundary on other hosts. This table is private and fixed for real queries.
pub(super) struct Api {
    pub size: unsafe extern "C" fn(u32, *const Address, u32, *const c_void, *mut u32) -> i32,
    pub data:
        unsafe extern "C" fn(u32, *const Address, u32, *const c_void, *mut u32, *mut c_void) -> i32,
    pub type_id: unsafe extern "C" fn(*const c_void) -> usize,
    pub string_type_id: unsafe extern "C" fn() -> usize,
    pub length: unsafe extern "C" fn(*const c_void) -> isize,
    pub characters: unsafe extern "C" fn(*const c_void, Range, *mut u16),
    pub release: unsafe extern "C" fn(*const c_void),
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectGetPropertyDataSize(
            object: u32,
            address: *const Address,
            qualifier_bytes: u32,
            qualifier: *const c_void,
            size: *mut u32,
        ) -> i32;
        fn AudioObjectGetPropertyData(
            object: u32,
            address: *const Address,
            qualifier_bytes: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFGetTypeID(value: *const c_void) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFStringGetLength(value: *const c_void) -> isize;
        fn CFStringGetCharacters(value: *const c_void, range: Range, buffer: *mut u16);
        fn CFRelease(value: *const c_void);
    }
    pub static API: Api = Api {
        size: AudioObjectGetPropertyDataSize,
        data: AudioObjectGetPropertyData,
        type_id: CFGetTypeID,
        string_type_id: CFStringGetTypeID,
        length: CFStringGetLength,
        characters: CFStringGetCharacters,
        release: CFRelease,
    };
}

#[cfg(target_os = "macos")]
pub(super) use native::API;
