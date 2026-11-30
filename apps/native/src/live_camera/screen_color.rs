//! Windows Screen live only: known limited BT.709 NV12 -> limited BT.709-matrix
//! NV12 with sRGB transfer. At most 3840x2160; no original, source or camera edits.
//! Re-encoding these new pixels requires the matching sRGB encoder/SPS contract.
use super::super::video_encoder::{Error, Result, Settings};
#[path = "../preview_display_lut.rs"]
mod display_lut;

pub(super) fn from_bt709(settings: Settings, input: &[u8]) -> Result<Vec<u8>> {
    // 4K at 15 fps costs more than one core serially (74 ms per picture), so
    // larger pictures convert in up to four independent row bands.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4);
    convert(settings, input, threads)
}
fn convert(settings: Settings, input: &[u8], threads: usize) -> Result<Vec<u8>> {
    if settings.width > 3840 || settings.height > 2160 || settings.frame_bytes()? != input.len() {
        return Err(Error::Input);
    }
    let (w, h) = (settings.width as usize, settings.height as usize);
    let mut output = vec![0; input.len()];
    let (luma, chroma) = output.split_at_mut(w * h);
    // Bands of an even row count; each 2x2 block lies in exactly one band.
    let threads = if h * w < 1280 * 720 { 1 } else { threads.max(1) };
    let rows = (h / 2).div_ceil(threads) * 2;
    let bands = luma.chunks_mut(rows * w).zip(chroma.chunks_mut(rows / 2 * w));
    std::thread::scope(|scope| {
        let workers: Vec<_> = bands
            .enumerate()
            .map(|(i, (l, c))| scope.spawn(move || band(input, w, h, i * rows, l, c)))
            .collect();
        workers
            .into_iter()
            .map(|t| t.join().unwrap_or(Err(Error::Input)))
            .collect::<Result<()>>()
    })?;
    Ok(output)
}
/// Rows `y0..` of the picture into this band's luma and chroma outputs.
fn band(
    input: &[u8],
    w: usize,
    h: usize,
    y0: usize,
    luma: &mut [u8],
    chroma: &mut [u8],
) -> Result<()> {
    for y in (y0..y0 + luma.len() / w).step_by(2) {
        for x in (0..w).step_by(2) {
            let at = w * h + y / 2 * w + x;
            let uv = &input[at..at + 2];
            if uv.iter().any(|v| !(16..=240).contains(v)) {
                return Err(Error::Input);
            }
            let (u, v) = (i32::from(uv[0]) - 128, i32::from(uv[1]) - 128);
            let (mut sr, mut sb, mut sy) = (0i64, 0i64, 0i64);
            for index in [
                y * w + x,
                y * w + x + 1,
                (y + 1) * w + x,
                (y + 1) * w + x + 1,
            ] {
                let code = input[index];
                if !(16..=235).contains(&code) {
                    return Err(Error::Input);
                }
                let c = 76309 * (i32::from(code) - 16);
                let codes = [c + 117489 * v, c - 13975 * u - 34925 * v, c + 138438 * u];
                let [r, g, b] = codes.map(|c| {
                    i64::from(
                        display_lut::TABLE[((c.clamp(0, 255 * 65536) + 2040) / 4080) as usize],
                    )
                });
                let value = 2126 * r + 7152 * g + 722 * b;
                luma[index - y0 * w] =
                    (16 + rounded(219 * value, 10000 * 255)).clamp(16, 235) as u8;
                sr += r;
                sb += b;
                sy += value;
            }
            let out = (y - y0) / 2 * w + x;
            chroma[out] =
                (128 + rounded(224 * (10000 * sb - sy), 4 * 255 * 2 * 9278)).clamp(16, 240) as u8;
            chroma[out + 1] =
                (128 + rounded(224 * (10000 * sr - sy), 4 * 255 * 2 * 7874)).clamp(16, 240) as u8;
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

#[cfg(test)]
#[path = "screen_color_tests.rs"]
mod tests;
