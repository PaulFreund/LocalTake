//! Regression input captured from the normal Android C2 encoder in turn437 A4.
use super::*;
const SPS: &[u8] = &[
    0x67, 0x42, 0xc0, 0x29, 0x8d, 0x68, 0x34, 0x2f, 0xe4, 0x96, 0x42, 0x02, 0x02, 0x02, 0x0f, 0x08,
    0x84, 0x6a,
];
const PPS: &[u8] = &[0x68, 0xce, 0x01, 0xa8, 0x35, 0xc8];
fn settings() -> Settings {
    Settings {
        width: 202,
        height: 360,
        rate_num: 15,
        rate_den: 1,
        bitrate: 750_000,
    }
}
fn header(sps: &[u8]) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 1];
    out.extend_from_slice(sps);
    out.extend_from_slice(&[0, 0, 0, 1]);
    out.extend_from_slice(PPS);
    out
}
#[test]
fn actual_android_c2_sps_gains_confirmed_chroma_without_level_or_packet_rewrite() {
    assert_eq!(confirm(SPS, settings()), Err(Error::Bitstream));
    let mut config = super::super::Config::from_annex_b(&header(SPS)).unwrap();
    config.signal_screen(settings()).unwrap();
    let avcc = config.description();
    let size = u16::from_be_bytes([avcc[6], avcc[7]]) as usize;
    let signaled = &avcc[8..8 + size];
    confirm(signaled, settings()).unwrap();
    assert_eq!(&signaled[..4], &SPS[..4]);
    assert_eq!(
        avcc[3], 41,
        "signaling must never downgrade the encoder level"
    );
    assert_eq!(signal(signaled, settings()).unwrap(), signaled);
    assert_eq!(
        config.sps, SPS,
        "raw encoder SPS remains the packet boundary"
    );
    let mut packet = header(SPS);
    packet.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x80]);
    assert_eq!(
        config.packet(&packet).unwrap(),
        (vec![0, 0, 0, 2, 0x65, 0x80], true)
    );
}
#[test]
fn actual_android_c2_explicit_wrong_primaries_are_not_repaired() {
    let mut contradictory = SPS.to_vec();
    contradictory[11] = 0x12; // Actual BT.709 primary 1 becomes explicit primary 9.
    assert_eq!(signal(&contradictory, settings()), Err(Error::Bitstream));
    let mut config = super::super::Config::from_annex_b(&header(&contradictory)).unwrap();
    let before = config.description().to_vec();
    assert_eq!(config.signal_screen(settings()), Err(Error::Bitstream));
    assert_eq!(config.description(), before);
}
#[test]
fn actual_android_c2_crop_must_match_the_controlled_input() {
    let mut wrong = settings();
    wrong.width = 200;
    assert_eq!(signal(SPS, wrong), Err(Error::Bitstream));
    let signaled = signal(SPS, settings()).unwrap();
    assert_eq!(confirm(&signaled, wrong), Err(Error::Bitstream));
}
