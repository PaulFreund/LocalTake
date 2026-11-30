//! Read actual WebRTC H264 bytes and inspect the unmodified Windows decoder.
use super::*;
use crate::video_display::Decoder as _;
use serde_json::{Value, json};
use std::{fs, path::PathBuf, time::Instant};

fn media(media: &IMFMediaType) -> Value {
    json!({
        "primaries":unsafe{media.GetUINT32(&MF_MT_VIDEO_PRIMARIES)}.ok(),
        "transfer":unsafe{media.GetUINT32(&MF_MT_TRANSFER_FUNCTION)}.ok(),
        "matrix":unsafe{media.GetUINT32(&MF_MT_YUV_MATRIX)}.ok(),
        "range":unsafe{media.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE)}.ok(),
        "chromaSiting":unsafe{media.GetUINT32(&MF_MT_VIDEO_CHROMA_SITING)}.ok(),
        "size":unsafe{media.GetUINT64(&MF_MT_FRAME_SIZE)}.ok(),
        "admittedColor":format!("{:?}",Color::from_media_type(media))
    })
}
fn replay(case: &Value) -> Value {
    let units = case["units"].as_array().unwrap();
    assert!((8..=32).contains(&units.len()));
    let mut decoder = Decoder::new().unwrap();
    let mut frames = Vec::new();
    let mut configurations = Vec::new();
    for unit in units {
        let bytes: Vec<u8> = serde_json::from_value(unit["data"].clone()).unwrap();
        assert!(!bytes.is_empty() && bytes.len() <= port::MAX_UNIT);
        for nal in video_encoder::nals(&bytes).unwrap() {
            if nal[0] & 31 == 7 {
                let dimensions = localtake_native_core::h264_receive::dimensions(nal).unwrap();
                assert_eq!(dimensions, (320, 180));
                if !configurations
                    .iter()
                    .any(|s: &Value| s["bytes"] == json!(nal))
                {
                    configurations
                        .push(json!({"bytes":nal,"width":dimensions.0,"height":dimensions.1}));
                }
            }
        }
        let unit = port::Unit {
            timestamp: u32::try_from(unit["timestamp"].as_u64().unwrap()).unwrap(),
            key: unit["key"].as_bool().unwrap(),
            sender_time: None,
            received: Instant::now(),
            bytes,
        };
        if let Some(frame) = decoder.decode(&unit, true).unwrap() {
            assert_eq!((frame.width, frame.height), (320, 180));
            assert_eq!(frame.rgb.len(), 320 * 180 * 3);
            let format = decoder.format.unwrap();
            let color = color::resolve(
                format.color,
                format.missing_transfer,
                decoder.colors.current(),
            );
            assert_eq!(frame.monochrome, color == Color::Unknown);
            if frame.monochrome {
                assert!(
                    frame
                        .rgb
                        .chunks_exact(3)
                        .all(|p| p[0] == p[1] && p[1] == p[2])
                );
            }
            let at = ((frame.height / 4 * frame.width + frame.width / 4) * 3) as usize;
            assert!(
                !frame.monochrome,
                "Explicit Web SPS recovers omitted MFT transfer"
            );
            let expected: Vec<u8> = serde_json::from_value(case["rgb"].clone()).unwrap();
            assert!(
                frame.rgb[at..at + 3]
                    .iter()
                    .zip(expected)
                    .all(|(v, e)| v.abs_diff(e) <= 8),
                "Native decoded color matches generated source"
            );
            let current =
                media(&unsafe { decoder.transform.GetOutputCurrentType(decoder.output) }.unwrap());
            let input =
                media(&unsafe { decoder.transform.GetInputCurrentType(decoder.input) }.unwrap());
            frames.push(json!({"timestamp":frame.timing.unwrap().timestamp,"pixel":&frame.rgb[at..at+3],"monochrome":frame.monochrome,"cachedColor":format!("{color:?}"),"actualOutputType":current,"actualInputType":input}));
        }
    }
    assert!(frames.len() >= 6);
    assert!(!configurations.is_empty());
    let current = unsafe { decoder.transform.GetOutputCurrentType(decoder.output) }.unwrap();
    let available = unsafe { decoder.transform.GetOutputAvailableType(decoder.output, 0) }.unwrap();
    let result = json!({"label":case["label"],"units":units.len(),"frames":frames,"configurations":configurations,"actualCurrentOutput":media(&current),"actualAvailableOutput":media(&available),"normalDecoderPath":true,"missingTransferRecoveredFromExplicitMatchingSps":true});
    drop((current, available, decoder));
    result
}

