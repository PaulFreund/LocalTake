//! Recover only an omitted MFT transfer from explicit, matching H264 SPS facts.
//! Never infer a profile from dimensions, pixels, RTP role or decoder defaults.
use super::{Color, Result};
use crate::video_source::Transfer;
use ::windows::Win32::Media::MediaFoundation::*;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MissingTransfer {
    matrix709: bool,
    full: bool,
}
pub(super) fn missing(media: &IMFMediaType) -> Option<MissingTransfer> {
    let error = unsafe { media.GetUINT32(&MF_MT_TRANSFER_FUNCTION) }.err()?;
    if error.code() != MF_E_ATTRIBUTENOTFOUND
        || unsafe { media.GetUINT32(&MF_MT_VIDEO_PRIMARIES) }.ok()
            != Some(MFVideoPrimaries_BT709.0 as u32)
    {
        return None;
    }
    let matrix = unsafe { media.GetUINT32(&MF_MT_YUV_MATRIX) }.ok()?;
    let range = unsafe { media.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE) }.ok()?;
    let matrix709 = if matrix == MFVideoTransferMatrix_BT709.0 as u32 {
        true
    } else if matrix == MFVideoTransferMatrix_BT601.0 as u32 {
        false
    } else {
        return None;
    };
    let full = if range == MFNominalRange_0_255.0 as u32 {
        true
    } else if range == MFNominalRange_16_235.0 as u32 {
        false
    } else {
        return None;
    };
    Some(MissingTransfer { matrix709, full })
}
fn parts(color: Color) -> Option<(MissingTransfer, Transfer)> {
    let (matrix709, full, transfer) = match color {
        Color::Bt601Limited(t) => (false, false, t),
        Color::Bt601Full(t) => (false, true, t),
        Color::Bt709Limited(t) => (true, false, t),
        Color::Bt709Full(t) => (true, true, t),
        Color::Unknown => return None,
    };
    Some((MissingTransfer { matrix709, full }, transfer))
}
/// An omitted MFT transfer is taken from explicit SPS facts with the MFT's own
/// matrix and range. The MFT output type alone (Color::from_media_type, shared
/// with capture) fills an omitted transfer with BT.709, so this must win over
/// it (B42, 27.11.: web cameras signal sRGB and looked lifted/washed out on
/// Windows, about +16 in dark areas, while macOS showed them correctly).
pub(super) fn resolve(output: Color, missing: Option<MissingTransfer>, source: Color) -> Color {
    if let (Some(missing), Some((facts, _))) = (missing, parts(source)) {
        if facts == missing {
            return source;
        }
    }
    output
}

// The SPS reader is shared with the Android receive path (video_display_vui.rs).
pub(super) use super::super::vui::sps;

#[derive(Default)]
pub(super) struct Sources {
    current: Color,
    pending: VecDeque<(i64, Color)>,
}
impl Sources {
    pub(super) fn current(&self) -> Color {
        self.current
    }
    pub(super) fn accepted(&mut self, token: i64, color: Color) -> Result<()> {
        if self.pending.len() >= 16 || self.pending.iter().any(|(t, _)| *t == token) {
            return Err("H.264-Farbzuordnung nicht eindeutig oder voll.");
        }
        self.pending.push_back((token, color));
        self.current = color;
        Ok(())
    }
    pub(super) fn output(&mut self, token: i64) -> Result<Color> {
        let at = self
            .pending
            .iter()
            .position(|(t, _)| *t == token)
            .ok_or("H.264-Ausgabe ohne angenommene Farbzuordnung.")?;
        Ok(self.pending.remove(at).unwrap().1)
    }
}

#[cfg(test)]
#[path = "../../../tests/windows-web-color/color_tests.rs"]
mod tests;
