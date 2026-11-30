use super::*;

#[test]
fn every_binary16_value_is_classified_without_clipping() {
    for bits in 0u16..=u16::MAX {
        let magnitude = bits & 0x7fff;
        let valid = magnitude <= 0x3c00 && (bits & 0x8000 == 0 || magnitude == 0);
        assert_eq!(channel(bits).is_ok(), valid, "{bits:04x}");
        if valid {
            // Independent IEEE binary16 expansion through f32 bits.
            let exponent = (magnitude >> 10) & 31;
            let mantissa = (magnitude & 1023) as u32;
            let x = if exponent == 0 {
                mantissa as f32 * 2f32.powi(-24)
            } else {
                f32::from_bits((((exponent as u32) + 112) << 23) | (mantissa << 13))
            } as f64;
            let expected = 255.
                * if x <= 0.0031308 {
                    x * 12.92
                } else {
                    1.055 * x.powf(1. / 2.4) - 0.055
                };
            assert_eq!(channel(bits).unwrap(), expected.round() as u8, "{bits:04x}");
        }
    }
    assert_eq!(channel(0), Ok(0));
    assert_eq!(channel(0x8000), Ok(0));
    assert_eq!(channel(0x3c00), Ok(255));
    assert_eq!(channel(0x3800), Ok(188)); // linear0.5 is not sRGB128
}
#[test]
fn alpha_geometry_and_rgba_order_are_strict() {
    for alpha in 0u16..=u16::MAX {
        let input = [0, 0, 0, 0, 0, 0, alpha as u8, (alpha >> 8) as u8];
        let mut out = [0; 4];
        assert_eq!(
            row(&input, &mut out).is_ok(),
            alpha == 0x3c00,
            "alpha {alpha:04x}"
        );
    }
    let mut out = [0; 8];
    row(
        &[
            0, 0x3c, 0, 0, 0, 0x38, 0, 0x3c, 0, 0, 0, 0x3c, 0, 0, 0, 0x3c,
        ],
        &mut out,
    )
    .unwrap();
    assert_eq!(out, [188, 0, 255, 255, 0, 255, 0, 255]);
    assert_eq!(row(&[0; 7], &mut [0; 4]), Err(Error::Size));
    assert_eq!(row(&[0; 8], &mut [0; 3]), Err(Error::Size));
    // A later HDR component rejects the frame; caller publishes no partial row.
    assert_eq!(
        row(&[0, 0, 0, 0, 0, 0x40, 0, 0x3c], &mut [0; 4]),
        Err(Error::Color)
    );
}
