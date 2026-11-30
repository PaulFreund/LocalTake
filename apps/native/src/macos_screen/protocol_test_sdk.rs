//! Load protocol descriptions emitted by the actual SDK, not fake delegates.
//! Some protocols are absent from a bare command-line process even after
//! dlopen(ScreenCaptureKit). A native application can load them through Cocoa.
use std::{ffi::CString, path::Path, process::Command, sync::OnceLock};

#[link(name = "System")]
unsafe extern "C" {
    fn dlopen(path: *const std::ffi::c_char, mode: std::ffi::c_int) -> *mut std::ffi::c_void;
}

pub(super) fn load() {
    static LOADED: OnceLock<usize> = OnceLock::new();
    LOADED.get_or_init(|| {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "localtake-sdk-protocols-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).unwrap();
        let library = directory.join("protocols.dylib");
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/macos-screen-picker/protocol-runtime.m");
        let output = Command::new("/usr/bin/xcrun")
            .args(["clang", "-dynamiclib", "-fobjc-arc", "-O2"])
            .arg(&source)
            .args(["-framework", "Foundation", "-o"])
            .arg(&library)
            .output()
            .expect("compile the SDK protocol metadata fixture");
        assert!(
            output.status.success(),
            "SDK protocol fixture: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let path = CString::new(library.as_os_str().as_encoded_bytes()).unwrap();
        let handle = unsafe { dlopen(path.as_ptr(), 1) };
        assert!(!handle.is_null(), "load the SDK protocol metadata fixture");
        eprintln!("SDK protocol fixture retained at {}", library.display());
        // Never unload Objective-C protocol metadata while classes refer to it.
        handle as usize
    });
}
