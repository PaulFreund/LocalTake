use super::super::super::video_source::Color;
use super::{Result, port};
/// The pictures are read as raw YUV planes, so the stream's own explicit VUI
/// facts (SPS) describe them; MediaCodec's output keys are only used when the
/// SPS states nothing. Codec2 fills unspecified aspects with defaults (e.g.
/// standard 4 = BT.601 for a BT.709 stream), and browsers signal sRGB transfer
/// (VUI 13), which has no MediaCodec key: their pictures were shown in black
/// and white (TASK-0260, 27.11.).
pub(super) fn color(standard: i32, range: i32, transfer: i32, sps: Color) -> Color {
    use super::super::super::video_source::Transfer;
    if sps != Color::Unknown {
        return sps;
    }
    // Without SPS facts, MediaCodec's matrix and range decide (the codec's own
    // interpretation, also used by Android's renderer). Like the Windows and
    // macOS receivers (B49/m24), absent keys mean the common case: BT.709
    // matrix, video range, SDR. Only explicit HDR transfers or BT.2020 stay
    // black and white (Paul, 02.12.: the browser stream was black and white).
    let sdr = Transfer::Bt709;
    if !matches!(transfer, 0 | 3) {
        return Color::Unknown;
    }
    match (standard, range) {
        (0 | 1, 1) => Color::Bt709Full(sdr),
        (0 | 1, 0 | 2) => Color::Bt709Limited(sdr),
        (2 | 4, 1) => Color::Bt601Full(sdr),
        (2 | 4, 0 | 2) => Color::Bt601Limited(sdr),
        _ => Color::Unknown,
    }
}
pub(super) struct Plane<'a> {
    pub bytes: &'a [u8],
    pub row: usize,
    pub pixel: usize,
}
pub(super) fn frame(
    visible: (u32, u32),
    storage: (usize, usize),
    crop: (usize, usize),
    planes: [Plane<'_>; 3],
    color: Color,
) -> Result<port::Frame> {
    let (w, h) = (visible.0 as usize, visible.1 as usize);
    let (sw, sh) = storage;
    let (left, top) = crop;
    if w < 48
        || h < 48
        || sw > port::MAX_WIDTH as usize
        || sh > port::MAX_HEIGHT as usize
        || sw % 2 != 0
        || sh % 2 != 0
        || w % 2 != 0
        || h % 2 != 0
        || left % 2 != 0
        || top % 2 != 0
        || left.checked_add(w).is_none_or(|n| n > sw)
        || top.checked_add(h).is_none_or(|n| n > sh)
    {
        return Err("Android-Dekoderbild oder Ausschnitt ungültig.");
    }
    for (i, p) in planes.iter().enumerate() {
        let scale = if i == 0 { 1 } else { 2 };
        let (width, height) = (w / scale, h / scale);
        let (x, y) = (left / scale, top / scale);
        if p.pixel == 0
            || p.pixel > 2
            || (i == 0 && p.pixel != 1)
            || p.row > 4096
            // One 4K plane with stride padding (live up to 3840x2160).
            || p.bytes.len() > 16 * 1024 * 1024
        {
            return Err("Android-Dekoderplane überschreitet das Budget.");
        }
        let row_bytes = (sw / scale - 1)
            .checked_mul(p.pixel)
            .and_then(|n| n.checked_add(1))
            .ok_or("Android-Zeilenüberlauf.")?;
        let end = (y + height - 1)
            .checked_mul(p.row)
            .and_then(|n| {
                (x + width - 1)
                    .checked_mul(p.pixel)
                    .and_then(|k| n.checked_add(k))
            })
            .and_then(|n| n.checked_add(1));
        if p.row < row_bytes || end.is_none_or(|n| n > p.bytes.len()) {
            return Err("Android-Dekoderplanengrenze nicht bestätigt.");
        }
    }
    let mut nv12 = Vec::with_capacity(w * h * 3 / 2);
    for y in 0..h {
        let at = (top + y) * planes[0].row + left;
        nv12.extend_from_slice(&planes[0].bytes[at..at + w]);
    }
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            for p in &planes[1..] {
                nv12.push(p.bytes[(top / 2 + y) * p.row + (left / 2 + x) * p.pixel]);
            }
        }
    }
    super::super::h264::thumbnail(visible, color, &nv12)
}