#[test]
#[ignore = "Explicit owned Edge WebRTC color evidence; generated canvases and fresh loopback profile only."]
fn actual_web_rtc_h264_output_color_metadata() {
    let root = PathBuf::from(
        std::env::var_os("LOCALTAKE_WEB_COLOR_ROOT").expect("Fresh owned fixture root"),
    );
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("web-color-runtime-")
    );
    let path = root.join("web-input.json");
    let meta = fs::symlink_metadata(&path).unwrap();
    assert!(meta.is_file() && !meta.is_symlink() && meta.len() < 8 * 1024 * 1024);
    let input: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let cases = input["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    let proof = json!({"cases":cases.iter().map(replay).collect::<Vec<_>>(),"actualMicrosoftSoftwareH264Decoder":true,"onlyMissingTransferRecoveredFromExplicitMatchingSps":true,"noCaptureDevicesNoOriginalsNoPhysicalOutput":true});
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("native-proof.json"))
        .unwrap();
    use std::io::Write;
    out.write_all(&serde_json::to_vec_pretty(&proof).unwrap())
        .unwrap();
    out.sync_all().unwrap();
}

/// B42 (27.11.): units recorded by the room pair test (`received-units.bin`:
/// u8 key flag, u32 LE length, Annex B unit) through the real decoder, with
/// the MFT's reported color facts and the color actually used.
#[test]
#[ignore = "Explicit replay of a recorded synthetic room stream (LOCALTAKE_REPLAY_UNITS)."]
fn recorded_room_stream_color() {
    let path = PathBuf::from(std::env::var_os("LOCALTAKE_REPLAY_UNITS").expect("units file"));
    let raw = fs::read(&path).unwrap();
    let (mut at, mut units) = (0, Vec::new());
    while at + 5 <= raw.len() {
        let n = u32::from_le_bytes(raw[at + 1..at + 5].try_into().unwrap()) as usize;
        units.push((raw[at] == 1, raw[at + 5..at + 5 + n].to_vec()));
        at += 5 + n;
    }
    let mut decoder = Decoder::new().unwrap();
    let mut frames = Vec::new();
    for (i, (key, bytes)) in units.into_iter().enumerate() {
        let unit = port::Unit {
            timestamp: i as u32 * 3000,
            key,
            sender_time: None,
            received: Instant::now(),
            bytes,
        };
        if let Some(frame) = decoder.decode(&unit, true).unwrap() {
            if frames.len() < 3 {
                let format = decoder.format.unwrap();
                let current =
                    media(&unsafe { decoder.transform.GetOutputCurrentType(decoder.output) }.unwrap());
                let (mut sum, n) = ([0u64; 3], frame.rgb.len() as u64 / 3);
                for p in frame.rgb.chunks_exact(3) {
                    for c in 0..3 {
                        sum[c] += u64::from(p[c]);
                    }
                }
                frames.push(json!({"size":[frame.width,frame.height],
                    "outputColor":format!("{:?}",format.color),
                    "missingTransfer":format!("{:?}",format.missing_transfer),
                    "spsColor":format!("{:?}",decoder.colors.current()),
                    "resolved":format!("{:?}",color::resolve(format.color,format.missing_transfer,decoder.colors.current())),
                    "meanChannels":sum.map(|s| s / n.max(1)),"actualOutputType":current}));
            }
        }
    }
    println!("{}", serde_json::to_string_pretty(&frames).unwrap());
    assert!(!frames.is_empty());
}

mod transition_tests;
