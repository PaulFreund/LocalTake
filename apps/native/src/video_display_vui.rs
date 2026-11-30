//! Explicit H.264 VUI color facts of an SPS (matrix, range, transfer), shared by
//! the Windows and Android receive paths. Metadata only; never inferred from
//! dimensions, pixels or decoder defaults.
use super::super::video_source::{Color, Transfer};

// Metadata-only prefix reader. Existing dimensions() admits bounded progressive
// Baseline geometry; the OS still validates the actual SPS and picture syntax.
pub(crate) fn sps(nal: &[u8]) -> Color {
    read_sps(nal).unwrap_or(Color::Unknown)
}
fn read_sps(nal: &[u8]) -> Option<Color> {
    localtake_native_core::h264_receive::dimensions(nal).ok()?;
    let mut rbsp = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    for (i, &v) in nal[1..].iter().enumerate() {
        if zeros == 2 {
            if v == 3 {
                if nal.get(i + 2).is_none_or(|n| *n > 3) {
                    return None;
                }
                zeros = 0;
                continue;
            }
            if v <= 2 {
                return None;
            }
        }
        rbsp.push(v);
        zeros = if v == 0 { zeros + 1 } else { 0 };
    }
    let last = *rbsp.last()?;
    if last == 0 {
        return None;
    }
    let end = rbsp.len() * 8 - last.trailing_zeros() as usize - 1;
    struct Bits<'a> {
        bytes: &'a [u8],
        at: usize,
        end: usize,
    }
    impl Bits<'_> {
        fn read(&mut self, n: usize) -> Option<u32> {
            if n > 32 || self.at.checked_add(n)? > self.end {
                return None;
            }
            let mut v = 0;
            for _ in 0..n {
                v = v * 2 + u32::from((self.bytes[self.at / 8] >> (7 - self.at % 8)) & 1);
                self.at += 1;
            }
            Some(v)
        }
        fn ue(&mut self) -> Option<u32> {
            let mut z = 0;
            while self.read(1)? == 0 {
                z += 1;
                if z > 24 {
                    return None;
                }
            }
            Some((1 << z) - 1 + self.read(z)?)
        }
    }
    let mut b = Bits {
        bytes: &rbsp,
        at: 24,
        end,
    };
    b.ue()?;
    b.ue()?;
    match b.ue()? {
        0 => {
            b.ue()?;
        }
        1 => {
            b.read(1)?;
            b.ue()?;
            b.ue()?;
            let n = b.ue()?;
            if n > 255 {
                return None;
            }
            for _ in 0..n {
                b.ue()?;
            }
        }
        2 => {}
        _ => return None,
    }
    b.ue()?;
    b.read(1)?;
    b.ue()?;
    b.ue()?;
    if b.read(1)? != 1 {
        return None;
    }
    b.read(1)?;
    if b.read(1)? != 0 {
        for _ in 0..4 {
            b.ue()?;
        }
    }
    if b.read(1)? == 0 {
        return None;
    }
    if b.read(1)? != 0 {
        let aspect = b.read(8)?;
        if aspect == 255 {
            if b.read(16)? == 0 || b.read(16)? == 0 {
                return None;
            }
        } else if aspect > 16 {
            return None;
        }
    }
    if b.read(1)? != 0 {
        b.read(1)?;
    }
    if b.read(1)? == 0 || b.read(3)? > 5 {
        return None;
    }
    let full = b.read(1)? != 0;
    if b.read(1)? == 0 || b.read(8)? != 1 {
        return None;
    }
    let transfer = match b.read(8)? {
        1 => Transfer::Bt709,
        13 => Transfer::Srgb,
        _ => return None,
    };
    Some(match (b.read(8)?, full) {
        (1, false) => Color::Bt709Limited(transfer),
        (1, true) => Color::Bt709Full(transfer),
        (5 | 6, false) => Color::Bt601Limited(transfer),
        (5 | 6, true) => Color::Bt601Full(transfer),
        _ => return None,
    })
}

