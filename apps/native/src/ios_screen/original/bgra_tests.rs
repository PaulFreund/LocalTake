//! Actual owned port, converter, take-bound input and structural codec. Color
//! goldens/SEI parsing are independent; no SDK or acquisition mapping is faked.
use super::{input::Input, picture::Converter};
use crate::ios_screen::frames::{
    bgra::{
        Storage,
        tests::{Owned, PLAN, meta, submit},
    },
    ordered::Port,
};
use crate::video_encoder::{Settings, Time, macos::ios_screen::original::fixture::Factory};
fn settings(exif: u8) -> Settings {
    Settings {
        width: if exif <= 4 { 16 } else { 32 },
        height: if exif <= 4 { 32 } else { 16 },
        rate_num: 30,
        rate_den: 1,
        bitrate: 750_000,
    }
}
#[test]
fn opaque_bgra_colors_convert_before_all_eight_exif_transforms() {
    let order = [
        [0, 1, 2, 3],
        [1, 0, 3, 2],
        [3, 2, 1, 0],
        [2, 3, 0, 1],
        [0, 2, 1, 3],
        [2, 0, 3, 1],
        [3, 1, 2, 0],
        [1, 3, 0, 2],
    ];
    for exif in 1..=8 {
        let port = Port::timed_bgra(PLAN).unwrap();
        let p = Owned::new();
        let m = meta(1, exif);
        assert_eq!(submit(&port, &p, m), Ok(true));
        port.stop();
        let frame = port.take().unwrap();
        let mut converter = Converter::new(settings(exif)).unwrap();
        let picture = converter.convert(&frame).unwrap();
        let w = picture.settings().width as usize;
        let h = picture.settings().height as usize;
        assert_eq!(picture.source_storage(), Storage::BgraSrgb);
        assert_eq!(picture.source_meta().pts, m.pts);
        assert_eq!(picture.bytes().len(), 768);
        assert_eq!(picture.source_plan(), PLAN);
        for (i, (y, uv)) in [
            (0, 512),
            (w - 1, 512 + w - 2),
            ((h - 1) * w, 512 + (h / 2 - 1) * w),
            (w * h - 1, 766),
        ]
        .into_iter()
        .enumerate()
        {
            let c = order[exif as usize - 1][i];
            assert_eq!(picture.bytes()[y], [16, 235, 63, 32][c]);
            assert_eq!(
                &picture.bytes()[uv..uv + 2],
                &[[128, 128], [128, 128], [102, 240], [240, 118]][c]
            );
        }
        drop(picture);
        drop(frame);
        assert_eq!(port.completion(), Ok(true));
    }
}
#[test]
fn srgb_midtones_are_transfer_converted_with_independent_luma_reference() {
    for gray in [10u8, 32, 64, 128, 192] {
        let port = Port::timed_bgra(PLAN).unwrap();
        let mut p = Owned::new();
        for y in 0..32 {
            for x in 0..16 {
                p.bytes[y * 72 + x * 4..y * 72 + x * 4 + 4]
                    .copy_from_slice(&[gray, gray, gray, 255]);
            }
        }
        submit(&port, &p, meta(1, 1)).unwrap();
        port.stop();
        let frame = port.take().unwrap();
        let mut converter = Converter::new(settings(1)).unwrap();
        let picture = converter.convert(&frame).unwrap();
        let s = f64::from(gray) / 255.;
        let linear = if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        };
        let rec709 = if linear < 0.018 {
            4.5 * linear
        } else {
            1.099 * linear.powf(0.45) - 0.099
        };
        let expected = (16. + 219. * rec709).round() as u8;
        assert!(picture.bytes()[..512].iter().all(|n| *n == expected));
        assert!(picture.bytes()[512..].iter().all(|n| *n == 128));
        assert_ne!(expected, (16. + 219. * s).round() as u8);
    }
}
#[test]
fn structural_encoder_keeps_bgra_conversion_facts_and_zero_qualification_in_v2_sei() {
    let (_clock, prepared, start, _stop) = crate::media_take::tests::plans();
    let port = Port::timed_bgra(PLAN).unwrap();
    let p = Owned::new();
    let m = meta(1, 1);
    submit(&port, &p, m).unwrap();
    let frame = port.take().unwrap();
    port.stop();
    let mut input = Input::new(prepared, settings(1), port.source()).unwrap();
    input.start(start.clone()).unwrap();
    let sample = input
        .frame(
            &frame,
            Time {
                timestamp_us: (start.local_start_ms() * 1000.).round() as u64,
                duration_us: 33_333,
            },
        )
        .unwrap();
    let factory = Factory::default();
    let mut encoder = factory.create(settings(1)).unwrap();
    encoder.prime().unwrap();
    let mut packets = Vec::new();
    encoder
        .push_sample(&sample, &mut |packet| {
            packets.push(packet);
            Ok(())
        })
        .unwrap();
    encoder
        .finish(&mut |packet| {
            packets.push(packet);
            Ok(())
        })
        .unwrap();
    let packet = &packets[0];
    let mut at = 0;
    let mut payload = None;
    while at < packet.bytes.len() {
        let n = u32::from_be_bytes(packet.bytes[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        let nal = &packet.bytes[at..at + n];
        at += n;
        if nal[0] & 31 == 6 {
            let mut rbsp = Vec::new();
            let mut i = 1;
            while i < nal.len() {
                if i >= 3 && nal[i] == 3 && nal[i - 1] == 0 && nal[i - 2] == 0 {
                    i += 1;
                    continue;
                }
                rbsp.push(nal[i]);
                i += 1;
            }
            assert_eq!(rbsp[0], 5);
            assert_eq!(rbsp[1], 235);
            payload = Some(rbsp[2..237].to_vec());
        }
    }
    let payload = payload.unwrap();
    assert_eq!(payload.len(), 235);
    assert_eq!(payload[16], 2);
    assert_eq!(payload[17], 0);
    assert_eq!(&payload[229..233], b"BGRA");
    assert_eq!(&payload[233..], &[1, 1]);
    assert_eq!(factory.0.lock().unwrap().inputs[0].2.len(), 768);
    assert_eq!(factory.0.lock().unwrap().inputs[0].2[0], 16);
    drop(sample);
    drop(frame);
    assert_eq!(port.completion(), Ok(true));
}
