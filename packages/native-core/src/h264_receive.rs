//! RFC 6184 packetization-mode=1. A gap, bad fragment, timestamp discontinuity
//! or bound violation discards the access unit and requires a fresh IDR.
use crate::incoming_video::{MAX_HEIGHT, MAX_UNIT, MAX_WIDTH, Unit};
use std::time::Instant;
const CONFIG: usize = 4096;
pub struct Assembler {
    next: Option<u16>,
    timestamp: Option<u32>,
    bytes: Vec<u8>,
    fragment: Vec<u8>,
    fragment_header: u8,
    sps: Vec<u8>,
    pps: Vec<u8>,
    key: bool,
    vcl: bool,
    waiting: bool,
}
impl Default for Assembler {
    fn default() -> Self {
        Self {
            next: None,
            timestamp: None,
            bytes: Vec::new(),
            fragment: Vec::new(),
            fragment_header: 0,
            sps: Vec::new(),
            pps: Vec::new(),
            key: false,
            vcl: false,
            waiting: true,
        }
    }
}
impl Assembler {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn reset(&mut self) {
        self.bytes.clear();
        self.fragment.clear();
        self.timestamp = None;
        self.key = false;
        self.vcl = false;
        self.waiting = true;
    }
    pub fn waiting(&self) -> bool {
        self.waiting
    }
    fn nal(&mut self, bytes: &[u8]) -> Result<(), ()> {
        let header = *bytes.first().ok_or(())?;
        if header & 0x80 != 0 || bytes.len() + self.bytes.len() + 4 > MAX_UNIT {
            return Err(());
        }
        match header & 31 {
            7 => {
                // Only baseline, <= level 3.1. MFT's coded-size limits are
                // independently enforced before accepting any decoded output.
                if dimensions(bytes).is_err() {
                    return Err(());
                }
                if self.sps != bytes {
                    self.waiting = true;
                    self.sps = bytes.to_vec();
                }
                return Ok(());
            }
            8 => {
                if bytes.len() < 2 || bytes.len() > CONFIG {
                    return Err(());
                }
                if self.pps != bytes {
                    self.waiting = true;
                    self.pps = bytes.to_vec();
                }
                return Ok(());
            }
            1 => self.vcl = true,
            5 => {
                self.vcl = true;
                self.key = true;
            }
            6 | 9 | 12 => {} // SEI, access-unit delimiter, filler
            _ => return Err(()),
        }
        self.bytes.extend([0, 0, 0, 1]);
        self.bytes.extend(bytes);
        Ok(())
    }
    fn payload(&mut self, bytes: &[u8]) -> Result<(), ()> {
        let header = *bytes.first().ok_or(())?;
        if header & 0x80 != 0 || bytes.len() > 65535 {
            return Err(());
        }
        match header & 31 {
            1..=23 => {
                if !self.fragment.is_empty() {
                    return Err(());
                }
                self.nal(bytes)
            }
            24 => {
                if !self.fragment.is_empty() {
                    return Err(());
                }
                let mut offset = 1;
                let mut count = 0;
                while offset < bytes.len() {
                    let len = bytes.get(offset..offset + 2).ok_or(())?;
                    let len = u16::from_be_bytes([len[0], len[1]]) as usize;
                    offset += 2;
                    count += 1;
                    if len == 0 || count > 128 {
                        return Err(());
                    }
                    self.nal(bytes.get(offset..offset + len).ok_or(())?)?;
                    offset += len;
                }
                if count == 0 {
                    return Err(());
                }
                Ok(())
            }
            28 => {
                let fu = *bytes.get(1).ok_or(())?;
                let (start, end) = (fu & 0x80 != 0, fu & 0x40 != 0);
                if bytes.len() < 3
                    || fu & 0x20 != 0
                    || start && end
                    || !(1..=23).contains(&(fu & 31))
                {
                    return Err(());
                }
                let reconstructed = header & 0xe0 | fu & 31;
                if start {
                    if !self.fragment.is_empty() {
                        return Err(());
                    }
                    self.fragment_header = reconstructed;
                    self.fragment.push(reconstructed);
                } else if self.fragment.is_empty() || self.fragment_header != reconstructed {
                    return Err(());
                }
                if self.fragment.len() + bytes.len() - 2 + self.bytes.len() + 4 > MAX_UNIT {
                    return Err(());
                }
                self.fragment.extend(&bytes[2..]);
                if end {
                    let fragment = std::mem::take(&mut self.fragment);
                    self.nal(&fragment)?;
                }
                Ok(())
            }
            _ => Err(()),
        }
    }
    /// Err means discard decoder dependencies. Late/duplicate packets are
    /// ignored; sequence and RTP timestamp wrap are handled without widening.
    pub fn push(
        &mut self,
        sequence: u16,
        timestamp: u32,
        marker: bool,
        bytes: &[u8],
    ) -> Result<Option<Unit>, ()> {
        if let Some(next) = self.next {
            let delta = sequence.wrapping_sub(next);
            if delta >= 0x8000 {
                return Ok(None);
            }
            if delta != 0 {
                self.reset();
            }
        }
        self.next = Some(sequence.wrapping_add(1));
        if self.timestamp.is_some_and(|at| at != timestamp) {
            // A timestamp change without a completed marker is incomplete.
            self.reset();
        }
        self.timestamp = Some(timestamp);
        if self.payload(bytes).is_err() || marker && !self.fragment.is_empty() {
            self.reset();
            return Err(());
        }
        if !marker {
            return Ok(None);
        }
        self.timestamp = None;
        let key = std::mem::take(&mut self.key);
        let vcl = std::mem::take(&mut self.vcl);
        let bytes = std::mem::take(&mut self.bytes);
        if !vcl || self.waiting && !key {
            return Ok(None);
        }
        if key && (self.sps.is_empty() || self.pps.is_empty()) {
            self.waiting = true;
            return Ok(None);
        }
        let mut out = Vec::new();
        if key {
            for config in [&self.sps, &self.pps] {
                out.extend([0, 0, 0, 1]);
                out.extend(config);
            }
        }
        if out.len() + bytes.len() > MAX_UNIT {
            self.reset();
            return Err(());
        }
        out.extend(bytes);
        self.waiting = false;
        Ok(Some(Unit {
            timestamp,
            sender_time: None,
            key,
            received: Instant::now(),
            bytes: out,
        }))
    }
}

