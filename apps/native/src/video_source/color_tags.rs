//! Shared pure attachment classification. Native CF/SDK reads stay in each
//! platform adapter, so reusing these rules never imports another FFI module.
use super::{Color, Transfer};
pub(crate) const NV12_VIDEO: u32 = u32::from_be_bytes(*b"420v");
pub(crate) const MAX_TAG_UNITS: isize = 128;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Primaries,
    Transfer,
    Matrix,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tag {
    Unknown,
    Bt709,
    Bt601,
    Srgb,
}
pub(crate) fn bounded_tag(is_string: bool, units: isize, equal: impl FnOnce() -> Tag) -> Tag {
    if is_string && (1..=MAX_TAG_UNITS).contains(&units) {
        equal()
    } else {
        Tag::Unknown
    }
}
pub(crate) fn read(pixel_format: u32, mut attachment: impl FnMut(Key) -> Tag) -> Color {
    if pixel_format != NV12_VIDEO {
        return Color::Unknown;
    }
    let primaries = attachment(Key::Primaries);
    let transfer = attachment(Key::Transfer);
    let matrix = attachment(Key::Matrix);
    if primaries != Tag::Bt709 {
        return Color::Unknown;
    }
    let transfer = match transfer {
        Tag::Bt709 => Transfer::Bt709,
        Tag::Srgb => Transfer::Srgb,
        _ => return Color::Unknown,
    };
    match matrix {
        Tag::Bt709 => Color::Bt709Limited(transfer),
        Tag::Bt601 => Color::Bt601Limited(transfer),
        _ => Color::Unknown,
    }
}
