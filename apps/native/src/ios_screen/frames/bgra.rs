//! Bounded packed BGRA8/sRGB copies. Only opaque active pixels are admitted;
//! padding is ignored. Conversion uses the existing shared SDR screen math.
use super::{Error, Plan, Result};
#[path = "../../screen_frame/convert.rs"]
mod conversion;
pub(in crate::ios_screen) const FORMAT: u32 = u32::from_be_bytes(*b"BGRA");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
    Nv12,
    BgraSrgb,
}
impl Storage {
    pub(in crate::ios_screen) fn bytes(self, plan: Plan) -> Result<usize> {
        plan.validate()?;
        match self {
            Self::Nv12 => plan.bytes(),
            Self::BgraSrgb if plan.width >= 16 && plan.height >= 16 => plan
                .width
                .checked_mul(plan.height)
                .and_then(|n| n.checked_mul(4))
                .ok_or(Error::Format),
            Self::BgraSrgb => Err(Error::Format),
        }
    }
}
#[derive(Clone, Copy)]
pub(in crate::ios_screen) struct Info {
    pub format: u32,
    pub width: usize,
    pub height: usize,
    pub planes: usize,
    pub stride: usize,
    pub bytes: usize,
}
/// # Safety
/// After successful lock, a non-null base spans the reported checked extent
/// until unlock. Metadata belongs to this same borrowed image. srgb() must
/// reflect its explicit color-space attachment, never a guessed default.
pub(in crate::ios_screen) unsafe trait Pixel {
    fn info(&self) -> Info;
    fn srgb(&self) -> bool;
    fn lock(&self) -> Result<()>;
    fn unlock(&self) -> Result<()>;
    unsafe fn base(&self) -> *const u8;
}
pub(super) fn copy<P: Pixel>(pixel: &P, plan: Plan, output: &mut [u8]) -> Result<()> {
    let count = Storage::BgraSrgb.bytes(plan)?;
    let info = pixel.info();
    let row = plan.width.checked_mul(4).ok_or(Error::Format)?;
    let extent = info
        .stride
        .checked_mul(plan.height - 1)
        .and_then(|n| n.checked_add(row))
        .ok_or(Error::Format)?;
    if output.len() != count
        || info.format != FORMAT
        || info.planes != 0
        || (info.width, info.height) != (plan.width, plan.height)
        || info.stride < row
        || info.stride > 64 * 1024
        || info.bytes > 64 * 1024 * 1024
        || extent > info.bytes
        || !pixel.srgb()
    {
        return Err(Error::Format);
    }
    pixel.lock()?;
    struct Lock<'a, P: Pixel> {
        pixel: &'a P,
        active: bool,
    }
    impl<P: Pixel> Drop for Lock<'_, P> {
        fn drop(&mut self) {
            if self.active {
                let _ = self.pixel.unlock();
            }
        }
    }
    let mut lock = Lock {
        pixel,
        active: true,
    };
    let base = unsafe { pixel.base() };
    if base.is_null() {
        return Err(Error::Format);
    }
    let bytes = unsafe { std::slice::from_raw_parts(base, extent) };
    for y in 0..plan.height {
        let source = &bytes[y * info.stride..y * info.stride + row];
        if source.chunks_exact(4).any(|p| p[3] != 255) {
            return Err(Error::Format);
        }
        output[y * row..(y + 1) * row].copy_from_slice(source);
    }
    lock.active = false;
    pixel.unlock()
}
pub(in crate::ios_screen) fn convert(plan: Plan, input: &[u8], output: &mut [u8]) -> Result<()> {
    conversion::convert(plan.width, plan.height, input, output).map_err(|_| Error::Format)
}
#[cfg(test)]
pub(in crate::ios_screen) mod tests;
