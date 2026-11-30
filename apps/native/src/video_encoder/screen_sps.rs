//! Signal the known Screen conversion in a Baseline SPS. Encoders can accept
//! color media attributes while omitting color/chroma from their actual SPS.
//! Only VUI signal/chroma and fixed-frame-rate metadata change. Slice coding,
//! dimensions, POC, other VUI bits and the encoder's original SPS stay intact.
//! The Mac screen path instead confirms explicit actual metadata, without
//! rewriting it. Both paths share the same bounded Baseline/VUI parser.
use super::{Error, Result, Settings};

struct Bits {
    data: Vec<u8>,
    at: usize,
    end: usize,
}
impl Bits {
    fn new(sps: &[u8]) -> Result<Self> {
        if sps.len() < 5 || sps.len() > 65535 || sps[0] & 0x9f != 7 {
            return Err(Error::Bitstream);
        }
        let mut rbsp = Vec::new();
        let mut zeros = 0;
        for (i, &v) in sps[1..].iter().enumerate() {
            if zeros == 2 {
                if v == 3 {
                    if sps.get(i + 2).is_none_or(|n| *n > 3) {
                        return Err(Error::Bitstream);
                    }
                    zeros = 0;
                    continue;
                }
                if v <= 2 {
                    return Err(Error::Bitstream);
                }
            }
            rbsp.push(v);
            zeros = if v == 0 { zeros + 1 } else { 0 };
        }
        let mut data = Vec::with_capacity(rbsp.len() * 8);
        for byte in rbsp {
            for bit in (0..8).rev() {
                data.push((byte >> bit) & 1);
            }
        }
        let end = data.iter().rposition(|v| *v == 1).ok_or(Error::Bitstream)?;
        Ok(Self { data, at: 0, end })
    }
    fn read(&mut self, n: usize) -> Result<u32> {
        if n > 32 || self.at.checked_add(n).is_none_or(|p| p > self.end) {
            return Err(Error::Bitstream);
        }
        let mut out = 0;
        for _ in 0..n {
            out = (out << 1) | u32::from(self.data[self.at]);
            self.at += 1;
        }
        Ok(out)
    }
    fn ue(&mut self) -> Result<u32> {
        let mut n = 0;
        while self.read(1)? == 0 {
            n += 1;
            if n > 24 {
                return Err(Error::Bitstream);
            }
        }
        Ok((1u32 << n) - 1 + self.read(n)?)
    }
}
fn number(out: &mut Vec<u8>, v: u32, n: usize) {
    for bit in (0..n).rev() {
        out.push(((v >> bit) & 1) as u8);
    }
}
fn color(out: &mut Vec<u8>, transfer: u8) {
    number(out, 1, 1);
    number(out, 5, 3);
    number(out, 0, 1);
    number(out, 1, 1);
    for value in [1, transfer, 1] {
        number(out, u32::from(value), 8);
    }
}
fn chroma(out: &mut Vec<u8>) {
    out.extend_from_slice(&[1, 0, 1, 0, 0, 1, 0]);
} // present, ue(1), ue(1)
fn escape(header: u8, mut bits: Vec<u8>) -> Result<Vec<u8>> {
    bits.push(1);
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let mut out = vec![header];
    let mut zeros = 0;
    for chunk in bits.chunks_exact(8) {
        let byte = chunk.iter().fold(0u8, |v, b| (v << 1) | b);
        if zeros >= 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    if out.len() > 65535 {
        return Err(Error::Limit);
    }
    Ok(out)
}
pub(super) fn signal(sps: &[u8], settings: Settings) -> Result<Vec<u8>> {
    inspect(sps, settings, false, 1)
}
#[cfg(any(windows, test))]
pub(super) fn signal_srgb(sps: &[u8], settings: Settings) -> Result<Vec<u8>> {
    inspect(sps, settings, false, 13)
}
#[cfg(any(windows, test))]
pub(super) fn confirm_srgb(sps: &[u8], settings: Settings) -> Result<()> {
    inspect(sps, settings, true, 13).map(|_| ())
}
/// Progressive Baseline, narrow-range BT.709 and explicitly centered chroma.
/// Missing VUI/color/chroma and a fixed-rate assertion are not confirmations.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", test))]
pub(super) fn confirm(sps: &[u8], settings: Settings) -> Result<()> {
    inspect(sps, settings, true, 1).map(|_| ())
}
fn hrd(b: &mut Bits) -> Result<()> {
    let cpb = b.ue()?;
    if cpb > 31 {
        return Err(Error::Bitstream);
    }
    b.read(8)?;
    for _ in 0..=cpb {
        b.ue()?;
        b.ue()?;
        b.read(1)?;
    }
    for _ in 0..4 {
        b.read(5)?;
    }
    Ok(())
}
fn inspect(sps: &[u8], settings: Settings, explicit: bool, transfer: u8) -> Result<Vec<u8>> {
    settings.frame_bytes()?;
    let mut b = Bits::new(sps)?;
    if explicit && (sps[0] & 0x60 == 0 || b.data.len() - b.end > 8) {
        return Err(Error::Bitstream);
    }
    if b.read(8)? != 66 {
        return Err(Error::Bitstream);
    }
    let constraints = b.read(8)?;
    if explicit && constraints & 3 != 0 {
        return Err(Error::Bitstream);
    }
    b.read(8)?;
    if b.ue()? > 31 || b.ue()? > 12 {
        return Err(Error::Bitstream);
    }
    match b.ue()? {
        0 => {
            let log = b.ue()?;
            if explicit && log > 12 {
                return Err(Error::Bitstream);
            }
        }
        1 => {
            b.read(1)?;
            b.ue()?;
            b.ue()?;
            let n = b.ue()?;
            if n > 255 {
                return Err(Error::Bitstream);
            }
            for _ in 0..n {
                b.ue()?;
            }
        }
        2 => {}
        _ => return Err(Error::Bitstream),
    }
    let references = b.ue()?;
    if explicit && references > 16 {
        return Err(Error::Bitstream);
    }
    b.read(1)?;
    let w = b.ue()?.checked_add(1).ok_or(Error::Bitstream)?;
    let h = b.ue()?.checked_add(1).ok_or(Error::Bitstream)?;
    // Only progressive 4:2:0 Baseline input has this Screen contract.
    if b.read(1)? != 1 {
        return Err(Error::Bitstream);
    }
    b.read(1)?;
    let crop = if b.read(1)? != 0 {
        [b.ue()?, b.ue()?, b.ue()?, b.ue()?]
    } else {
        [0; 4]
    };
    let width = u64::from(w) * 16;
    let height = u64::from(h) * 16;
    if width.checked_sub(2 * (u64::from(crop[0]) + u64::from(crop[1])))
        != Some(u64::from(settings.width))
        || height.checked_sub(2 * (u64::from(crop[2]) + u64::from(crop[3])))
            != Some(u64::from(settings.height))
    {
        return Err(Error::Bitstream);
    }
    let flag = b.at;
    let present = b.read(1)?;
    if present == 0 {
        if explicit {
            return Err(Error::Bitstream);
        }
        if b.at != b.end {
            return Err(Error::Bitstream);
        }
        let mut out = b.data[..flag].to_vec();
        out.push(1);
        out.extend_from_slice(&[0, 0]);
        color(&mut out, transfer);
        chroma(&mut out);
        // timing, NAL/VCL HRD, pic_struct and bitstream_restriction absent.
        out.extend_from_slice(&[0, 0, 0, 0, 0]);
        return escape(sps[0], out);
    }
    if b.read(1)? != 0 {
        if b.read(8)? == 255 {
            b.read(16)?;
            b.read(16)?;
        }
    }
    if b.read(1)? != 0 {
        b.read(1)?;
    }
    let video = b.at;
    if b.read(1)? != 0 {
        let format = b.read(3)?;
        if explicit && format > 5 {
            return Err(Error::Bitstream);
        }
        if b.read(1)? != 0 {
            return Err(Error::Bitstream);
        }
        if b.read(1)? != 0 {
            for expected in [1, transfer, 1] {
                if b.read(8)? != u32::from(expected) {
                    return Err(Error::Bitstream);
                }
            }
        } else if explicit {
            return Err(Error::Bitstream);
        }
    } else if explicit {
        return Err(Error::Bitstream);
    }
    if b.read(1)? != 0 {
        if b.ue()? != 1 || b.ue()? != 1 {
            return Err(Error::Bitstream);
        }
    } else if explicit {
        return Err(Error::Bitstream);
    }
    let tail = b.at;
    let fixed = if b.read(1)? != 0 {
        if b.read(32)? == 0 || b.read(32)? == 0 {
            return Err(Error::Bitstream);
        }
        let at = b.at;
        let fixed = b.read(1)?;
        if explicit && fixed != 0 {
            return Err(Error::Bitstream);
        }
        Some(at)
    } else {
        None
    };
    if explicit {
        let nal = b.read(1)? != 0;
        if nal {
            hrd(&mut b)?;
        }
        let vcl = b.read(1)? != 0;
        if vcl {
            hrd(&mut b)?;
        }
        if nal || vcl {
            b.read(1)?;
        }
        b.read(1)?; // pic_struct_present_flag
        if b.read(1)? != 0 {
            b.read(1)?; // motion_vectors_over_pic_boundaries_flag
            for _ in 0..4 {
                if b.ue()? > 16 {
                    return Err(Error::Bitstream);
                }
            }
            if b.ue()? != 0 {
                return Err(Error::Bitstream);
            }
            let buffered = b.ue()?;
            if buffered > 16 || buffered < references {
                return Err(Error::Bitstream);
            }
        }
        if b.at != b.end {
            return Err(Error::Bitstream);
        }
        return Ok(Vec::new());
    }
    let mut out = b.data[..video].to_vec();
    color(&mut out, transfer);
    chroma(&mut out);
    if let Some(fixed) = fixed {
        out.extend_from_slice(&b.data[tail..fixed]);
        out.push(0);
        out.extend_from_slice(&b.data[fixed + 1..b.end]);
    } else {
        out.extend_from_slice(&b.data[tail..b.end]);
    }
    escape(sps[0], out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> Settings {
        Settings {
            width: 640,
            height: 360,
            rate_num: 30,
            rate_den: 1,
            bitrate: 8_000_000,
        }
    }
    const SPS: &[u8] = &[
        0x67, 0x42, 0xc0, 0x1e, 0x95, 0xa0, 0x28, 0x0b, 0xfe, 0x5c, 0x04, 0x40, 0, 0, 3, 0, 0x40,
        0, 0, 0x0f, 3, 0x68, 0x22, 0x11, 0xa8,
    ];
    #[test]
    fn actual_microsoft_sps_gets_idempotent_screen_metadata_only() {
        let signaled = signal(SPS, settings()).unwrap();
        assert_ne!(signaled, SPS);
        assert_eq!(signal(&signaled, settings()).unwrap(), signaled);
        assert_eq!(&signaled[..4], &SPS[..4]);
        let mut header = vec![0, 0, 0, 1];
        header.extend_from_slice(SPS);
        header.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x38, 0x80]);
        let mut config = super::super::Config::from_annex_b(&header).unwrap();
        config.signal_screen(settings()).unwrap();
        assert_eq!(&config.description()[8..8 + signaled.len()], signaled);
        // Raw encoder SPS still matches/strips; only advertised metadata changed.
        header.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x80]);
        assert_eq!(
            config.packet(&header).unwrap(),
            (vec![0, 0, 0, 2, 0x65, 0x80], true)
        );
    }
    #[test]
    fn truncated_wrong_profile_and_wrong_geometry_are_rejected() {
        for n in 0..8 {
            assert!(signal(&SPS[..n], settings()).is_err());
        }
        let mut wrong = SPS.to_vec();
        wrong[1] = 100;
        assert!(signal(&wrong, settings()).is_err());
        let mut s = settings();
        s.width = 638;
        assert!(signal(SPS, s).is_err());
    }
    #[test]
    fn srgb_live_contract_cannot_relabel_explicit_bt709_or_reverse_it() {
        let bt709 = signal(SPS, settings()).unwrap();
        let srgb = signal_srgb(SPS, settings()).unwrap();
        assert_ne!(bt709, srgb);
        confirm(&bt709, settings()).unwrap();
        confirm_srgb(&srgb, settings()).unwrap();
        assert_eq!(signal_srgb(&srgb, settings()).unwrap(), srgb);
        assert!(signal_srgb(&bt709, settings()).is_err());
        assert!(signal(&srgb, settings()).is_err());
        assert!(confirm_srgb(&bt709, settings()).is_err());
        assert!(confirm(&srgb, settings()).is_err());
        let mut header = vec![0, 0, 0, 1];
        header.extend_from_slice(SPS);
        header.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x38, 0x80]);
        let mut config = super::super::Config::from_annex_b(&header).unwrap();
        config.signal_screen_srgb(settings()).unwrap();
        assert_eq!(&config.description()[8..8 + srgb.len()], srgb);
        header.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x80]);
        assert_eq!(
            config.packet(&header).unwrap(),
            (vec![0, 0, 0, 2, 0x65, 0x80], true)
        );
    }
    #[test]
    fn screen_confirmation_requires_actual_sps_and_never_rewrites_avcc() {
        fn config(sps: &[u8]) -> super::super::Config {
            let mut bytes = vec![0, 0, 0, 1];
            bytes.extend_from_slice(sps);
            bytes.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x38, 0x80]);
            super::super::Config::from_annex_b(&bytes).unwrap()
        }
        let missing = config(SPS);
        let before = missing.description().to_vec();
        assert!(missing.confirm_screen(settings()).is_err());
        assert_eq!(missing.description(), before);
        // The existing SPS writer is only a synthetic producer for this test.
        // Direct confirmation stays strict and never changes this input SPS.
        let explicit = signal(SPS, settings()).unwrap();
        let confirmed = config(&explicit);
        let before = confirmed.description().to_vec();
        confirmed.confirm_screen(settings()).unwrap();
        assert_eq!(confirmed.description(), before);
        let mut wrong = settings();
        wrong.width -= 2;
        assert!(confirmed.confirm_screen(wrong).is_err());
        for end in 0..explicit.len() {
            assert!(confirm(&explicit[..end], settings()).is_err());
        }
    }
}

#[cfg(test)]
#[path = "screen_sps/android_codec_tests.rs"]
mod android_codec_tests;
