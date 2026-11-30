use super::*;
fn origin(kind: Kind, t: u64) -> Origin {
    Origin {
        kind,
        qpc_100ns: 10_000_000 + t as i64 * 10,
        source_us: t,
    }
}
fn packet(at: u64, duration: u32, key: bool) -> Packet {
    Packet {
        timestamp_us: at,
        duration_us: duration,
        key,
        bytes: vec![0, 0, 0, 2, if key { 0x65 } else { 0x41 }, 0x80],
    }
}
#[test]
fn holds_keep_original_source_and_request_keys_by_time() {
    let mut mux = Mux::default();
    let o = origin(Kind::Held, 900_000);
    let mut keys = Vec::new();
    for i in 0..9 {
        let at = 1_000_000 + i * 500_000;
        let key = mux.accept(at, 500_000, o).unwrap();
        if key {
            keys.push(at);
        }
        let p = mux.packet(packet(at, 500_000, key)).unwrap();
        assert!(p.bytes.len() > 46);
        assert_eq!(
            &p.bytes[p.bytes.len() - 6..],
            &[0, 0, 0, 2, if key { 0x65 } else { 0x41 }, 0x80]
        );
    }
    assert_eq!(keys, vec![1_000_000, 3_000_000, 5_000_000]);
    assert!(mux.empty());
}
#[test]
fn wrong_hold_source_duplicate_capture_missing_key_and_pts_are_rejected() {
    let mut m = Mux::default();
    m.accept(0, 500_000, origin(Kind::Captured, 0)).unwrap();
    assert!(m.packet(packet(0, 500_000, false)).is_err());
    let mut m = Mux::default();
    m.accept(0, 500_000, origin(Kind::Captured, 0)).unwrap();
    m.packet(packet(0, 500_000, true)).unwrap();
    assert!(m.accept(500_000, 500_000, origin(Kind::Held, 1)).is_err());
    assert!(m.accept(0, 500_000, origin(Kind::Captured, 0)).is_err());
    let mut m = Mux::default();
    m.accept(0, 500_000, origin(Kind::Captured, 0)).unwrap();
    assert!(m.packet(packet(1, 500_000, true)).is_err());
}
#[test]
fn descriptor_budget_and_source_kind_duration_validation_stay_bounded() {
    let mut m = Mux::default();
    for i in 0..16 {
        m.accept(
            i * 500_000,
            500_000,
            origin(if i == 0 { Kind::Captured } else { Kind::Held }, 0),
        )
        .unwrap();
    }
    assert!(matches!(
        m.accept(8_000_000, 500_000, origin(Kind::Held, 0)),
        Err(video_encoder::Error::Limit)
    ));
    assert!(origin(Kind::Captured, 1).validate(2, 1).is_err());
    assert!(origin(Kind::Held, 1).validate(1, 1).is_err());
    assert!(origin(Kind::Captured, 0).validate(0, 500_001).is_err());
}
#[test]
fn native_delimiter_and_native_sei_stay_before_provenance_and_vcl() {
    let prefix = [0, 0, 0, 2, 9, 0xf0, 0, 0, 0, 4, 6, 0, 0, 0x80];
    let mut p = packet(0, 500_000, true);
    let vcl = p.bytes.clone();
    p.bytes = [prefix.as_slice(), vcl.as_slice()].concat();
    let mut m = Mux::default();
    m.accept(0, 500_000, origin(Kind::Captured, 0)).unwrap();
    let p = m.packet(p).unwrap();
    assert!(p.bytes.starts_with(&prefix));
    assert_eq!(p.bytes[prefix.len() + 4] & 31, 6);
    assert!(p.bytes.ends_with(&vcl));
    let mut m = Mux::default();
    m.accept(0, 1, origin(Kind::Captured, 0)).unwrap();
    let mut malformed = packet(0, 1, true);
    malformed.bytes = vec![0, 0, 0, 12, 9, 0xf0];
    assert!(matches!(
        m.packet(malformed),
        Err(video_encoder::Error::Bitstream)
    ));
}
#[test]
#[ignore = "Replays only prepared own synthetic AVC units; no capture/encoder/device is opened."]
fn replays_existing_own_static_access_units_byte_for_byte() {
    use std::{fs, io::Write};
    let file = std::path::PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_AU_REPLAY").unwrap());
    let dir = file.parent().unwrap();
    assert_eq!(
        fs::canonicalize(dir.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        dir.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screen-cadence-replay-")
    );
    let b = fs::read(&file).unwrap();
    assert!(b.len() < 1_048_576);
    assert_eq!(&b[..6], b"LTSAU1");
    let count = u32::from_le_bytes(b[8..12].try_into().unwrap());
    assert_eq!(count, 27);
    let mut p = 12usize;
    let mut mux = Mux::default();
    for _ in 0..count {
        let at = u64::from_le_bytes(b[p..p + 8].try_into().unwrap());
        let duration = u32::from_le_bytes(b[p + 8..p + 12].try_into().unwrap());
        let key = b[p + 12] == 1;
        let kind = if b[p + 13] == 0 {
            Kind::Captured
        } else {
            assert_eq!(b[p + 13], 1);
            Kind::Held
        };
        let qpc = i64::from_le_bytes(b[p + 14..p + 22].try_into().unwrap());
        let source = u64::from_le_bytes(b[p + 22..p + 30].try_into().unwrap());
        let raw_len = u32::from_le_bytes(b[p + 30..p + 34].try_into().unwrap()) as usize;
        let expected_len = u32::from_le_bytes(b[p + 34..p + 38].try_into().unwrap()) as usize;
        p += 38;
        let bytes = b[p..p + raw_len].to_vec();
        p += raw_len;
        let requested = mux
            .accept(
                at,
                duration,
                Origin {
                    kind,
                    qpc_100ns: qpc,
                    source_us: source,
                },
            )
            .unwrap();
        assert!(!requested || key);
        let actual = mux
            .packet(Packet {
                timestamp_us: at,
                duration_us: duration,
                key,
                bytes,
            })
            .unwrap();
        assert_eq!(actual.bytes, b[p..p + expected_len]);
        p += expected_len;
    }
    assert_eq!(p, b.len());
    assert!(mux.empty());
    let mut result = fs::File::create_new(dir.join("result.json")).unwrap();
    result.write_all(b"{\"exactPackets\":27,\"productionMux\":true,\"captureEncoderAndDecoderNotRepeated\":true}\n").unwrap();
    result.sync_all().unwrap();
}
