//! Bounded sRGB/BGRA thumbnail only. No source clock, original or live input.
use super::{Error, Frame, Result, supported_geometry};
pub(crate) struct Thumbnail {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgb: Vec<u8>,
}
pub(crate) fn thumbnail(frame: &Frame) -> Result<Thumbnail> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if !supported_geometry(w, h) {
        return Err(Error::Geometry);
    }
    if frame.bgra.len() != w * h * 4 {
        return Err(Error::Bounds);
    }
    let (width, height) = if w * 180 > h * 320 {
        let width = w.min(320);
        (width, (h * width / w).max(1))
    } else {
        let height = h.min(180);
        ((w * height / h).max(1), height)
    };
    let mut rgb = vec![0; width * height * 3];
    for y in 0..height {
        for x in 0..width {
            let src = ((y * h / height) * w + x * w / width) * 4;
            let dst = (y * width + x) * 3;
            if frame.bgra[src + 3] != 255 {
                return Err(Error::Alpha);
            }
            rgb[dst..dst + 3].copy_from_slice(&[
                frame.bgra[src + 2],
                frame.bgra[src + 1],
                frame.bgra[src],
            ]);
        }
    }
    Ok(Thumbnail {
        width: width as u32,
        height: height as u32,
        rgb,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn frame(width: u32, height: u32) -> Frame {
        Frame {
            width,
            height,
            timestamp_ns: 7654321001,
            ready: None,
            color: None,
            bgra: [7, 23, 91, 255].repeat(width as usize * height as usize),
        }
    }
    #[test]
    fn preview_preserves_code_values_channel_order_and_source_value() {
        let f = frame(16, 16);
        let t = thumbnail(&f).unwrap();
        assert_eq!((t.width, t.height), (16, 16));
        assert_eq!(t.rgb, [91, 23, 7].repeat(256));
        assert_eq!(f.timestamp_ns, 7654321001);
    }
    #[test]
    fn landscape_portrait_and_extreme_aspects_stay_bounded_without_upscale() {
        for (w, h, tw, th) in [
            (3840, 2160, 320, 180),
            (2160, 2160, 180, 180),
            (1080, 2160, 90, 180),
            (1080, 2400, 81, 180),
            (1440, 3120, 83, 180),
            (2160, 3840, 101, 180),
            (16, 3840, 1, 180),
            (16, 2160, 1, 180),
            (3840, 16, 320, 1),
            (32, 16, 32, 16),
        ] {
            let t = thumbnail(&frame(w, h)).unwrap();
            assert_eq!((t.width, t.height), (tw, th));
            assert!(t.rgb.len() <= 320 * 180 * 3);
        }
    }
    #[test]
    fn malformed_dimensions_buffers_and_visible_alpha_are_rejected() {
        for (w, h) in [
            (0, 0),
            (1, 16),
            (16, 17),
            (3842, 16),
            (16, 3842),
            (2162, 2162),
            (2162, 3840),
            (3840, 2162),
            (u32::MAX, u32::MAX),
        ] {
            assert!(matches!(
                thumbnail(&Frame {
                    width: w,
                    height: h,
                    timestamp_ns: 1,
                    ready: None,
                    color: None,
                    bgra: vec![]
                }),
                Err(Error::Geometry)
            ));
        }
        let mut f = frame(16, 16);
        f.bgra.pop();
        assert!(matches!(thumbnail(&f), Err(Error::Bounds)));
        let mut f = frame(16, 16);
        f.bgra[3] = 0;
        assert!(matches!(thumbnail(&f), Err(Error::Alpha)));
    }
}
