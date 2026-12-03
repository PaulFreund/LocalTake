use super::*;
use crate::preview::{Nv12, thumbnail_planes};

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
    initialize().expect("The Metal compute pipeline must compile");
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