/// Read baseline SPS through cropping, before passing it to an OS decoder.
/// Only progressive 8-bit 4:2:0, coded <=3840x2160 (level <=5.1) and
/// bottom/right crop.
pub fn dimensions(nal: &[u8]) -> Result<(u32, u32), ()> {
    if nal.len() < 5
        || nal.len() > CONFIG
        || nal[0] & 0x9f != 7
        || nal[1] != 66
        || nal[2] & 3 != 0
        || nal[3] > 51
    {
        return Err(());
    }
    let mut rbsp = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    let mut i = 1;
    while i < nal.len() {
        let b = nal[i];
        if zeros == 2 && b == 3 {
            if nal.get(i + 1).is_none_or(|b| *b > 3) {
                return Err(());
            }
            zeros = 0;
            i += 1;
            continue;
        }
        rbsp.push(b);
        zeros = if b == 0 { zeros + 1 } else { 0 };
        i += 1;
    }
    struct Bits<'a> {
        bytes: &'a [u8],
        at: usize,
    }
    impl Bits<'_> {
        fn bit(&mut self) -> Result<u32, ()> {
            let byte = *self.bytes.get(self.at / 8).ok_or(())?;
            let b = (byte >> (7 - self.at % 8)) & 1;
            self.at += 1;
            Ok(u32::from(b))
        }
        fn ue(&mut self) -> Result<u32, ()> {
            let mut n = 0;
            while self.bit()? == 0 {
                n += 1;
                if n > 30 {
                    return Err(());
                }
            }
            let mut value = 1u32;
            for _ in 0..n {
                value = value * 2 + self.bit()?;
            }
            Ok(value - 1)
        }
    }
    let mut bits = Bits {
        bytes: &rbsp,
        at: 24,
    };
    if bits.ue()? > 31 || bits.ue()? > 12 {
        return Err(());
    }
    match bits.ue()? {
        0 => {
            if bits.ue()? > 12 {
                return Err(());
            }
        }
        1 => {
            bits.bit()?;
            bits.ue()?;
            bits.ue()?;
            let n = bits.ue()?;
            if n > 255 {
                return Err(());
            }
            for _ in 0..n {
                bits.ue()?;
            }
        }
        2 => {}
        _ => return Err(()),
    }
    if bits.ue()? > 16 {
        return Err(());
    }
    bits.bit()?;
    let (wm, hm) = (bits.ue()?, bits.ue()?);
    if wm >= MAX_WIDTH / 16 || hm >= MAX_HEIGHT / 16 || bits.bit()? != 1 {
        return Err(());
    }
    let (width, height) = ((wm + 1) * 16, (hm + 1) * 16);
    bits.bit()?;
    let (mut x, mut y) = (0, 0);
    if bits.bit()? != 0 {
        let left = bits.ue()?;
        let right = bits.ue()?;
        let top = bits.ue()?;
        let bottom = bits.ue()?;
        x = left
            .checked_add(right)
            .and_then(|v| v.checked_mul(2))
            .ok_or(())?;
        y = top
            .checked_add(bottom)
            .and_then(|v| v.checked_mul(2))
            .ok_or(())?;
        if left != 0 || top != 0 {
            return Err(());
        }
    }
    let w = width.checked_sub(x).ok_or(())?;
    let h = height.checked_sub(y).ok_or(())?;
    if w < 48 || h < 48 {
        return Err(());
    }
    Ok((w, h))
}

#[cfg(test)]
#[path = "h264_receive_tests.rs"]
mod tests;
