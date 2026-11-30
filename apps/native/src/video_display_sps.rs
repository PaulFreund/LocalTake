//! Receive-side SPS completion for decoders that buffer by default.
//!
//! A Baseline SPS without the VUI `bitstream_restriction` (VideoToolbox writes
//! none) leaves `max_num_reorder_frames` at the DPB size, so the Windows H.264
//! MFT held about eight pictures (>0.5 s at 15 fps) even in low-latency mode,
//! and every Mac live picture arrived too old to show (27.11.). Constrained
//! Baseline has no B-frames: output order is decode order, so stating
//! `max_num_reorder_frames = 0` only states what the stream already is. Pixels,
//! slices and every other SPS field stay bit-identical.

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl Reader<'_> {
    fn bit(&mut self) -> Option<u32> {
        let byte = *self.bytes.get(self.at / 8)?;
        let b = (byte >> (7 - self.at % 8)) & 1;
        self.at += 1;
        Some(u32::from(b))
    }
    fn bits(&mut self, n: u32) -> Option<u32> {
        (0..n).try_fold(0, |v, _| Some(v << 1 | self.bit()?))
    }
    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1u32 << zeros) - 1 + self.bits(zeros)?)
    }
    fn se(&mut self) -> Option<()> {
        self.ue().map(|_| ())
    }
}
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    bits: usize,
}
impl Writer {
    fn bit(&mut self, b: u32) {
        if self.bits % 8 == 0 {
            self.bytes.push(0);
        }
        if b != 0 {
            *self.bytes.last_mut().unwrap() |= 0x80 >> (self.bits % 8);
        }
        self.bits += 1;
    }
    fn ue(&mut self, v: u32) {
        let n = 32 - (v + 1).leading_zeros();
        for _ in 1..n {
            self.bit(0);
        }
        for i in (0..n).rev() {
            self.bit((v + 1) >> i & 1);
        }
    }
}
fn rbsp(nal: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    for &b in nal {
        if zeros == 2 && b == 3 {
            zeros = 0;
            continue;
        }
        out.push(b);
        zeros = if b == 0 { zeros + 1 } else { 0 };
    }
    out
}
fn escaped(rbsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rbsp.len() + 4);
    let mut zeros = 0;
    for &b in rbsp {
        if zeros == 2 && b <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(b);
        zeros = if b == 0 { zeros + 1 } else { 0 };
    }
    out
}

/// The same SPS NAL stating no reordering, or None when it already says so
/// or is not a plain Constrained Baseline SPS this reader fully understands
/// (then the original is used unchanged).
pub(crate) fn without_reordering(nal: &[u8]) -> Option<Vec<u8>> {
    // NAL header 7; profile 66 with constraint_set1 (Constrained Baseline).
    if nal.len() < 5 || nal[0] & 0x1f != 7 || nal[1] != 66 || nal[2] & 0x40 == 0 {
        return None;
    }
    let raw = rbsp(nal);
    let mut r = Reader {
        bytes: &raw,
        at: 32,
    };
    r.ue()?; // seq_parameter_set_id
    r.ue()?; // log2_max_frame_num_minus4
    match r.ue()? {
        0 => {
            r.ue()?;
        }
        1 => {
            r.bit()?;
            r.se()?;
            r.se()?;
            for _ in 0..r.ue()?.min(256) {
                r.se()?;
            }
        }
        2 => {}
        _ => return None,
    }
    let refs = r.ue()?;
    r.bit()?; // gaps_in_frame_num_value_allowed_flag
    r.ue()?;
    r.ue()?;
    if r.bit()? == 0 {
        r.bit()?; // mb_adaptive_frame_field_flag
    }
    r.bit()?; // direct_8x8_inference_flag
    if r.bit()? == 1 {
        for _ in 0..4 {
            r.ue()?;
        }
    }
    let vui_flag_at = r.at;
    let vui = r.bit()? == 1;
    let mut w = Writer::default();
    // Copy every bit before the point where the restriction is written.
    let copy_until = if vui {
        if r.bit()? == 1 && r.bits(8)? == 255 {
            r.bits(32)?;
        }
        if r.bit()? == 1 {
            r.bit()?;
        }
        if r.bit()? == 1 {
            r.bits(4)?;
            if r.bit()? == 1 {
                r.bits(24)?;
            }
        }
        if r.bit()? == 1 {
            r.ue()?;
            r.ue()?;
        }
        if r.bit()? == 1 {
            r.bits(32)?;
            r.bits(32)?;
            r.bit()?;
        }
        // HRD parameters are not rewritten: keep such streams unchanged.
        if r.bit()? == 1 || r.bit()? == 1 {
            return None;
        }
        r.bit()?; // pic_struct_present_flag
        if r.bit()? == 1 {
            return None; // bitstream_restriction already present
        }
        r.at - 1
    } else {
        vui_flag_at
    };
    let mut c = Reader { bytes: &raw, at: 0 };
    for _ in 0..copy_until {
        w.bit(c.bit()?);
    }
    if !vui {
        // vui_parameters_present_flag, then every optional block absent.
        w.bit(1);
        for _ in 0..8 {
            w.bit(0);
        }
    }
    w.bit(1); // bitstream_restriction_flag
    w.bit(1); // motion_vectors_over_pic_boundaries_flag
    w.ue(2); // max_bytes_per_pic_denom (spec default)
    w.ue(1); // max_bits_per_mb_denom (spec default)
    w.ue(16); // log2_max_mv_length_horizontal (spec default)
    w.ue(16); // log2_max_mv_length_vertical (spec default)
    w.ue(0); // max_num_reorder_frames: output order is decode order
    w.ue(refs.max(1)); // max_dec_frame_buffering ≥ max_num_ref_frames
    w.bit(1); // rbsp_stop_one_bit; the rest of the byte stays zero
    Some(escaped(&w.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    // VideoToolbox Constrained Baseline 640x360 live SPS (PRIDE, 27.11.).
    const MAC: [u8; 15] = [
        0x27, 0x42, 0xc0, 0x16, 0xab, 0x40, 0x50, 0x17, 0xfc, 0xb3, 0x50, 0x10, 0x10, 0x10, 0x20,
    ];
    #[test]
    fn mac_sps_gains_only_the_reorder_bound_and_keeps_its_geometry() {
        let out = without_reordering(&MAC).unwrap();
        assert_eq!(out[..4], MAC[..4]);
        assert_eq!(
            localtake_native_core::h264_receive::dimensions(&out),
            localtake_native_core::h264_receive::dimensions(&MAC)
        );
        assert_eq!(
            localtake_native_core::h264_receive::dimensions(&out),
            Ok((640, 360))
        );
        // The completed SPS already states it: nothing to add twice.
        assert_eq!(without_reordering(&out), None);
    }
    #[test]
    fn other_profiles_and_garbage_stay_untouched() {
        let mut high = MAC;
        high[1] = 100;
        assert_eq!(without_reordering(&high), None);
        let mut baseline = MAC;
        baseline[2] = 0;
        assert_eq!(without_reordering(&baseline), None);
        assert_eq!(without_reordering(&MAC[..6]), None);
        assert_eq!(without_reordering(&[0x68, 1, 2, 3, 4]), None);
    }
    #[test]
    fn exp_golomb_writer_round_trips() {
        let mut w = Writer::default();
        for v in [0, 1, 2, 7, 16, 255, 1000] {
            w.ue(v);
        }
        let mut r = Reader {
            bytes: &w.bytes,
            at: 0,
        };
        for v in [0, 1, 2, 7, 16, 255, 1000] {
            assert_eq!(r.ue(), Some(v));
        }
    }
}
