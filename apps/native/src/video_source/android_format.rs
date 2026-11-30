//! Camera2-specific routes to the existing limited-range BT.709 NV12 encoder.
//! Camera2's default JFIF matrix produces sRGB RGB (unlike generic JFIF).
use super::Settings;
use super::{Error, Result};
use std::sync::OnceLock;
pub(super) const BT709_LIMITED: i32 = 0x10c1_0000;
pub(super) const CAMERA_JFIF: i32 = 0x08c2_0000;
const Q: i64 = 65536;
const STEPS: usize = 4096;
static TRANSFER: OnceLock<Box<[u32; STEPS + 1]>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    Direct,
    CameraJfifSrgb,
}

pub(super) fn coordinates(sensor_orientation: i32, untransformed: bool) -> Result<()> {
    if !matches!(sensor_orientation, 0 | 90 | 180 | 270) || !untransformed {
        return Err(Error::Input);
    }
    Ok(())
}

/// Requested output stays fixed. A quarter turn requires the exact swapped
/// camera stream, never a resize/crop or a changed encoder configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Orientation {
    pub(super) angle: i32,
    pub(super) bytes: usize,
}
pub(super) fn orientation(
    settings: Settings,
    angle: i32,
    raw_width: i32,
    raw_height: i32,
    untransformed: bool,
    fixed: bool,
) -> Result<Orientation> {
    coordinates(angle, untransformed)?;
    if !fixed
        || !(16..=3840).contains(&raw_width)
        || !(16..=2160).contains(&raw_height)
        || raw_width % 2 != 0
        || raw_height % 2 != 0
    {
        return Err(Error::Input);
    }
    let expected = if angle == 90 || angle == 270 {
        (settings.height, settings.width)
    } else {
        (settings.width, settings.height)
    };
    if expected != (raw_width as u32, raw_height as u32) {
        return Err(Error::Input);
    }
    Ok(Orientation {
        angle,
        bytes: settings.frame_bytes().map_err(|_| Error::Input)?,
    })
}
pub(super) fn route(data_space: i32, default_camera_srgb: bool) -> Result<Route> {
    match data_space {
        BT709_LIMITED => Ok(Route::Direct),
        CAMERA_JFIF if default_camera_srgb => Ok(Route::CameraJfifSrgb),
        _ => Err(Error::Input),
    }
}

/// Initialize before Prepared/Start, never during a borrowed image or first frame.
pub(super) fn prepare() {
    TRANSFER.get_or_init(|| {
        let mut table = Box::new([0; STEPS + 1]);
        for (i, value) in table.iter_mut().enumerate() {
            let srgb = i as f64 / STEPS as f64;
            let linear = if srgb <= 0.04045 {
                srgb / 12.92
            } else {
                ((srgb + 0.055) / 1.055).powf(2.4)
            };
            let bt709 = if linear < 0.018 {
                4.5 * linear
            } else {
                1.099 * linear.powf(0.45) - 0.099
            };
            *value = (bt709 * Q as f64).round() as u32;
        }
        table
    });
}
pub(super) fn transfer() -> Result<&'static [u32; STEPS + 1]> {
    TRANSFER
        .get()
        .map(|table| table.as_ref())
        .ok_or(Error::Input)
}

