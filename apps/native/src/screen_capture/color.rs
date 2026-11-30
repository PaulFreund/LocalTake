//! WGC FP16 is linear scRGB (D65/709). Admit only the normalized opaque
//! subset into the explicit 8-bit SDR original contract. Never tone-map/clamp.
use super::{Error, Result};
use std::sync::OnceLock;

fn channel(bits: u16) -> Result<u8> {
    // Signed zero is still black. Reject negative, extended range, NaN/Inf.
    let magnitude = bits & 0x7fff;
    if magnitude > 0x3c00 || bits & 0x8000 != 0 && magnitude != 0 {
        return Err(Error::Color);
    }
    static LUT: OnceLock<[u8; 0x3c01]> = OnceLock::new();
    let lut = LUT.get_or_init(|| {
        std::array::from_fn(|n| {
            let exponent = (n >> 10) & 31;
            let mantissa = n & 1023;
            let linear = if exponent == 0 {
                mantissa as f64 / 16_777_216.
            } else {
                (1. + mantissa as f64 / 1024.) * 2f64.powi(exponent as i32 - 15)
            };
            let srgb = if linear <= 0.0031308 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1. / 2.4) - 0.055
            };
            (srgb * 255.).round() as u8
        })
    });
    Ok(lut[magnitude as usize])
}

/// Whole-frame validation precedes publication; a failed row is discarded with
/// the entire private output by the caller. Input is tightly addressed RGBA16F.
pub(super) fn row(input: &[u8], output: &mut [u8]) -> Result<()> {
    if input.len() % 8 != 0 || input.len() / 2 != output.len() {
        return Err(Error::Size);
    }
    for (source, target) in input.chunks_exact(8).zip(output.chunks_exact_mut(4)) {
        let read = |at| u16::from_le_bytes([source[at], source[at + 1]]);
        if read(6) != 0x3c00 {
            return Err(Error::Alpha);
        }
        let (r, g, b) = (channel(read(0))?, channel(read(2))?, channel(read(4))?);
        target.copy_from_slice(&[b, g, r, 255]);
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/windows-screen-color/color_tests.rs"]
mod tests;
