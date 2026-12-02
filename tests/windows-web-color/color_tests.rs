use super::*;
const ACTUAL: &[u8] = &[
    0x67, 0x42, 0xc0, 0x15, 0x8c, 0x68, 0x14, 0x19, 0x79, 0xe6, 0xe0, 0x21, 0xa0, 0x20, 0xf0, 0x88,
    0x46, 0xa0,
];
fn fixture(p: u8, t: u8, m: u8, full: bool, signal: bool, description: bool) -> Vec<u8> {
    let mut bits = Vec::new();
    let push = |bits: &mut Vec<u8>, v: u32, n: usize| {
        for i in (0..n).rev() {
            bits.push(((v >> i) & 1) as u8);
        }
    };
    let ue = |bits: &mut Vec<u8>, v: u32| {
        let n = 32 - (v + 1).leading_zeros();
        bits.extend(std::iter::repeat_n(0, (n - 1) as usize));
        push(bits, v + 1, n as usize);
    };
    for v in [0, 0, 0, 0, 1] {
        ue(&mut bits, v);
    }
    bits.push(0);
    ue(&mut bits, 19);
    ue(&mut bits, 11);
    bits.extend([1, 1, 1]);
    for v in [0, 0, 0, 6] {
        ue(&mut bits, v);
    }
    bits.extend([1, 0, 0, u8::from(signal)]);
    if signal {
        push(&mut bits, 5, 3);
        bits.push(u8::from(full));
        bits.push(u8::from(description));
        if description {
            for v in [p, t, m] {
                push(&mut bits, u32::from(v), 8);
            }
        }
    }
    bits.extend([0, 0, 0, 0, 0, 0, 1]);
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let mut out = vec![0x67, 66, 0xc0, 31];
    let mut zeros = 0;
    for chunk in bits.chunks_exact(8) {
        let v = chunk.iter().fold(0, |v, b| v * 2 + b);
        if zeros == 2 && v <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(v);
        zeros = if v == 0 { zeros + 1 } else { 0 };
    }
    out
}
#[test]
fn actual_web_sps_and_supported_explicit_tags_have_exact_color_facts() {
    let before = ACTUAL.to_vec();
    assert_eq!(sps(ACTUAL), Color::Bt709Full(Transfer::Srgb));
    assert_eq!(ACTUAL, before);
    for (full, matrix, transfer, color) in [
        (true, 1, 13, Color::Bt709Full(Transfer::Srgb)),
        (false, 1, 1, Color::Bt709Limited(Transfer::Bt709)),
        (true, 6, 1, Color::Bt601Full(Transfer::Bt709)),
        (false, 5, 13, Color::Bt601Limited(Transfer::Srgb)),
    ] {
        assert_eq!(sps(&fixture(1, transfer, matrix, full, true, true)), color);
    }
}
#[test]
fn absent_partial_hdr_and_unsupported_source_tags_never_fill_transfer() {
    for (p, t, m, signal, description) in [
        (1, 13, 1, false, false),
        (1, 13, 1, true, false),
        (2, 13, 1, true, true),
        (9, 13, 1, true, true),
        (1, 16, 1, true, true),
        (1, 18, 1, true, true),
        (1, 0, 1, true, true),
        (1, 13, 2, true, true),
    ] {
        assert_eq!(
            sps(&fixture(p, t, m, true, signal, description)),
            Color::Unknown
        );
    }
    assert_eq!(sps(&[0x67, 66, 0, 31]), Color::Unknown);
    let mut bad = ACTUAL.to_vec();
    bad[1] = 100;
    assert_eq!(sps(&bad), Color::Unknown);
    assert_eq!(sps(&vec![0; 4097]), Color::Unknown);
    for cut in 0..14 {
        assert_eq!(sps(&ACTUAL[..cut]), Color::Unknown, "cut={cut}");
    }
}
#[test]
fn actual_mft_missing_transfer_requires_every_other_matching_attribute() {
    let _runtime = super::super::Runtime::new().unwrap();
    let m = unsafe { MFCreateMediaType() }.unwrap();
    for (key, value) in [
        (MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32),
        (MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32),
        (MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_0_255.0 as u32),
    ] {
        unsafe { m.SetUINT32(&key, value) }.unwrap();
    }
    let source = Color::Bt709Full(Transfer::Srgb);
    assert_eq!(resolve(Color::Unknown, missing(&m), source), source);
    // B42: the decoder's own output type defaults the omitted transfer to
    // BT.709; the explicit matching SPS fact must still win.
    assert_eq!(Color::from_media_type(&m), Color::Bt709Full(Transfer::Bt709));
    assert_eq!(
        resolve(Color::from_media_type(&m), missing(&m), source),
        source
    );
    // Without explicit SPS facts the output type stays as it was.
    assert_eq!(
        resolve(Color::from_media_type(&m), missing(&m), Color::Unknown),
        Color::Bt709Full(Transfer::Bt709)
    );
    assert_eq!(
        resolve(Color::Unknown, missing(&m), Color::Unknown),
        Color::Unknown
    );
    assert_eq!(
        resolve(
            Color::Unknown,
            missing(&m),
            Color::Bt709Limited(Transfer::Srgb)
        ),
        Color::Unknown
    );
    assert_eq!(
        resolve(
            Color::Unknown,
            missing(&m),
            Color::Bt601Full(Transfer::Srgb)
        ),
        Color::Unknown
    );
    for key in [
        MF_MT_VIDEO_PRIMARIES,
        MF_MT_YUV_MATRIX,
        MF_MT_VIDEO_NOMINAL_RANGE,
    ] {
        let value = unsafe { m.GetUINT32(&key) }.unwrap();
        unsafe { m.DeleteItem(&key) }.unwrap();
        assert_eq!(missing(&m), None);
        unsafe { m.SetUINT32(&key, value) }.unwrap();
    }
    for t in [
        0,
        MFVideoTransFunc_2084.0 as u32,
        MFVideoTransFunc_HLG.0 as u32,
        MFVideoTransFunc_sRGB.0 as u32,
    ] {
        unsafe { m.SetUINT32(&MF_MT_TRANSFER_FUNCTION, t) }.unwrap();
        assert_eq!(missing(&m), None);
    }
    unsafe { m.DeleteItem(&MF_MT_TRANSFER_FUNCTION) }.unwrap();
    unsafe { m.SetString(&MF_MT_TRANSFER_FUNCTION, ::windows::core::w!("wrong type")) }.unwrap();
    assert_eq!(missing(&m), None);
    assert_eq!(
        resolve(Color::Bt709Limited(Transfer::Bt709), None, source),
        Color::Bt709Limited(Transfer::Bt709)
    );
}
#[test]
fn color_is_bound_to_accepted_output_token_including_skipped_and_late_frames() {
    let mut p = Sources::default();
    let a = Color::Bt709Full(Transfer::Srgb);
    let b = Color::Bt601Limited(Transfer::Bt709);
    assert_eq!(p.current(), Color::Unknown);
    assert!(p.output(0).is_err());
    p.accepted(0, a).unwrap();
    p.accepted(1, b).unwrap();
    p.accepted(2, Color::Unknown).unwrap();
    assert_eq!(p.output(2).unwrap(), Color::Unknown);
    assert_eq!(p.output(0).unwrap(), a);
    assert_eq!(p.output(1).unwrap(), b);
    assert!(p.output(1).is_err());
    assert_eq!(p.current(), Color::Unknown);
    assert!(p.pending.is_empty());
}
#[test]
fn color_association_bound_and_rejected_duplicate_do_not_replace_current_source() {
    let mut p = Sources::default();
    let a = Color::Bt709Full(Transfer::Srgb);
    for token in 0..16 {
        p.accepted(token, a).unwrap();
    }
    assert!(p.accepted(16, Color::Unknown).is_err());
    assert!(p.accepted(0, Color::Unknown).is_err());
    assert_eq!(p.current(), a);
    assert_eq!(p.pending.len(), 16);
    assert_eq!(p.output(7).unwrap(), a);
    p.accepted(16, Color::Unknown).unwrap();
    assert_eq!(p.output(16).unwrap(), Color::Unknown);
    assert_eq!(p.output(0).unwrap(), a);
}
#[test]
fn lenient_display_color_accepts_601_primaries_and_omitted_tags_but_not_explicit_other_facts() {
    // Paul 02.12.: browser cameras showed in black and white on Windows.
    let _runtime = super::super::Runtime::new().unwrap();
    let typed = |pairs: &[(windows_core::GUID, u32)]| {
        let m = unsafe { MFCreateMediaType() }.unwrap();
        for (key, value) in pairs {
            unsafe { m.SetUINT32(key, *value) }.unwrap();
        }
        m
    };
    assert_eq!(
        lenient(&typed(&[]), Color::Unknown),
        Color::Bt709Limited(Transfer::Bt709)
    );
    let smpte = typed(&[
        (MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_SMPTE170M.0 as u32),
        (MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT601.0 as u32),
        (MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32),
    ]);
    assert_eq!(Color::from_media_type(&smpte), Color::Unknown);
    assert_eq!(
        lenient(&smpte, Color::Unknown),
        Color::Bt601Limited(Transfer::Bt709)
    );
    let sps_wins = Color::Bt709Full(Transfer::Srgb);
    assert_eq!(lenient(&smpte, sps_wins), sps_wins);
    let hdr = typed(&[(MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT2020.0 as u32)]);
    assert_eq!(lenient(&hdr, Color::Unknown), Color::Unknown);
}