// RGB code values in Q16, clamped to the camera's SDR sRGB gamut. The LUT
// changes the transfer curve; changing the YUV matrix alone would be wrong.
#[cfg(any(test, feature = "android-camera2-source-probe"))]
fn channel(table: &[u32; STEPS + 1], code: i32) -> i64 {
    // (255*65536)/4096 == 4080, nearest sample, inclusive white endpoint.
    i64::from(table[((code.clamp(0, 255 * 65536) + 2040) / 4080) as usize])
}
#[cfg(any(test, feature = "android-camera2-source-probe"))]
fn pixel(table: &[u32; STEPS + 1], y: u8, cb: i32, cr: i32) -> (u8, i64, i64) {
    let base = i32::from(y) * 65536;
    // Full-range JFIF inverse matrix, Kr=.299, Kb=.114. RGB primaries are
    // Camera2's documented sRGB/BT709 primaries, not generic BT601 primaries.
    let r = channel(table, base + 91881 * cr);
    let g = channel(table, base - 22553 * cb - 46802 * cr);
    let b = channel(table, base + 116130 * cb);
    let luma = (13933 * r + 46871 * g + 4732 * b + Q / 2) / Q;
    let y = 16 + (219 * luma + Q / 2) / Q;
    // Chroma remains signed Q32 until the 2x2 box average is rounded once.
    (y as u8, (b - luma) * 35318, (r - luma) * 41615)
}
#[cfg(any(test, feature = "android-camera2-source-probe"))]
fn chroma(sum: i64) -> u8 {
    let value = sum * 224;
    let denominator = 4 * Q * Q;
    let rounded = if value < 0 {
        -((-value + denominator / 2) / denominator)
    } else {
        (value + denominator / 2) / denominator
    };
    (128 + rounded).clamp(16, 240) as u8
}
#[cfg(any(test, feature = "android-camera2-source-probe"))]
impl Route {
    /// Operate only on owned tightly packed NV12, after the Java lease release.
    /// Same dimensions, FPS and bitrate; one in-place 2x2 transform, no RGB image.
    pub(super) fn apply(self, settings: Settings, bytes: &mut [u8]) -> Result<()> {
        if bytes.len() != settings.frame_bytes().map_err(|_| Error::Input)? {
            return Err(Error::Input);
        }
        if self == Self::Direct {
            return Ok(());
        }
        let table = TRANSFER.get().ok_or(Error::Input)?;
        let width = settings.width as usize;
        let height = settings.height as usize;
        let (ys, uvs) = bytes.split_at_mut(width * height);
        for row in 0..height / 2 {
            for col in 0..width / 2 {
                let uv = row * width + col * 2;
                let cb = i32::from(uvs[uv]) - 128;
                let cr = i32::from(uvs[uv + 1]) - 128;
                let top = row * 2 * width + col * 2;
                let mut sum_cb = 0;
                let mut sum_cr = 0;
                // Reconstruct the existing shared 4:2:0 chroma on its 2x2 block,
                // then average transformed chroma back to that same footprint.
                for index in [top, top + 1, top + width, top + width + 1] {
                    let (y, cb, cr) = pixel(table, ys[index], cb, cr);
                    ys[index] = y;
                    sum_cb += cb;
                    sum_cr += cr;
                }
                uvs[uv] = chroma(sum_cb);
                uvs[uv + 1] = chroma(sum_cr);
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_hdr_and_unconfirmed_jfif_are_not_relabelled() {
        assert_eq!(route(BT709_LIMITED, false), Ok(Route::Direct));
        assert_eq!(route(CAMERA_JFIF, true), Ok(Route::CameraJfifSrgb));
        assert_eq!(route(CAMERA_JFIF, false), Err(Error::Input));
        for value in [
            0,
            -1,
            0x10c2_0000,
            0x10c3_0000,
            0x0841_0000,
            0x0881_0000, // RGB dataspace is not a YUV matrix declaration.
            0x11c6_0000,
            BT709_LIMITED | 0x0800_0000,
            CAMERA_JFIF | 1,
        ] {
            assert_eq!(route(value, true), Err(Error::Input));
        }
    }
    #[test]
    fn only_explicit_quarter_turns_of_unmirrored_raw_coordinates_are_admitted() {
        for angle in [0, 90, 180, 270] {
            assert_eq!(coordinates(angle, true), Ok(()));
        }
        for angle in [-1, 1, 45, 89, 360] {
            assert_eq!(coordinates(angle, true), Err(Error::Input));
        }
        assert_eq!(coordinates(0, false), Err(Error::Input));
    }

    #[test]
    fn orientation_requires_exact_raw_and_final_dimensions_before_prepared() {
        let mut s = settings();
        s.width = 1280;
        s.height = 720;
        for angle in [0, 90, 180, 270] {
            let (w, h) = if angle % 180 == 0 {
                (1280, 720)
            } else {
                (720, 1280)
            };
            assert_eq!(
                orientation(s, angle, w, h, true, true),
                Ok(Orientation {
                    angle,
                    bytes: 1382400
                })
            );
            assert_eq!(orientation(s, angle, w, h, false, true), Err(Error::Input));
            assert_eq!(orientation(s, angle, w, h, true, false), Err(Error::Input));
            assert_eq!(orientation(s, angle, h, w, true, true), Err(Error::Input));
            assert_eq!(
                orientation(s, angle, w - 2, h, true, true),
                Err(Error::Input)
            );
        }
        assert_eq!(orientation(s, 90, 720, 1279, true, true), Err(Error::Input));
        s.width = 3840;
        s.height = 2160;
        assert_eq!(
            orientation(s, 90, 2160, 3840, true, true),
            Err(Error::Input)
        );
        assert_eq!(
            orientation(s, 0, 3840, 2160, true, true).unwrap().bytes,
            12441600
        );
    }

    fn settings() -> Settings {
        Settings {
            width: 16,
            height: 16,
            rate_num: 30,
            rate_den: 1,
            bitrate: 2_000_000,
        }
    }
    fn reference(y: u8, u: u8, v: u8) -> [f64; 3] {
        let y = f64::from(y) / 255.;
        let u = (f64::from(u) - 128.) / 255.;
        let v = (f64::from(v) - 128.) / 255.;
        let rgb = [
            y + 1.402 * v,
            y - (0.114 * 1.772 / 0.587) * u - (0.299 * 1.402 / 0.587) * v,
            y + 1.772 * u,
        ];
        let rgb = rgb.map(|s| {
            let s = s.clamp(0., 1.);
            let l = if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            };
            if l < 0.018 {
                4.5 * l
            } else {
                1.099 * l.powf(0.45) - 0.099
            }
        });
        let y = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
        [
            16. + 219. * y,
            128. + 224. * (rgb[2] - y) / 1.8556,
            128. + 224. * (rgb[0] - y) / 1.5748,
        ]
    }
    #[test]
    fn neutral_ramp_uses_transfer_curve_and_full_to_limited_range() {
        prepare();
        let table = TRANSFER.get().unwrap();
        let mut prior = 0;
        for y in 0..=255 {
            let (out, u, v) = pixel(table, y, 0, 0);
            assert!(out >= prior);
            assert_eq!(chroma(u * 4), 128);
            assert_eq!(chroma(v * 4), 128);
            assert!((f64::from(out) - reference(y, 128, 128)[0]).abs() <= 0.6);
            prior = out;
        }
        assert_eq!(pixel(table, 0, 0, 0).0, 16);
        assert_eq!(pixel(table, 255, 0, 0).0, 235);
        // A range-only remap of middle gray would yield126, not the correct115.
        assert_eq!(pixel(table, 128, 0, 0).0, 115);
    }
    #[test]
    fn saturated_and_out_of_gamut_values_match_float_reference() {
        prepare();
        let table = TRANSFER.get().unwrap();
        let values = [
            0, 1, 8, 16, 32, 48, 64, 80, 96, 112, 128, 144, 160, 176, 192, 208, 224, 240, 254, 255,
        ];
        for y in values {
            for u in values {
                for v in values {
                    let (a, b, c) = pixel(table, y, i32::from(u) - 128, i32::from(v) - 128);
                    let actual = [a, chroma(4 * b), chroma(4 * c)];
                    let expected = reference(y, u, v);
                    for i in 0..3 {
                        assert!(
                            (f64::from(actual[i]) - expected[i]).abs() <= 0.65,
                            "{y},{u},{v} channel{i}: {actual:?} {expected:?}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn owned_nv12_preserves_layout_and_averages_all_four_luma_values() {
        prepare();
        let s = settings();
        let mut bytes = vec![0; s.frame_bytes().unwrap()];
        for row in 0..16 {
            for col in 0..16 {
                bytes[row * 16 + col] = [0, 64, 128, 255][(row % 2) * 2 + col % 2];
            }
        }
        for uv in bytes[256..].chunks_exact_mut(2) {
            uv.copy_from_slice(&[96, 160]);
        }
        let original = bytes.clone();
        let ptr = bytes.as_ptr();
        Route::CameraJfifSrgb.apply(s, &mut bytes).unwrap();
        assert_eq!(bytes.as_ptr(), ptr);
        let refs = [0, 64, 128, 255].map(|y| reference(y, 96, 160));
        for row in 0..16 {
            for col in 0..16 {
                assert!(
                    (f64::from(bytes[row * 16 + col]) - refs[(row % 2) * 2 + col % 2][0]).abs()
                        <= 0.65
                );
            }
        }
        for uv in bytes[256..].chunks_exact(2) {
            for i in 0..2 {
                let mean = refs.iter().map(|p| p[i + 1]).sum::<f64>() / 4.;
                assert!((f64::from(uv[i]) - mean).abs() <= 0.65);
            }
        }
        let mut direct = original.clone();
        Route::Direct.apply(s, &mut direct).unwrap();
        assert_eq!(direct, original);
        let mut truncated = original[..383].to_vec();
        let before = truncated.clone();
        assert_eq!(
            Route::CameraJfifSrgb.apply(s, &mut truncated),
            Err(Error::Input)
        );
        assert_eq!(truncated, before);
        let invalid = Settings { width: 17, ..s };
        let mut untouched = original.clone();
        assert_eq!(
            Route::CameraJfifSrgb.apply(invalid, &mut untouched),
            Err(Error::Input)
        );
        assert_eq!(untouched, original);
    }
}
