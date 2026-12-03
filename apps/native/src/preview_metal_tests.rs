use super::*;
use crate::{
    preview::{Nv12, thumbnail_planes},
    video_encoder::macos::ffi::{
        CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
        CVPixelBufferLockBaseAddress, CVPixelBufferUnlockBaseAddress,
    },
};

const COLORS: [Color; 9] = [
    Color::Bt709Limited(Transfer::Bt709),
    Color::Bt709Limited(Transfer::Srgb),
    Color::Bt709Full(Transfer::Bt709),
    Color::Bt709Full(Transfer::Srgb),
    Color::Bt601Limited(Transfer::Bt709),
    Color::Bt601Limited(Transfer::Srgb),
    Color::Bt601Full(Transfer::Bt709),
    Color::Bt601Full(Transfer::Srgb),
    Color::Unknown,
];

fn test_picture((width, height): (u32, u32)) -> Vec<u8> {
    let length = width as usize * height as usize * 3 / 2;
    (0..length)
        .map(|n| (n * 71 + n / width as usize * 53 + n / 179) as u8)
        .collect()
}

fn assert_matches(frame: Frame, reference: Frame, color: Color, target: (u32, u32)) {
    assert_eq!(
        (frame.width, frame.height, frame.at_us, frame.monochrome),
        (
            reference.width,
            reference.height,
            reference.at_us,
            reference.monochrome
        )
    );
    assert_eq!(frame.rgb.len(), reference.rgb.len());
    if let Some(i) = frame
        .rgb
        .iter()
        .zip(&reference.rgb)
        .position(|(a, b)| a != b)
    {
        panic!(
            "Color {color:?}, target {target:?}, byte {i}: {} vs {}",
            frame.rgb[i], reference.rgb[i]
        );
    }
}

#[test]
fn packed_camera_preserves_scaling_and_display_codes() {
    initialize().expect("Both Metal compute pipelines must compile");
    for (width, height) in [(96, 70), (50, 94)] {
        let size = (width, height);
        let bytes = test_picture(size);
        let stride = width as usize;
        let (y, uv) = bytes.split_at(stride * height as usize);
        for color in COLORS {
            for target in [size, (83, 87), (65, 50), (23, 19), (141, 125), (1, 1)] {
                let expected = thumbnail_planes(
                    Nv12 {
                        size,
                        y: (y, stride),
                        uv: (uv, stride),
                    },
                    color,
                    42,
                    display_transfer(),
                    target,
                    true,
                );
                let frame = packed(size, color, 42, &bytes, target).expect("Metal camera preview");
                assert_matches(frame, expected, color, target);
            }
        }
    }
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferCreate(
        allocator: *const c_void,
        width: usize,
        height: usize,
        pixel_format: u32,
        attributes: *const CFDictionary,
        output: *mut Handle,
    ) -> i32;
}

fn surface((width, height): (usize, usize), y: &[u8], uv: &[u8]) -> Cf {
    let format = u32::from_be_bytes(*b"420v");
    let attrs = pixel_buffer_attributes(&CFNumber::new_i32(format as i32));
    let mut raw = ptr::null_mut();
    let code = unsafe {
        CVPixelBufferCreate(
            ptr::null(),
            width,
            height,
            format,
            dict_ptr(&attrs),
            &mut raw,
        )
    };
    let image = unsafe { Cf::adopt(raw) };
    assert_eq!(code, 0);
    let image = image.expect("IOSurface-backed Core Video buffer");
    assert_eq!(unsafe { CVPixelBufferLockBaseAddress(raw, 0) }, 0);
    for (plane, bytes) in [y, uv].into_iter().enumerate() {
        let stride = unsafe { CVPixelBufferGetBytesPerRowOfPlane(raw, plane) };
        let base = unsafe { CVPixelBufferGetBaseAddressOfPlane(raw, plane) }.cast::<u8>();
        assert!(stride >= width && !base.is_null());
        for (row, source) in bytes.chunks_exact(width).enumerate() {
            unsafe { ptr::copy_nonoverlapping(source.as_ptr(), base.add(row * stride), width) };
        }
    }
    assert_eq!(unsafe { CVPixelBufferUnlockBaseAddress(raw, 0) }, 0);
    image
}

#[test]
fn decoder_textures_respect_visible_crop_and_match_cpu() {
    initialize().expect("Both Metal compute pipelines must compile");
    let decoded = (96, 80);
    let visible = (82, 62);
    let bytes = test_picture(decoded);
    let stride = decoded.0 as usize;
    let (y, uv) = bytes.split_at(stride * decoded.1 as usize);
    let dimensions = (stride, decoded.1 as usize);
    let image = surface(dimensions, y, uv);
    for color in COLORS {
        for target in [visible, (1920, 1080), (61, 43), (17, 15), (1, 1)] {
            let expected = thumbnail_planes(
                Nv12 {
                    size: visible,
                    y: (y, stride),
                    uv: (uv, stride),
                },
                color,
                0,
                display_transfer(),
                target,
                false,
            );
            let frame = unsafe { pixel_buffer(&image, dimensions, visible, color, target) }
                .expect("Metal IOSurface preview");
            assert_matches(frame, expected, color, target);
        }
    }
}
