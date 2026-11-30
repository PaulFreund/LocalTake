//! Dynamic Objective-C calls only: no strong ScreenCaptureKit linkage on12.0.
#![allow(non_snake_case)]
use objc2::{
    Encode, Encoding, extern_class, extern_methods, extern_protocol,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSObject, NSObjectProtocol};
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct SCContentSharingPicker;
);
extern_class!(
    #[unsafe(super(NSObject))]
    pub(super) struct SCContentSharingPickerConfiguration;
);
extern_class!(
    #[unsafe(super(NSObject))]
    pub(crate) struct SCContentFilter;
);
extern_protocol!(
    pub(super) unsafe trait SCContentSharingPickerObserver: NSObjectProtocol {}
);
impl SCContentSharingPicker {
    extern_methods!(
        #[unsafe(method(isActive))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn isActive(&self) -> Bool;
        #[unsafe(method(setActive:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setActive(&self, active: Bool);
        #[unsafe(method(defaultConfiguration))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn defaultConfiguration(
            &self,
        ) -> Retained<SCContentSharingPickerConfiguration>;
        #[unsafe(method(setDefaultConfiguration:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setDefaultConfiguration(
            &self,
            configuration: &SCContentSharingPickerConfiguration,
        );
        #[unsafe(method(addObserver:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn addObserver(&self, observer: &AnyObject);
        #[unsafe(method(removeObserver:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn removeObserver(&self, observer: &AnyObject);
        #[unsafe(method(presentPickerUsingContentStyle:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn presentPickerUsingContentStyle(&self, style: isize);
    );
}
impl SCContentSharingPickerConfiguration {
    extern_methods!(
        #[unsafe(method(setAllowedPickerModes:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setAllowedPickerModes(&self, modes: usize);
        #[unsafe(method(allowedPickerModes))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn allowedPickerModes(&self) -> usize;
        #[unsafe(method(setAllowsChangingSelectedContent:))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn setAllowsChangingSelectedContent(&self, allowed: Bool);
        #[unsafe(method(allowsChangingSelectedContent))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn allowsChangingSelectedContent(&self) -> Bool;
    );
}
impl SCContentFilter {
    extern_methods!(
        #[unsafe(method(style))]
        #[unsafe(method_family=none)]
        pub(super) unsafe fn style(&self) -> isize;
    );
}
#[repr(C)]
pub(super) struct OSVersion {
    pub(super) major: isize,
    pub(super) minor: isize,
    pub(super) patch: isize,
}
unsafe impl Encode for OSVersion {
    const ENCODING: Encoding =
        Encoding::Struct("?", &[isize::ENCODING, isize::ENCODING, isize::ENCODING]);
}
#[link(name = "System")]
unsafe extern "C" {
    pub(super) fn dlopen(
        path: *const std::ffi::c_char,
        mode: std::ffi::c_int,
    ) -> *mut std::ffi::c_void;
}
