use super::*;
fn sps(width: u32, height: u32) -> Vec<u8> {
    let mut bits = Vec::<u8>::new();
    fn ue(bits: &mut Vec<u8>, n: u32) {
        let code = n + 1;
        let count = 32 - code.leading_zeros();
        bits.extend(std::iter::repeat_n(0, (count - 1) as usize));
        for i in (0..count).rev() {
            bits.push(((code >> i) & 1) as u8);
        }
    }
    for n in [0, 0, 0, 0, 1] {
        ue(&mut bits, n);
    }
    bits.push(0);
    ue(&mut bits, width.div_ceil(16) - 1);
    ue(&mut bits, height.div_ceil(16) - 1);
    bits.extend([1, 1, 1]);
    for n in [
        0,
        (width.div_ceil(16) * 16 - width) / 2,
        0,
        (height.div_ceil(16) * 16 - height) / 2,
    ] {
        ue(&mut bits, n);
    }
    bits.extend([0, 1]);
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let mut out = vec![0x67, 66, 0xe0, 31];
    for b in bits.chunks(8) {
        out.push(b.iter().fold(0, |v, b| v * 2 + b));
    }
    out
}
fn configured() -> Assembler {
    let mut a = Assembler::new();
    a.push(65534, 0, false, &sps(320, 180)).unwrap();
    a.push(65535, 0, false, &[0x68, 0x80]).unwrap();
    a
}
#[test]
fn single_nals_stap_and_fu_a_make_identical_annex_b_across_wrap() {
    let mut a = configured();
    let frame = a.push(0, 0, true, &[0x65, 1, 2, 3]).unwrap().unwrap();
    assert!(frame.key && !a.waiting());
    let mut expected = vec![0, 0, 0, 1];
    expected.extend(sps(320, 180));
    expected.extend([0, 0, 0, 1, 0x68, 0x80, 0, 0, 0, 1, 0x65, 1, 2, 3]);
    assert_eq!(frame.bytes, expected);
    let mut b = Assembler::new();
    let config = sps(320, 180);
    let mut stap = vec![0x78];
    stap.extend((config.len() as u16).to_be_bytes());
    stap.extend(config);
    stap.extend([0, 2, 0x68, 0x80]);
    assert!(b.push(2, 0, false, &stap).unwrap().is_none());
    assert!(b.push(3, 0, false, &[0x7c, 0x85, 1, 2]).unwrap().is_none());
    assert_eq!(
        b.push(4, 0, true, &[0x7c, 0x45, 3]).unwrap().unwrap().bytes,
        frame.bytes
    );
    let p = a.push(1, 3000, true, &[0x41, 9]).unwrap().unwrap();
    assert!(!p.key);
    assert!(a.push(1, 3000, true, &[0x41, 9]).unwrap().is_none()); // duplicate
    assert!(a.push(0, 0, true, &[0x65, 1]).unwrap().is_none()); // late
}
#[test]
fn packet_loss_bad_fragments_and_missing_markers_require_new_idr() {
    let mut a = configured();
    a.push(0, 0, true, &[0x65, 1]).unwrap().unwrap();
    assert!(a.push(2, 6000, true, &[0x41, 2]).unwrap().is_none());
    assert!(a.waiting());
    assert!(a.push(3, 9000, true, &[0x41, 3]).unwrap().is_none());
    assert!(a.push(4, 12000, true, &[0x65, 4]).unwrap().unwrap().key);
    assert!(a.push(5, 15000, false, &[0x7c, 0x81, 1]).unwrap().is_none());
    assert!(a.push(6, 15000, true, &[0x5c, 0x41, 2]).is_err()); // changed NRI
    assert!(a.push(7, 18000, true, &[0x41, 3]).unwrap().is_none());
    a.push(8, 21000, true, &[0x65, 5]).unwrap().unwrap();
    a.push(9, 24000, false, &[0x41, 6]).unwrap();
    assert!(a.push(10, 27000, true, &[0x41, 7]).unwrap().is_none());
    assert!(a.waiting());
}
#[test]
fn sps_admission_rejects_oversized_truncated_profiles_before_os_decoder() {
    assert_eq!(dimensions(&sps(320, 180)), Ok((320, 180)));
    assert_eq!(dimensions(&sps(1280, 720)), Ok((1280, 720)));
    // Live up to source quality (25.11.): full HD and 4K screens are admitted.
    assert_eq!(dimensions(&sps(1920, 1080)), Ok((1920, 1080)));
    assert_eq!(dimensions(&sps(3840, 2160)), Ok((3840, 2160)));
    for (w, h) in [(3856, 2160), (3840, 2176), (32, 32)] {
        assert!(dimensions(&sps(w, h)).is_err(), "{w}x{h}");
    }
    let valid = sps(640, 360);
    for n in 0..valid.len() - 1 {
        assert!(dimensions(&valid[..n]).is_err());
    }
    let mut high = valid;
    high[1] = 100;
    assert!(dimensions(&high).is_err());
}
#[test]
fn malformed_aggregates_profiles_and_fragment_bounds_are_rejected() {
    for payload in [
        &[][..],
        &[0x78],
        &[0x78, 0, 0],
        &[0x78, 0, 2, 0x68],
        &[0x79, 0],
        &[0x7c, 0xc5, 1],
        &[0xe5, 1],
        &[0x67, 100, 0, 31, 0],
        &[0x67, 66, 0, 52, 0],
    ] {
        assert!(
            Assembler::new().push(0, 0, true, payload).is_err(),
            "{payload:?}"
        );
    }
    let mut a = configured();
    let mut payload = vec![0x55; 65530];
    payload[0] = 0x7c;
    payload[1] = 0x85;
    a.push(0, 0, false, &payload).unwrap();
    payload[1] = 5;
    let mut rejected = false;
    // Enough fragments to pass MAX_UNIT (2 MiB since 4K live).
    for seq in 1..40 {
        if a.push(seq, 0, false, &payload).is_err() {
            rejected = true;
            break;
        }
    }
    assert!(rejected && a.waiting());
    assert!(a.fragment.is_empty() && a.bytes.is_empty());
}
#[test]
fn changed_parameter_sets_and_absent_config_cannot_decode_delta_frames() {
    let mut a = Assembler::new();
    assert!(a.push(0, 0, true, &[0x65, 0]).unwrap().is_none());
    let mut a = configured();
    a.push(0, 0, true, &[0x65, 0]).unwrap().unwrap();
    a.push(1, 3000, false, &[0x68, 0x81]).unwrap();
    assert!(a.push(2, 3000, true, &[0x41, 0]).unwrap().is_none());
    assert!(
        a.push(3, 6000, true, &[0x65, 0])
            .unwrap()
            .unwrap()
            .bytes
            .windows(2)
            .any(|w| w == [0x68, 0x81])
    );
}
