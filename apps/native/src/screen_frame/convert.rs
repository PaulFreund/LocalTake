//! Shared exact-geometry SDR sRGB BGRA8 -> narrow-range BT.709 NV12.
//! Converted transfer, centered 2x2 chroma, no resize, alpha discard or tone map.
//! Callers establish the source color and own publication of the whole output.
use std::sync::OnceLock;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Error {
    Geometry,
    Alpha,
}
pub(super) fn convert(w: usize, h: usize, bytes: &[u8], output: &mut [u8]) -> Result<(), Error> {
    if !(16..=3840).contains(&w.max(h))
        || !(16..=2160).contains(&w.min(h))
        || !w.is_multiple_of(2)
        || !h.is_multiple_of(2)
        || bytes.len() != w * h * 4
        || output.len() != w * h * 3 / 2
    {
        return Err(Error::Geometry);
    }
    // Validate every alpha before touching the caller's unpublished output.
    if bytes.chunks_exact(4).any(|p| p[3] != 255) {
        return Err(Error::Alpha);
    }
    let lut = transfer();
    // Equal-size row-pair views visit every source pixel/output position once.
    // Geometry proves the zipped 2x2 counts match, including portrait frames.
    let (luma, chroma) = output.split_at_mut(w * h);
    for ((source, ys), uvs) in bytes
        .chunks_exact(w * 8)
        .zip(luma.chunks_exact_mut(w * 2))
        .zip(chroma.chunks_exact_mut(w))
    {
        let (top, bottom) = source.split_at(w * 4);
        let (yt, yb) = ys.split_at_mut(w);
        for (((a, b), (ya, yb)), uv) in top
            .as_chunks::<8>()
            .0
            .iter()
            .zip(bottom.as_chunks::<8>().0)
            .zip(
                yt.as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(yb.as_chunks_mut::<2>().0),
            )
            .zip(uvs.as_chunks_mut::<2>().0)
        {
            // One conversion suffices for four equal opaque pixels. The same fourfold
            // sums retain exact centered chroma and signed rounding; no pixel is lost.
            let (sum_r, sum_b, sum_y) = if a[..4] == a[4..] && a == b {
                let (r, g, b) = (lut[a[2] as usize], lut[a[1] as usize], lut[a[0] as usize]);
                let y = 2126 * r + 7152 * g + 722 * b;
                let value = (16 + rounded(219 * y, 10000 * 65535)).clamp(16, 235) as u8;
                ya.fill(value);
                yb.fill(value);
                (4 * r, 4 * b, 4 * y)
            } else {
                let (mut sr, mut sb, mut sy) = (0i64, 0i64, 0i64);
                for (p, out) in [&a[..4], &a[4..], &b[..4], &b[4..]]
                    .into_iter()
                    .zip(ya.iter_mut().chain(yb.iter_mut()))
                {
                    let (r, g, b) = (lut[p[2] as usize], lut[p[1] as usize], lut[p[0] as usize]);
                    let y = 2126 * r + 7152 * g + 722 * b;
                    *out = (16 + rounded(219 * y, 10000 * 65535)).clamp(16, 235) as u8;
                    sr += r;
                    sb += b;
                    sy += y;
                }
                (sr, sb, sy)
            };
            uv[0] = (128 + rounded(224 * (10000 * sum_b - sum_y), 4 * 65535 * 2 * 9278))
                .clamp(16, 240) as u8;
            uv[1] = (128 + rounded(224 * (10000 * sum_r - sum_y), 4 * 65535 * 2 * 7874))
                .clamp(16, 240) as u8;
        }
    }
    Ok(())
}
fn rounded(n: i64, d: i64) -> i64 {
    if n < 0 {
        -((-n + d / 2) / d)
    } else {
        (n + d / 2) / d
    }
}
fn transfer() -> &'static [i64; 256] {
    static LUT: OnceLock<[i64; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|n| {
            let s = n as f64 / 255.;
            let linear = if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            };
            let bt709 = if linear < 0.018 {
                4.5 * linear
            } else {
                1.099 * linear.powf(0.45) - 0.099
            };
            (bt709 * 65535.).round() as i64
        })
    })
}
