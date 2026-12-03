//! Receive validation and thumbnail path shared by macOS, iOS and Android.
#[cfg(any(target_os = "android", test))]
use super::super::video_encoder::Settings;
use super::super::{
    preview,
    video_encoder::{self, Config},
    video_source::Color,
};
use super::{Result, port};

pub(super) struct Format {
    pub(super) sps: Vec<u8>,
    pub(super) pps: Vec<u8>,
    pub(super) width: u32,
    pub(super) height: u32,
    config: Config,
}
impl Format {
    pub(super) fn first(unit: &port::Unit) -> Result<Self> {
        if !unit.key {
            return Err("Erstes Videobild benötigt ein Schlüsselbild.");
        }
        let (mut sps, mut pps) = (None, None);
        for nal in nals(unit)? {
            match nal[0] & 31 {
                7 if sps.is_none() && nal.len() <= 4096 => sps = Some(nal),
                8 if pps.is_none() && nal.len() <= 4096 => pps = Some(nal),
                7 | 8 => return Err("Mehrdeutige oder zu große H.264-Parameter."),
                _ => {}
            }
        }
        let (sps, pps) = (
            sps.ok_or("Erstes Videobild benötigt SPS.")?,
            pps.ok_or("Erstes Videobild benötigt PPS.")?,
        );
        let (width, height) = localtake_native_core::h264_receive::dimensions(sps)
            .map_err(|_| "Video unterstützt progressives H.264 Baseline bis 3840×2160.")?;
        let mut header = vec![0, 0, 0, 1];
        header.extend_from_slice(sps);
        header.extend_from_slice(&[0, 0, 0, 1]);
        header.extend_from_slice(pps);
        let config = Config::from_annex_b(&header).map_err(|_| "Ungültige H.264-Konfiguration.")?;
        Ok(Self {
            sps: sps.to_vec(),
            pps: pps.to_vec(),
            width,
            height,
            config,
        })
    }
    pub(super) fn access_unit(&self, unit: &port::Unit) -> Result<Vec<u8>> {
        let (mut sps, mut pps) = (false, false);
        for nal in nals(unit)? {
            match nal[0] & 31 {
                7 if !sps && nal == self.sps => sps = true,
                8 if !pps && nal == self.pps => pps = true,
                7 | 8 => return Err("H.264-Konfiguration wechselte ohne neuen Decoder."),
                1 | 5 | 6 | 9 | 12 => {}
                _ => return Err("Nicht unterstützte H.264-NAL."),
            }
        }
        if unit.key && !(sps && pps) {
            return Err("Schlüsselbild ohne bestätigte SPS/PPS.");
        }
        let (avc, key) = self
            .config
            .packet(&unit.bytes)
            .map_err(|_| "Ungültige H.264-Zugriffseinheit.")?;
        if key != unit.key {
            return Err("H.264-Schlüsselbildmarkierung widerspricht den NALs.");
        }
        if avc.len() > port::MAX_UNIT {
            return Err("H.264-Eingabe überschreitet das Budget.");
        }
        Ok(avc)
    }
}
fn nals(unit: &port::Unit) -> Result<Vec<&[u8]>> {
    if unit.bytes.is_empty() || unit.bytes.len() > port::MAX_UNIT {
        return Err("Ungültige H.264-Eingabelänge.");
    }
    video_encoder::nals(&unit.bytes).map_err(|_| "Ungültige H.264-Startcodes.")
}
/// The SDK returns immutable plane slices. Read the visible area directly
/// while the caller still owns the CoreVideo lock.
#[cfg(any(target_os = "macos", target_os = "ios", test))]
pub(super) fn pixels(
    visible: (u32, u32),
    decoded: (u32, u32),
    y: &[u8],
    ys: usize,
    uv: &[u8],
    uvs: usize,
    color: Color,
) -> Result<port::Frame> {
    let (w, h) = (visible.0 as usize, visible.1 as usize);
    let (dw, dh) = (decoded.0 as usize, decoded.1 as usize);
    if w < 48
        || h < 48
        || w > dw
        || h > dh
        || dw > port::MAX_WIDTH as usize
        || dh > port::MAX_HEIGHT as usize
        || w % 2 != 0
        || h % 2 != 0
        || dw % 2 != 0
        || dh % 2 != 0
        || ys < dw
        || uvs < dw
        || ys > 4096
        || uvs > 4096
    {
        return Err("Ungültige NV12-Abmessungen oder Zeilenlängen.");
    }
    let end = |stride: usize, rows: usize| stride.checked_mul(rows - 1)?.checked_add(dw);
    if end(ys, dh).is_none_or(|n| n > y.len()) || end(uvs, dh / 2).is_none_or(|n| n > uv.len()) {
        return Err("NV12-Puffergrenze nicht bestätigt.");
    }
    let frame = preview::thumbnail_within_planes(
        visible,
        color,
        (y, ys),
        (uv, uvs),
        super::display_target(),
    );
    Ok(display_frame(frame))
}

// The remote display picture uses the preview bound; the room accepts exactly
// that size (B23 had raised the preview alone, and remote pictures vanished).
const _: () = assert!(
    preview::PREVIEW_WIDTH == localtake_native_core::incoming_video::DISPLAY_WIDTH
        && preview::PREVIEW_HEIGHT == localtake_native_core::incoming_video::DISPLAY_HEIGHT
);
#[cfg(any(target_os = "android", test))]
pub(super) fn thumbnail(visible: (u32, u32), color: Color, nv12: &[u8]) -> Result<port::Frame> {
    let frame = preview::thumbnail_within(
        Settings {
            width: visible.0,
            height: visible.1,
            rate_num: 30,
            rate_den: 1,
            bitrate: 100_000,
        },
        color,
        nv12,
        super::display_target(),
    )
    .ok_or("Videovorschaubild ungültig.")?;
    Ok(display_frame(frame))
}

pub(super) fn display_frame(frame: preview::Frame) -> port::Frame {
    port::Frame {
        width: frame.width,
        height: frame.height,
        rgb: frame.rgb,
        monochrome: frame.monochrome,
        timing: None,
        presentation: None,
    }
}
