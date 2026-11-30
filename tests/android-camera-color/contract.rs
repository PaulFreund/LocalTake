//! Test-only host bridge. Uses the production Rust reference and C header;
//! stand-in Settings supplies only the pure kernel's shape, not Source acceptance.
use std::{ffi::c_void, path::Path};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Error {
    Input,
}
type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy)]
struct Settings {
    width: u32,
    height: u32,
    rate_num: u32,
    rate_den: u32,
    bitrate: u32,
}
impl Settings {
    fn frame_bytes(self) -> Result<usize> {
        if !(16..=3840).contains(&self.width)
            || !(16..=2160).contains(&self.height)
            || self.width % 2 != 0
            || self.height % 2 != 0
            || self.rate_num == 0
            || !(1..=1001).contains(&self.rate_den)
            || self.rate_num < self.rate_den
            || u64::from(self.rate_num) > 60 * u64::from(self.rate_den)
            || !(100_000..=100_000_000).contains(&self.bitrate)
        {
            return Err(Error::Input);
        }
        Ok(self.width as usize * self.height as usize * 3 / 2)
    }
}
#[path = "../../apps/native/src/video_source/android_format.rs"]
mod format;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}
type Kernel = unsafe extern "C" fn(*mut u8, usize, u32, u32, *const u32, usize) -> i32;
type Index = unsafe extern "C" fn(i32) -> u32;
fn main() {
    let arg = std::env::args().nth(1).unwrap();
    let file = Path::new(&arg).canonicalize().unwrap();
    let name = file
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let library = unsafe { LoadLibraryW(name.as_ptr()) };
    assert!(!library.is_null());
    let address = unsafe { GetProcAddress(library, b"color_contract\0".as_ptr()) };
    assert!(!address.is_null());
    let kernel: Kernel = unsafe { std::mem::transmute(address) };
    let address = unsafe { GetProcAddress(library, b"color_shift_contract\0".as_ptr()) };
    assert!(!address.is_null());
    let shift_kernel: Kernel = unsafe { std::mem::transmute(address) };
    let address = unsafe { GetProcAddress(library, b"color_index_contract\0".as_ptr()) };
    assert!(!address.is_null());
    let index: Index = unsafe { std::mem::transmute(address) };
    for code in 0..=255 * 65536 {
        assert_eq!(
            unsafe { index(code) },
            ((code + 2040) / 4080) as u32,
            "index{code}"
        );
    }
    for code in [
        i32::MIN,
        -65536,
        -1,
        0,
        255 * 65536,
        255 * 65536 + 1,
        i32::MAX,
    ] {
        let expected = (i64::from(code).clamp(0, 255 * 65536) + 2040) / 4080;
        assert_eq!(unsafe { index(code) }, expected as u32, "clamp{code}");
    }
    format::prepare();
    let table = format::transfer().unwrap();
    let s = Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    };
    let call = |bytes: &mut [u8], settings: Settings, lookup: &[u32]| unsafe {
        let mut shifted = bytes.to_vec();
        let result = kernel(
            bytes.as_mut_ptr(),
            bytes.len(),
            settings.width,
            settings.height,
            lookup.as_ptr(),
            lookup.len(),
        );
        let shift_result = shift_kernel(
            shifted.as_mut_ptr(),
            shifted.len(),
            settings.width,
            settings.height,
            lookup.as_ptr(),
            lookup.len(),
        );
        assert_eq!(result, shift_result);
        assert_eq!(&*bytes, shifted.as_slice());
        result
    };
    let mut compared = 0usize;
    let values = [
        0, 1, 8, 16, 32, 48, 64, 80, 96, 112, 128, 144, 160, 176, 192, 208, 224, 240, 254, 255,
    ];
    for y in values {
        for u in values {
            for v in values {
                let mut input = vec![y; 384];
                for uv in input[256..].chunks_exact_mut(2) {
                    uv.copy_from_slice(&[u, v]);
                }
                let mut expected = input.clone();
                format::Route::CameraJfifSrgb
                    .apply(s, &mut expected)
                    .unwrap();
                assert_eq!(call(&mut input, s, table), 1);
                assert_eq!(input, expected, "tuple{y},{u},{v}");
                compared += input.len();
            }
        }
    }
    let mut seed = 0x12345678u32;
    for case in 0..128 {
        let settings = Settings {
            width: [16, 18, 32, 64][case % 4],
            height: [16, 24, 32, 48][case / 4 % 4],
            ..s
        };
        let mut input = vec![0; settings.frame_bytes().unwrap()];
        for byte in &mut input {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *byte = (seed >> 24) as u8;
        }
        let mut expected = input.clone();
        format::Route::CameraJfifSrgb
            .apply(settings, &mut expected)
            .unwrap();
        assert_eq!(call(&mut input, settings, table), 1);
        assert_eq!(input, expected, "layout{case}");
        compared += input.len();
    }
    let mut bytes = vec![123; 384];
    let before = bytes.clone();
    assert_eq!(call(&mut bytes[..383], s, table), 0);
    assert_eq!(bytes, before);
    assert_eq!(call(&mut bytes, Settings { width: 17, ..s }, table), 0);
    assert_eq!(bytes, before);
    assert_eq!(call(&mut bytes, s, &table[..4096]), 0);
    assert_eq!(bytes, before);
    let mut bad = table.to_vec();
    bad[4096] = 65535;
    assert_eq!(call(&mut bytes, s, &bad), 0);
    assert_eq!(bytes, before);
    bad = table.to_vec();
    bad[20] = 70000;
    assert_eq!(call(&mut bytes, s, &bad), 0);
    assert_eq!(bytes, before);
    bad = table.to_vec();
    bad[200] = bad[199] - 1;
    assert_eq!(call(&mut bytes, s, &bad), 0);
    assert_eq!(bytes, before);
    let mut alias = table.to_vec();
    let alias_before = alias.clone();
    let ptr = alias.as_mut_ptr();
    assert_eq!(unsafe { kernel(ptr as *mut u8, 384, 16, 16, ptr, 4097) }, 0);
    assert_eq!(alias, alias_before);
    let unaligned = vec![0u8; 16389];
    assert_eq!(
        unsafe {
            kernel(
                bytes.as_mut_ptr(),
                384,
                16,
                16,
                unaligned.as_ptr().add(1) as *const u32,
                4097,
            )
        },
        0
    );
    assert_eq!(bytes, before);
    assert_eq!(
        unsafe {
            kernel(
                (usize::MAX - 127) as *mut u8,
                384,
                16,
                16,
                table.as_ptr(),
                4097,
            )
        },
        0
    );
    assert_eq!(
        unsafe {
            kernel(
                bytes.as_mut_ptr(),
                384,
                16,
                16,
                (usize::MAX - 3) as *const u32,
                4097,
            )
        },
        0
    );
    assert_eq!(bytes, before);
    assert_eq!(
        unsafe { kernel(std::ptr::null_mut(), 384, 16, 16, table.as_ptr(), 4097) },
        0
    );
    assert_eq!(
        unsafe { kernel(bytes.as_mut_ptr(), 384, 16, 16, std::ptr::null(), 4097) },
        0
    );
    assert_eq!(bytes, before);
    assert_ne!(unsafe { FreeLibrary(library) }, 0);
    println!(
        "{{\"candidateIndexCodesCompared\":16711681,\"indexClampCases\":7,\"allCandidateIndexesExact\":true,\"uniformTuples\":8000,\"randomLayouts\":128,\"bytesComparedPerKernel\":{compared},\"totalBytesCompared\":{},\"productionAndCandidateOutputsExact\":true,\"productionRejectionCases\":12,\"allByteIdentical\":true,\"rejectionsBeforeMutation\":true}}",
        compared * 2
    );
}
