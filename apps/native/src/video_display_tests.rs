use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
#[tokio::test]
async fn repeated_dependency_loss_cannot_bypass_source_display_pacing() {
    struct Observed(Arc<AtomicUsize>, Arc<Mutex<Vec<Instant>>>);
    impl Decoder for Observed {
        fn decode(&mut self, _: &port::Unit, display: bool) -> Result<Option<Frame>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(display.then(|| {
                self.1.lock().unwrap().push(Instant::now());
                Frame {
                    width: 16,
                    height: 16,
                    rgb: vec![80; 768],
                    monochrome: true,
                    timing: None,
                    presentation: None,
                }
            }))
        }
    }
    let decoded = Arc::new(AtomicUsize::new(0));
    let times = Arc::new(Mutex::new(Vec::new()));
    let (d, t) = (decoded.clone(), times.clone());
    let audio = crate::playback::factory_with(Default::default(), Arc::new(|_| panic!("muted")));
    let mut p = attach_with(
        audio,
        Default::default(),
        Arc::new(move || Ok(Box::new(Observed(d.clone(), t.clone())))),
    )();
    let source = p.video.source(Uuid::new_v4()).unwrap();
    for i in 0..12 {
        source.lost();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !source.submit(
                0,
                port::Unit {
                    timestamp: i * 3000,
                    sender_time: None,
                    key: true,
                    received: Instant::now(),
                    bytes: vec![1],
                },
            ) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            while decoded.load(Ordering::SeqCst) < i as usize + 1 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    p.close().await.unwrap();
    let frames = times.lock().unwrap();
    assert!(frames.len() >= 2);
    // At most one interval of credit: any three conversions span at least
    // one full interval, so the average stays at the pacing rate.
    assert!(
        frames
            .windows(3)
            .all(|w| w[2].duration_since(w[0]) >= DISPLAY_INTERVAL - Duration::from_millis(1)),
        "{frames:?}"
    );
    let span = frames.last().unwrap().duration_since(frames[0]);
    assert!(
        frames.len() as u128 <= span.as_millis() / DISPLAY_INTERVAL.as_millis() + 2,
        "{frames:?}"
    );
}
struct Synthetic(Arc<AtomicUsize>);
impl Decoder for Synthetic {
    fn decode(&mut self, _: &port::Unit, display: bool) -> Result<Option<Frame>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(display.then(|| Frame {
            width: 16,
            height: 16,
            rgb: vec![80; 16 * 16 * 3],
            monochrome: true,
            timing: None,
            presentation: None,
        }))
    }
}
#[tokio::test]
async fn three_decoders_pause_recover_and_close_before_binding_release() {
    let controls = Controls::default();
    let audio =
        crate::playback::factory_with(Default::default(), Arc::new(|_| panic!("muted output")));
    let count = Arc::new(AtomicUsize::new(0));
    let got = count.clone();
    let mut p = attach_with(
        audio,
        controls.clone(),
        Arc::new(move || Ok(Box::new(Synthetic(got.clone())))),
    )();
    let sources: Vec<_> = (0..3)
        .map(|_| p.video.source(Uuid::new_v4()).unwrap())
        .collect();
    let unit = || port::Unit {
        timestamp: 0,
        sender_time: None,
        key: true,
        received: Instant::now(),
        bytes: vec![1],
    };
    for s in &sources {
        assert!(s.submit(0, unit()));
    }
    tokio::time::timeout(Duration::from_secs(5), async {
        while p
            .video
            .state()
            .rows
            .iter()
            .filter(|r| r.frame.is_some())
            .count()
            != 3
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 3);
    controls.toggle();
    controls.toggle();
    let rev = p.video.state().revision;
    assert!(p.video.state().rows.iter().all(|r| r.frame.is_none()));
    for s in &sources {
        tokio::time::timeout(Duration::from_secs(5), async {
            // Busy consumers deliberately cause a nonblocking producer drop.
            // Retry the synthetic IDR until this test has an accepted input.
            while !s.submit(rev, unit()) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }
    tokio::time::timeout(Duration::from_secs(5), async {
        while count.load(Ordering::SeqCst) < 6 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    controls.shutdown();
    controls.toggle();
    assert!(!p.video.state().enabled);
    p.close().await.unwrap();
    assert!(controls.state().is_none());
}
#[test]
fn parameter_sets_take_sps_and_pps_with_three_and_four_byte_start_codes() {
    let unit = [
        0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 9, 9,
    ];
    assert_eq!(
        parameter_sets(&unit),
        [0, 0, 0, 3, 0x67, 1, 2, 0, 0, 0, 2, 0x68, 3]
    );
    assert!(parameter_sets(&[0, 0, 0, 1, 0x65, 9]).is_empty());
}
#[tokio::test]
async fn keyframes_with_unchanged_parameters_keep_the_decoder() {
    let opened = Arc::new(AtomicUsize::new(0));
    let count = Arc::new(AtomicUsize::new(0));
    let (o, c) = (opened.clone(), count.clone());
    let audio = crate::playback::factory_with(Default::default(), Arc::new(|_| panic!("muted")));
    let mut p = attach_with(
        audio,
        Default::default(),
        Arc::new(move || {
            o.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Synthetic(c.clone())))
        }),
    )();
    let source = p.video.source(Uuid::new_v4()).unwrap();
    let key = |sps: u8, at: u32| port::Unit {
        timestamp: at,
        sender_time: None,
        key: true,
        received: Instant::now(),
        bytes: vec![0, 0, 0, 1, 0x67, sps, 0, 0, 0, 1, 0x68, 1, 0, 0, 0, 1, 0x65, 2],
    };
    for (i, sps) in [7u8, 7, 7, 8].into_iter().enumerate() {
        tokio::time::timeout(Duration::from_secs(5), async {
            while !source.submit(0, key(sps, i as u32 * 3000)) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            while count.load(Ordering::SeqCst) < i + 1 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }
    p.close().await.unwrap();
    // Three keyframes with the same SPS/PPS share one decoder; a changed SPS opens one more.
    assert_eq!(opened.load(Ordering::SeqCst), 2);
}
#[tokio::test]
async fn stale_decode_after_pause_is_rejected_and_close_waits_for_actual_drop() {
    struct Held {
        gate: Arc<(Mutex<bool>, std::sync::Condvar)>,
        entered: Arc<AtomicUsize>,
        drops: Arc<AtomicUsize>,
    }
    impl Decoder for Held {
        fn decode(&mut self, _: &port::Unit, _: bool) -> Result<Option<Frame>> {
            self.entered.store(1, Ordering::SeqCst);
            let (lock, wake) = &*self.gate;
            let mut open = lock.lock().unwrap();
            while !*open {
                open = wake.wait(open).unwrap();
            }
            Ok(Some(Frame {
                width: 16,
                height: 16,
                rgb: vec![80; 768],
                monochrome: true,
                timing: None,
                presentation: None,
            }))
        }
    }
    impl Drop for Held {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }
    struct Release(Arc<(Mutex<bool>, std::sync::Condvar)>);
    impl Drop for Release {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap() = true;
            self.0.1.notify_all();
        }
    }
    let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let _release = Release(gate.clone());
    let entered = Arc::new(AtomicUsize::new(0));
    let drops = Arc::new(AtomicUsize::new(0));
    let controls = Controls::default();
    let audio = crate::playback::factory_with(Default::default(), Arc::new(|_| panic!("muted")));
    let (g, e, d) = (gate.clone(), entered.clone(), drops.clone());
    let mut p = attach_with(
        audio,
        controls.clone(),
        Arc::new(move || {
            Ok(Box::new(Held {
                gate: g.clone(),
                entered: e.clone(),
                drops: d.clone(),
            }))
        }),
    )();
    let s = p.video.source(Uuid::new_v4()).unwrap();
    s.submit(
        0,
        port::Unit {
            timestamp: 0,
            sender_time: None,
            key: true,
            received: Instant::now(),
            bytes: vec![1],
        },
    );
    tokio::time::timeout(Duration::from_secs(5), async {
        while entered.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    controls.toggle();
    controls.toggle();
    assert!(
        tokio::time::timeout(Duration::from_millis(30), p.close())
            .await
            .is_err()
    );
    assert!(
        controls.state().is_some()
            && drops.load(Ordering::SeqCst) == 0
            && p.video.state().rows.is_empty()
    );
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    p.close().await.unwrap();
    assert!(controls.state().is_none());
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

/// Live up to the source quality (25.11.): the actual decoder admits full HD
/// and 4K live pictures and still returns a bounded display picture.
#[cfg(windows)]
#[test]
fn actual_decoder_admits_full_hd_and_4k_live_pictures() {
    use crate::video_encoder::{Settings, windows::Encoder};
    for (w, h) in [(1920u32, 1080u32), (3840, 2160)] {
        let settings = Settings {
            width: w,
            height: h,
            rate_num: 15,
            rate_den: 1,
            bitrate: 8_000_000,
        };
        let mut encoder = Encoder::new(settings).unwrap();
        let config = encoder.description().to_vec();
        let sps_len = u16::from_be_bytes([config[6], config[7]]) as usize;
        let sps = config[8..8 + sps_len].to_vec();
        assert!(localtake_native_core::h264_receive::dimensions(&sps).is_ok(), "{w}x{h}");
        let offset = 9 + sps_len;
        let pps_len = u16::from_be_bytes([config[offset], config[offset + 1]]) as usize;
        let pps = config[offset + 2..offset + 2 + pps_len].to_vec();
        let luma = (w * h) as usize;
        let mut bytes = vec![90; luma];
        bytes.extend(vec![128; luma / 2]);
        let mut encoded = Vec::new();
        for i in 0..4u64 {
            encoder
                .push(
                    &bytes,
                    crate::video_encoder::Time {
                        timestamp_us: i * 66_667,
                        duration_us: 66_667,
                    },
                    &mut |p| {
                        encoded.push(p);
                        Ok(())
                    },
                )
                .unwrap();
        }
        encoder
            .finish(&mut |p| {
                encoded.push(p);
                Ok(())
            })
            .unwrap();
        let mut decoder = windows::Decoder::new().unwrap();
        let mut frames = Vec::new();
        for p in encoded {
            let mut annex = Vec::new();
            if p.key {
                for n in [&sps, &pps] {
                    annex.extend([0, 0, 0, 1]);
                    annex.extend(n.iter());
                }
            }
            let mut at = 0;
            while at < p.bytes.len() {
                let size = u32::from_be_bytes(p.bytes[at..at + 4].try_into().unwrap()) as usize;
                at += 4;
                annex.extend([0, 0, 0, 1]);
                annex.extend(&p.bytes[at..at + size]);
                at += size;
            }
            assert!(annex.len() <= localtake_native_core::incoming_video::MAX_UNIT);
            if let Some(f) = decoder
                .decode(
                    &port::Unit {
                        timestamp: (p.timestamp_us / 66_667) as u32 * 6000,
                        sender_time: None,
                        key: p.key,
                        received: Instant::now(),
                        bytes: annex,
                    },
                    true,
                )
                .unwrap()
            {
                frames.push(f);
            }
        }
        assert!(!frames.is_empty(), "{w}x{h} decoded no picture");
        for f in frames {
            // Bounded display picture, source aspect ratio kept.
            assert!(f.width <= w && f.height <= h);
            assert_eq!(f.rgb.len(), (f.width * f.height * 3) as usize);
            assert!((f.width * 9).abs_diff(f.height * 16) <= 32, "{}x{}", f.width, f.height);
        }
    }
}

#[cfg(windows)]
#[test]
fn actual_microsoft_encoder_decoder_roundtrip_has_bounded_pixels() {
    use crate::video_encoder::{Settings, windows::Encoder};
    let settings = Settings {
        width: 320,
        height: 180,
        rate_num: 30,
        rate_den: 1,
        bitrate: 750_000,
    };
    let mut encoder = Encoder::new(settings).unwrap();
    let config = encoder.description().to_vec();
    let sps_len = u16::from_be_bytes([config[6], config[7]]) as usize;
    let sps = &config[8..8 + sps_len];
    let offset = 9 + sps_len;
    let pps_len = u16::from_be_bytes([config[offset], config[offset + 1]]) as usize;
    let pps = &config[offset + 2..offset + 2 + pps_len];
    let mut encoded = Vec::new();
    let mut bytes = vec![80; 320 * 180];
    bytes.extend(vec![128; 320 * 180 / 2]);
    for i in 0..8 {
        // Distinct luma markers identify the actual picture independently of
        // the decoder's output token, including delayed/reordered output.
        bytes[..320 * 180].fill((40 + 24 * i) as u8);
        encoder
            .push(
                &bytes,
                crate::video_encoder::Time {
                    timestamp_us: i * 33334,
                    duration_us: 33334,
                },
                &mut |p| {
                    encoded.push(p);
                    Ok(())
                },
            )
            .unwrap();
    }
    encoder
        .finish(&mut |p| {
            encoded.push(p);
            Ok(())
        })
        .unwrap();
    let mut decoder = windows::Decoder::new().unwrap();
    let mut frames = Vec::new();
    for p in encoded {
        let mut annex = Vec::new();
        if p.key {
            for n in [sps, pps] {
                annex.extend([0, 0, 0, 1]);
                annex.extend(n);
            }
        }
        let mut offset = 0;
        while offset < p.bytes.len() {
            let size = u32::from_be_bytes(p.bytes[offset..offset + 4].try_into().unwrap()) as usize;
            offset += 4;
            annex.extend([0, 0, 0, 1]);
            annex.extend(&p.bytes[offset..offset + size]);
            offset += size;
        }
        if let Some(f) = decoder
            .decode(
                &port::Unit {
                    timestamp: (u32::MAX - 100)
                        .wrapping_add((p.timestamp_us / 33334) as u32 * 3000),
                    sender_time: None,
                    key: p.key,
                    received: Instant::now(),
                    bytes: annex,
                },
                true,
            )
            .unwrap()
        {
            frames.push(f);
        }
    }
    assert!(frames.len() >= 6);
    let mut seen = std::collections::HashSet::new();
    for f in frames {
        assert_eq!((f.width, f.height), (320, 180));
        assert_eq!(f.rgb.len(), 320 * 180 * 3);
        let mean = f.rgb.iter().map(|v| u64::from(*v)).sum::<u64>() as f64 / f.rgb.len() as f64;
        let timing = f.timing.unwrap();
        let delta = timing.timestamp.wrapping_sub(u32::MAX - 100);
        assert_eq!(delta % 3000, 0);
        let index = delta / 3000;
        assert!(index < 8 && seen.insert(index));
        let luma = f64::from(40 + 24 * index);
        // The encoder declares BT.709 limited. A decoder with incomplete
        // metadata produces diagnostic luma; confirmed color must follow the
        // independent inverse-709 then sRGB display transfer.
        let code = (luma - 16.) / 219.;
        let linear = if code < 0.081 {
            code / 4.5
        } else {
            ((code + 0.099) / 1.099).powf(1. / 0.45)
        };
        let expected = if f.monochrome {
            luma
        } else {
            255. * if linear <= 0.0031308 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1. / 2.4) - 0.055
            }
        };
        assert!(
            (mean - expected).abs() <= 4.,
            "index={index},mean={mean},expected={expected},monochrome={}",
            f.monochrome
        );
        assert!(timing.sender_time.is_none());
    }
}

#[cfg(windows)]
#[tokio::test]
async fn actual_windows_live_keyframe_restores_the_published_picture() {
    use crate::video_encoder::{Packet, Settings, Time, windows::Encoder};

    fn unit(packet: &Packet, config: &[u8]) -> port::Unit {
        let mut bytes = Vec::new();
        if packet.key {
            let sps_len = u16::from_be_bytes(config[6..8].try_into().unwrap()) as usize;
            let pps = 9 + sps_len;
            let pps_len = u16::from_be_bytes(config[pps..pps + 2].try_into().unwrap()) as usize;
            for nal in [&config[8..8 + sps_len], &config[pps + 2..pps + 2 + pps_len]] {
                bytes.extend([0, 0, 0, 1]);
                bytes.extend_from_slice(nal);
            }
        }
        let mut avcc = packet.bytes.as_slice();
        while !avcc.is_empty() {
            let len = u32::from_be_bytes(avcc[..4].try_into().unwrap()) as usize;
            bytes.extend([0, 0, 0, 1]);
            bytes.extend_from_slice(&avcc[4..4 + len]);
            avcc = &avcc[4 + len..];
        }
        port::Unit {
            timestamp: (packet.timestamp_us / 33_333) as u32 * 3_000,
            sender_time: None,
            key: packet.key,
            received: Instant::now(),
            bytes,
        }
    }

    let settings = Settings {
        width: 320,
        height: 180,
        rate_num: 30,
        rate_den: 1,
        bitrate: 750_000,
    };
    for screen in [false, true] {
        let audio =
            crate::playback::factory_with(Default::default(), Arc::new(|_| panic!("muted")));
        let factory = if screen {
            attach_screen(audio, Default::default())
        } else {
            attach(audio, Default::default())
        };
        let mut playback = factory();
        let video = if screen {
            (*playback.screen).clone()
        } else {
            playback.video.clone()
        };
        let source = video.source(Uuid::new_v4()).unwrap();
        let mut live = if screen {
            Encoder::new_screen_live_srgb(settings)
        } else {
            Encoder::new(settings)
        }
        .unwrap();
        live.prime().unwrap();
        let config = live.description().to_vec();
        let mut original = Encoder::new(settings).unwrap();
        original.prime().unwrap();
        let mut original_frames = Vec::new();
        let mut encoded = Vec::new();
        let mut pixels = vec![128; settings.frame_bytes().unwrap()];
        let mut loss = None;
        let mut recovered_idr = None;
        let mut published = None;
        for index in 0..12 {
            if index == 3 {
                assert!(published.is_some(), "no initial picture, screen={screen}");
                source.lost();
                loss = Some(Instant::now());
                live.request_live_keyframe().unwrap();
            }
            pixels[..320 * 180].fill((32 + 14 * index) as u8);
            let time = Time {
                timestamp_us: 33_333 * index,
                duration_us: 33_333,
            };
            original
                .push(&pixels, time, &mut |packet| {
                    original_frames.push(packet);
                    Ok(())
                })
                .unwrap();
            live.push(&pixels, time, &mut |packet| {
                encoded.push(packet);
                Ok(())
            })
            .unwrap();
            for packet in encoded.drain(..) {
                let picture = packet.timestamp_us / 33_333;
                if picture == 2 {
                    // This reference picture was incomplete at the RTP receiver.
                    continue;
                }
                if picture == 3 {
                    assert!(packet.key, "no forced IDR, screen={screen}");
                    recovered_idr = Some(Instant::now());
                }
                assert!(source.submit(0, unit(&packet, &config)));
            }
            tokio::time::sleep(Duration::from_millis(33)).await;
            let timestamp = video.state().rows[0]
                .frame
                .as_ref()
                .and_then(|frame| frame.timing)
                .map(|timing| timing.timestamp);
            if index < 3 {
                published = timestamp;
            } else if timestamp.is_some_and(|timestamp| timestamp >= 9_000) {
                break;
            }
        }
        let display = video.state().rows[0].frame.clone().unwrap();
        assert!(
            display.timing.unwrap().timestamp >= 9_000,
            "picture stayed frozen"
        );
        let loss = loss.unwrap();
        let encode_delay = recovered_idr.unwrap().duration_since(loss);
        let display_delay = loss.elapsed();
        assert!(
            display_delay < Duration::from_millis(500),
            "{display_delay:?}"
        );
        original
            .finish(&mut |packet| {
                original_frames.push(packet);
                Ok(())
            })
            .unwrap();
        assert!(original_frames.len() >= 4);
        assert!(original_frames.iter().skip(1).all(|packet| !packet.key));
        println!("windows live screen={screen} idr={encode_delay:?} published={display_delay:?}");
        playback.close().await.unwrap();
    }
}
