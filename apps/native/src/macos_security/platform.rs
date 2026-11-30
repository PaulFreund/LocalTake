use super::{Entitlement, Runtime};
use objc2_core_foundation::{
    CFAllocator, CFBoolean, CFDictionary, CFError, CFNumber, CFRetained, CFString, CFType,
};
use std::ptr::{self, NonNull};

// Public Security entry points. Opaque SecTask/SecCode references are represented
// as CFType only for their documented +1 reference ownership, never downcast.
#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecTaskCreateFromSelf(allocator: *const CFAllocator) -> *const CFType;
    fn SecTaskCopyValueForEntitlement(
        task: *const CFType,
        entitlement: *const CFString,
        error: *mut *const CFError,
    ) -> *const CFType;
    fn SecCodeCopySelf(flags: u32, code: *mut *const CFType) -> i32;
    fn SecCodeCheckValidity(code: *const CFType, flags: u32, requirement: *const CFType) -> i32;
    fn SecCodeCopySigningInformation(
        code: *const CFType,
        flags: u32,
        information: *mut *const CFType,
    ) -> i32;
    static kSecCodeInfoFlags: &'static CFString;
}

pub(crate) fn entitlement(name: &str) -> Entitlement {
    let task = unsafe { SecTaskCreateFromSelf(ptr::null()) };
    let Some(task) = NonNull::new(task.cast_mut()) else {
        return Entitlement::Unknown;
    };
    let task = unsafe { CFRetained::from_raw(task) };
    let key = CFString::from_str(name);
    let mut error = ptr::null();
    let value = unsafe { SecTaskCopyValueForEntitlement(&*task, &*key, &mut error) };
    // Adopt both outputs even if an API returns a value and an error together.
    let value = NonNull::new(value.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) });
    let error = NonNull::new(error.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) });
    if error.is_some() {
        return Entitlement::Unknown;
    }
    match value {
        None => Entitlement::Absent,
        Some(value) => value
            .downcast_ref::<CFBoolean>()
            .map(|value| Entitlement::Boolean(value.as_bool()))
            .unwrap_or(Entitlement::Unknown),
    }
}

pub(crate) fn runtime() -> Runtime {
    let mut code = ptr::null();
    let status = unsafe { SecCodeCopySelf(0, &mut code) };
    let code = NonNull::new(code.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) });
    let Some(code) = code.filter(|_| status == 0) else {
        return Runtime::Unknown;
    };
    // Only inspect signature facts after dynamic validity establishes identity.
    // Unsigned, invalid or unavailable signing information is Unknown, never an
    // inferred plain runtime. There is no codesign or trust-policy mutation.
    if unsafe { SecCodeCheckValidity(&*code, 0, ptr::null()) } != 0 {
        return Runtime::Unknown;
    }
    let mut information = ptr::null();
    let status = unsafe { SecCodeCopySigningInformation(&*code, 0, &mut information) };
    let information =
        NonNull::new(information.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) });
    let Some(information) = information.filter(|_| status == 0) else {
        return Runtime::Unknown;
    };
    let Some(dictionary) = information.downcast_ref::<CFDictionary>() else {
        return Runtime::Unknown;
    };
    // SAFETY: SecCodeCopySigningInformation returns CFString keys and CFType
    // values. Keep the value type erased until the CFNumber check below.
    let dictionary = unsafe { dictionary.cast_unchecked::<CFString, CFType>() };
    // CFDictionary::get retains this one borrowed dictionary value. Its RAII
    // owner is separate from the +1 signing dictionary and opaque code owner.
    let value = dictionary.get(unsafe { kSecCodeInfoFlags }.as_ref());
    let flags = value
        .as_ref()
        .and_then(|value| value.downcast_ref::<CFNumber>())
        .filter(|value| !value.is_float_type())
        .and_then(CFNumber::as_i64);
    Runtime::from_signature_flags(flags)
}
