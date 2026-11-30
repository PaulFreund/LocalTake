//! Validated plane extents and the actual packed copy loop, shared by the
//! native SDK boundary and tests with owned synthetic plane allocations.
use super::{Chroma, Color, Error, FULL, Key, Plan, Result, Tag, VIDEO, classify};
#[derive(Clone, Copy)]
pub(in crate::ios_screen) struct Info {
    pub format: u32,
    pub width: usize,
    pub height: usize,
    pub planes: usize,
    pub y_width: usize,
    pub y_height: usize,
    pub uv_width: usize,
    pub uv_height: usize,
    pub y_stride: usize,
    pub uv_stride: usize,
    pub bytes: usize,
}
impl Info {
    fn extents(self, plan: Plan) -> Result<(usize, usize)> {
        if !matches!(self.format, VIDEO | FULL)
            || (self.width, self.height) != (plan.width, plan.height)
            || self.planes != 2
            || (self.y_width, self.y_height) != (plan.width, plan.height)
            || (self.uv_width, self.uv_height) != (plan.width / 2, plan.height / 2)
            || self.bytes > 64 * 1024 * 1024
            || self.y_stride < plan.width
            || self.uv_stride < plan.width
            || self.y_stride > 16 * 1024
            || self.uv_stride > 16 * 1024
        {
            return Err(Error::Format);
        }
        let extent = |stride: usize, rows: usize| {
            stride
                .checked_mul(rows - 1)
                .and_then(|n| n.checked_add(plan.width))
                .ok_or(Error::Format)
        };
        let (y, uv) = (
            extent(self.y_stride, plan.height)?,
            extent(self.uv_stride, plan.height / 2)?,
        );
        if y.checked_add(uv).ok_or(Error::Format)? > self.bytes {
            return Err(Error::Format);
        }
        Ok((y, uv))
    }
}
/// # Safety
/// A successful lock makes each non-null plane pointer valid for its reported
/// row extent until matching unlock. Metadata must describe these same planes.
/// The sample owner outlives this object; no retain or mutable reference escapes.
pub(in crate::ios_screen) unsafe trait Pixel {
    fn info(&self) -> Info;
    fn lock(&self) -> Result<()>;
    fn unlock(&self) -> Result<()>;
    unsafe fn plane(&self, index: usize) -> *const u8;
    fn tag(&self, key: Key) -> Tag;
    fn chroma(&self) -> Chroma {
        Chroma::Unknown
    }
}
pub(super) fn copy<P: Pixel>(pixel: &P, plan: Plan, output: &mut [u8]) -> Result<Color> {
    plan.validate()?;
    let info = pixel.info();
    let (yn, uvn) = info.extents(plan)?;
    if output.len() != plan.bytes()? {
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
    let (y, uv) = unsafe { (pixel.plane(0), pixel.plane(1)) };
    if y.is_null() || uv.is_null() {
        return Err(Error::Format);
    }
    let (y, uv) = unsafe {
        (
            std::slice::from_raw_parts(y, yn),
            std::slice::from_raw_parts(uv, uvn),
        )
    };
    for row in 0..plan.height {
        output[row * plan.width..(row + 1) * plan.width]
            .copy_from_slice(&y[row * info.y_stride..row * info.y_stride + plan.width]);
    }
    let base = plan.width * plan.height;
    for row in 0..plan.height / 2 {
        output[base + row * plan.width..base + (row + 1) * plan.width]
            .copy_from_slice(&uv[row * info.uv_stride..row * info.uv_stride + plan.width]);
    }
    let color = classify(info.format, |key| pixel.tag(key));
    // A failed unlock invalidates the copy; never publish it or unlock twice.
    lock.active = false;
    pixel.unlock()?;
    Ok(color)
}
