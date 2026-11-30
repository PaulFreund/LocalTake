use super::*;
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 15,
        rate_den: 1,
        bitrate: 750_000,
    }
}
fn frame(ys: [u8; 4], uv: [u8; 2]) -> Vec<u8> {
    let mut bytes = vec![0; 384];
    for y in 0..16 {
        for x in 0..16 {
            bytes[y * 16 + x] = ys[(y % 2) * 2 + x % 2];
        }
    }
    for cell in bytes[256..].chunks_exact_mut(2) {
        cell.copy_from_slice(&uv);
    }
    bytes
}
// Independent normalized floating-point equations, with no product LUT,
// integer matrix constants, source converter or output encoder involved.
fn reference(ys: [u8; 4], uv: [u8; 2]) -> ([f64; 4], [f64; 2]) {
    let [cb, cr] = uv.map(|n| (f64::from(n) - 128.) / 224.);
    let rgb = ys.map(|n| {
        let y = (f64::from(n) - 16.) / 219.;
        let (r, b) = (y + 2. * (1. - 0.2126) * cr, y + 2. * (1. - 0.0722) * cb);
        let g = (y - 0.2126 * r - 0.0722 * b) / 0.7152;
        [r, g, b].map(|v| {
            let v = v.clamp(0., 1.);
            let linear = if v < 0.081 {
                v / 4.5
            } else {
                ((v + 0.099) / 1.099).powf(1. / 0.45)
            };
            let s = if linear <= 0.0031308 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1. / 2.4) - 0.055
            };
            // The live boundary intentionally uses 8-bit display RGB before
            // centered chroma, just like its existing native thumbnail target.
            (s * 255.).round() / 255.
        })
    });
    let luma = rgb.map(|[r, g, b]| 0.2126 * r + 0.7152 * g + 0.0722 * b);
    let cb = (0..4)
        .map(|i| (rgb[i][2] - luma[i]) / (2. * (1. - 0.0722)))
        .sum::<f64>()
        / 4.;
    let cr = (0..4)
        .map(|i| (rgb[i][0] - luma[i]) / (2. * (1. - 0.2126)))
        .sum::<f64>()
        / 4.;
    (
        luma.map(|v| 16. + 219. * v),
        [128. + 224. * cb, 128. + 224. * cr],
    )
}
#[test]
fn neutral_reference_is_reencoded_and_original_is_byte_exact() {
    let input = frame([115; 4], [128; 2]);
    let before = input.clone();
    let output = from_bt709(settings(), &input).unwrap();
    assert!(output[..256].iter().all(|v| *v == 126));
    assert!(output[256..].iter().all(|v| *v == 128));
    assert_eq!(input, before);
}
#[test]
fn mixed_chroma_and_generated_codes_match_independent_equations() {
    let mut seed = 155u32;
    for _ in 0..1024 {
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed >> 16
        };
        let ys = std::array::from_fn(|_| 16 + (next() % 220) as u8);
        let uv = std::array::from_fn(|_| 16 + (next() % 225) as u8);
        let input = frame(ys, uv);
        let output = from_bt709(settings(), &input).unwrap();
        let (luma, chroma) = reference(ys, uv);
        for (index, expected) in [0, 1, 16, 17].into_iter().zip(luma) {
            assert!(
                (f64::from(output[index]) - expected.round()).abs() <= 1.,
                "{ys:?} {uv:?}"
            );
        }
        for i in 0..2 {
            assert!(
                (f64::from(output[256 + i]) - chroma[i].round()).abs() <= 1.,
                "{ys:?} {uv:?}"
            );
        }
        assert_eq!(input, frame(ys, uv));
    }
}
#[test]
fn full_resolution_malformed_and_non_narrow_input_is_refused() {
    let input = frame([115; 4], [128; 2]);
    let mut large = settings();
    large.width = 1280;
    assert!(from_bt709(large, &input).is_err());
    assert!(from_bt709(settings(), &input[..383]).is_err());
    for (ys, uv) in [
        ([15; 4], [128; 2]),
        ([236; 4], [128; 2]),
        ([115; 4], [15, 128]),
        ([115; 4], [128, 241]),
    ] {
        assert!(from_bt709(settings(), &frame(ys, uv)).is_err());
    }
}

/// Cost per live screen picture by step (run with optimisation:
/// `--config profile.dev.package.localtake-native.opt-level=3 -- --ignored`).
#[test]
#[ignore]
fn conversion_cost_per_screen_step() {
    for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440), (3840, 2160)] {
        let s = Settings {
            width: w,
            height: h,
            rate_num: 15,
            rate_den: 1,
            bitrate: 8_000_000,
        };
        let mut input = vec![128u8; s.frame_bytes().unwrap()];
        for (i, b) in input[..(w * h) as usize].iter_mut().enumerate() {
            *b = 16 + (i % 219) as u8;
        }
        let start = std::time::Instant::now();
        for _ in 0..10 {
            std::hint::black_box(from_bt709(s, &input).unwrap());
        }
        let per = start.elapsed() / 10;
        println!(
            "screen-color {w}x{h}: {:.1} ms per picture, {:.0} % of one core at 15 fps",
            per.as_secs_f64() * 1000.0,
            per.as_secs_f64() * 15.0 * 100.0
        );
    }
}
/// The parallel row bands produce exactly the serial result, including odd
/// band splits, and still refuse out-of-range codes in any band.
#[test]
fn parallel_bands_match_the_serial_conversion_byte_for_byte() {
    let s = Settings {
        width: 1920,
        height: 1080,
        rate_num: 15,
        rate_den: 1,
        bitrate: 8_000_000,
    };
    let mut seed = 218u32;
    let mut input = vec![0u8; s.frame_bytes().unwrap()];
    let luma = (s.width * s.height) as usize;
    for (i, b) in input.iter_mut().enumerate() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *b = if i < luma { 16 + (seed >> 24) as u8 % 220 } else { 16 + (seed >> 24) as u8 % 225 };
    }
    let serial = convert(s, &input, 1).unwrap();
    for threads in [2, 3, 4, 7] {
        assert!(convert(s, &input, threads).unwrap() == serial, "{threads} bands");
    }
    input[luma - 1] = 250;
    assert!(convert(s, &input, 4).is_err());
}