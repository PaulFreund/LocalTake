use super::*;
use crate::video_display::Decoder as _;
use crate::video_source::Color;
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

// Shared protocol-fixture shape from the existing Mac/core tests, not encoded imagery.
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
fn unit(key: bool, timestamp: u32) -> port::Unit {
    let mut bytes = Vec::new();
    if key {
        bytes.extend([0, 0, 0, 1]);
        bytes.extend(sps(64, 64));
        bytes.extend([0, 0, 0, 1, 0x68, 0x80]);
    }
    bytes.extend([0, 0, 0, 1, if key { 0x65 } else { 0x41 }, 0x80]);
    port::Unit {
        timestamp,
        key,
        received: Instant::now(),
        sender_time: None,
        bytes,
    }
}
#[derive(Default)]
struct State {
    starts: usize,
    attempts: Vec<i64>,
    inputs: Vec<(Vec<u8>, i64)>,
    tokens: VecDeque<i64>,
    auto: bool,
    rejects: usize,
    progress: usize,
    copies: usize,
    releases: usize,
    drops: usize,
    fail: u8,
    threads: Vec<std::thread::ThreadId>,
    gate: Option<Arc<(Mutex<bool>, Condvar)>>,
    drop_entered: bool,
}
struct Fake(Arc<Mutex<State>>);
impl Session for Fake {
    fn start(&mut self, format: &Format) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.threads.push(std::thread::current().id());
        s.starts += 1;
        assert_eq!((format.width, format.height), (64, 64));
        if s.fail == 1 { Err("start") } else { Ok(()) }
    }
    fn queue(&mut self, avc: &[u8], token: i64) -> Result<bool> {
        let mut s = self.0.lock().unwrap();
        s.threads.push(std::thread::current().id());
        s.attempts.push(token);
        if s.fail == 2 {
            return Err("queue");
        }
        if s.rejects > 0 {
            s.rejects -= 1;
            return Ok(false);
        }
        s.inputs.push((avc.to_vec(), token));
        if s.auto {
            s.tokens.push_back(token);
        }
        Ok(true)
    }
    fn poll(&mut self, select: impl FnOnce(i64) -> Result<bool>) -> Result<Event> {
        let token = {
            let mut s = self.0.lock().unwrap();
            s.threads.push(std::thread::current().id());
            if s.fail == 3 {
                return Err("poll");
            }
            if s.progress > 0 {
                s.progress -= 1;
                return Ok(Event::Progress);
            }
            s.tokens.pop_front()
        };
        let Some(token) = token else {
            return Ok(Event::Idle);
        };
        crate::android_camera_contract::with_release(
            &mut self.0.clone(),
            |s| {
                if !select(token)? {
                    return Ok(Event::Picture(None));
                }
                let mut s = s.lock().unwrap();
                s.copies += 1;
                if s.fail == 4 {
                    return Err("pixels");
                }
                drop(s);
                Ok(Event::Picture(Some(super::super::h264::pixels(
                    (64, 64),
                    (64, 64),
                    &vec![90; 4096],
                    64,
                    &vec![128; 2048],
                    64,
                    Color::Unknown,
                )?)))
            },
            |s| {
                let mut s = s.lock().unwrap();
                s.releases += 1;
                if s.fail == 5 { Err("release") } else { Ok(()) }
            },
        )
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        let gate = {
            let mut s = self.0.lock().unwrap();
            s.threads.push(std::thread::current().id());
            s.drop_entered = true;
            s.gate.clone()
        };
        if let Some(gate) = gate {
            let mut open = gate.0.lock().unwrap();
            while !*open {
                open = gate.1.wait(open).unwrap();
            }
        }
        self.0.lock().unwrap().drops += 1;
    }
}
struct Release(Arc<(Mutex<bool>, Condvar)>);
impl Drop for Release {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.0.1.notify_all();
    }
}
fn codec() -> (Codec<Fake>, Arc<Mutex<State>>) {
    let state = Arc::new(Mutex::new(State {
        auto: true,
        ..Default::default()
    }));
    (Codec::with_session(Fake(state.clone())), state)
}

#[test]
fn accepted_annex_b_uses_shared_avc_and_exact_output_label_with_rtp_wrap() {
    let (mut c, s) = codec();
    let first = unit(true, u32::MAX - 100);
    let at = first.received;
    let f = c.decode(&first, true).unwrap().unwrap();
    assert_eq!((f.width, f.height), (64, 64));
    assert!(f.monochrome && f.rgb.iter().all(|b| *b == 90));
    assert_eq!(
        (f.timing.unwrap().timestamp, f.timing.unwrap().received),
        (first.timestamp, at)
    );
    assert!(f.presentation.is_none());
    let f = c.decode(&unit(false, 2899), true).unwrap().unwrap();
    assert_eq!(f.timing.unwrap().timestamp, 2899);
    let s = s.lock().unwrap();
    assert_eq!(s.starts, 1);
    assert_eq!(
        s.inputs,
        [
            (vec![0, 0, 0, 2, 0x65, 0x80], 0),
            (vec![0, 0, 0, 2, 0x41, 0x80], timing::STEP)
        ]
    );
    assert_eq!((s.copies, s.releases), (2, 2));
}
#[test]
fn delayed_output_keeps_older_input_and_receive_age_instead_of_current_input() {
    let (mut c, s) = codec();
    s.lock().unwrap().auto = false;
    let first = unit(true, 111);
    let at = first.received;
    assert!(c.decode(&first, true).unwrap().is_none());
    s.lock().unwrap().tokens.push_back(0);
    let newer = unit(false, 222);
    let f = c.decode(&newer, true).unwrap().unwrap();
    assert_eq!(
        (f.timing.unwrap().timestamp, f.timing.unwrap().received),
        (111, at)
    );
    assert_eq!(s.lock().unwrap().inputs.len(), 2);
}
#[test]
fn last_accepted_frame_can_arrive_without_another_input_and_idle_polling_ends() {
    let (mut c, s) = codec();
    s.lock().unwrap().auto = false;
    let first = unit(true, 777);
    assert!(c.decode(&first, true).unwrap().is_none());
    assert!(c.needs_poll());
    s.lock().unwrap().tokens.push_back(0);
    let frame = c.poll(true).unwrap().unwrap();
    assert_eq!(
        (
            frame.timing.unwrap().timestamp,
            frame.timing.unwrap().received
        ),
        (777, first.received)
    );
    assert!(!c.needs_poll());
    assert_eq!(s.lock().unwrap().inputs.len(), 1);
}
#[test]
fn missing_output_expires_and_never_keeps_the_room_polling_forever() {
    let (mut c, s) = codec();
    s.lock().unwrap().auto = false;
    assert!(c.decode(&unit(true, 0), true).unwrap().is_none());
    assert!(c.needs_poll());
    // The very first picture of a fresh codec may take up to a second.
    std::thread::sleep(Duration::from_millis(270));
    assert!(c.poll(true).unwrap().is_none());
    std::thread::sleep(Duration::from_millis(760));
    assert!(c.poll(true).is_err());
    assert!(!c.needs_poll());
    assert_eq!(s.lock().unwrap().releases, 0);
}
#[test]
fn after_the_first_picture_missing_output_keeps_the_short_receive_deadline() {
    let (mut c, s) = codec();
    assert!(c.decode(&unit(true, 0), true).unwrap().is_some());
    s.lock().unwrap().auto = false;
    assert!(c.decode(&unit(false, 3000), true).unwrap().is_none());
    std::thread::sleep(Duration::from_millis(270));
    assert!(c.poll(true).is_err());
    assert!(!c.needs_poll());
}
#[test]
fn stale_delayed_output_is_not_refreshed_by_a_newly_accepted_input() {
    let (mut c, s) = codec();
    s.lock().unwrap().auto = false;
    let first = unit(true, 111);
    assert!(c.decode(&first, true).unwrap().is_none());
    std::thread::sleep(Duration::from_millis(270));
    s.lock().unwrap().tokens.push_back(0);
    let fresh = unit(false, 222);
    assert!(c.decode(&fresh, true).unwrap().is_none());
    assert_eq!(s.lock().unwrap().copies, 0);
    s.lock().unwrap().tokens.push_back(timing::STEP);
    let f = c.decode(&unit(false, 333), true).unwrap().unwrap();
    assert_eq!(
        (f.timing.unwrap().timestamp, f.timing.unwrap().received),
        (222, fresh.received)
    );
}
#[test]
fn one_backpressure_retry_records_only_the_accepted_sample() {
    let (mut c, s) = codec();
    s.lock().unwrap().rejects = 1;
    let f = c.decode(&unit(true, 111), true).unwrap().unwrap();
    assert_eq!(f.timing.unwrap().timestamp, 111);
    let s = s.lock().unwrap();
    assert_eq!(s.attempts, [0, 0]);
    assert_eq!(s.inputs.len(), 1);
    assert_eq!(s.releases, 1);
}
#[test]
fn repeated_backpressure_fails_without_invented_acceptance_and_stays_failed() {
    let (mut c, s) = codec();
    // Five bounded attempts (TASK-0261), all with the same token.
    s.lock().unwrap().rejects = 5;
    assert!(c.decode(&unit(true, 0), true).is_err());
    assert!(s.lock().unwrap().inputs.is_empty());
    assert_eq!(s.lock().unwrap().attempts, [0; 5]);
    assert!(c.decode(&unit(true, 0), true).is_err());
    assert_eq!(s.lock().unwrap().attempts.len(), 5);
}
#[test]
fn changed_parameters_bad_key_and_oversized_input_fail_before_native_input() {
    for mode in 0..4 {
        let (mut c, s) = codec();
        let mut u = unit(true, 0);
        match mode {
            0 => u.key = false,
            1 => u.bytes[5] = 100,
            2 => u.bytes = vec![0; port::MAX_UNIT + 1],
            _ => u.bytes = vec![0, 0, 0, 1, 0x65, 0x80],
        };
        assert!(c.decode(&u, true).is_err());
        assert_eq!(s.lock().unwrap().starts, 0);
        assert!(s.lock().unwrap().inputs.is_empty());
    }
    let (mut c, s) = codec();
    c.decode(&unit(true, 0), false).unwrap();
    let mut u = unit(true, 1);
    let at = u.bytes.windows(2).position(|b| b == [0x68, 0x80]).unwrap();
    u.bytes[at + 1] ^= 1;
    assert!(c.decode(&u, true).is_err());
    assert_eq!(s.lock().unwrap().inputs.len(), 1);
}
#[test]
fn pending_associations_are_bounded_when_codec_never_returns_output() {
    let (mut c, s) = codec();
    s.lock().unwrap().auto = false;
    for i in 0..16 {
        assert!(c.decode(&unit(i == 0, i * 3000), true).unwrap().is_none());
    }
    assert!(c.decode(&unit(false, 48000), true).is_err());
    assert_eq!(s.lock().unwrap().inputs.len(), 17);
    assert!(c.decode(&unit(true, 51000), true).is_err());
}
#[test]
fn unknown_negative_and_duplicate_output_tokens_release_without_wrong_timing() {
    for token in [-1, 1, 0] {
        let (mut c, s) = codec();
        c.decode(&unit(true, 0), false).unwrap();
        s.lock().unwrap().tokens.push_back(token);
        assert!(c.decode(&unit(false, 3000), true).is_err());
        let s = s.lock().unwrap();
        assert_eq!((s.copies, s.releases), (0, 2));
    }
}
#[test]
fn display_skip_advances_decode_and_releases_without_rgb_work() {
    let (mut c, s) = codec();
    assert!(c.decode(&unit(true, 0), false).unwrap().is_none());
    let mut late = unit(false, 3000);
    late.received = Instant::now() - Duration::from_millis(300);
    assert!(c.decode(&late, true).unwrap().is_none());
    let fresh = unit(false, 6000);
    let f = c.decode(&fresh, true).unwrap().unwrap();
    assert_eq!(f.timing.unwrap().received, fresh.received);
    let s = s.lock().unwrap();
    assert_eq!((s.inputs.len(), s.copies, s.releases), (3, 1, 3));
}
#[test]
fn format_event_churn_is_bounded_without_feeding_unaccepted_input() {
    let (mut c, s) = codec();
    s.lock().unwrap().progress = 9;
    assert!(c.decode(&unit(true, 0), true).is_err());
    let s = s.lock().unwrap();
    assert_eq!(s.progress, 1);
    assert!(s.inputs.is_empty());
}
#[test]
fn start_queue_poll_pixel_and_release_errors_stay_failed_and_retain_owner_until_drop() {
    for fault in 1..=5 {
        let (mut c, s) = codec();
        s.lock().unwrap().fail = fault;
        assert!(c.decode(&unit(true, 0), true).is_err());
        let before = s.lock().unwrap().attempts.len();
        assert!(c.decode(&unit(true, 0), true).is_err());
        assert_eq!(s.lock().unwrap().attempts.len(), before);
        if fault >= 4 {
            assert_eq!(s.lock().unwrap().releases, 1);
        }
        assert_eq!(s.lock().unwrap().drops, 0);
        drop(c);
        assert_eq!(s.lock().unwrap().drops, 1);
    }
}
#[test]
fn planar_and_overlapping_interleaved_readonly_crop_match_known_nv12_without_source_changes() {
    let (mut y, mut uv) = (vec![7; 80 * 68], vec![5; 96 * 34]);
    for row in 2..66 {
        y[row * 80 + 2..row * 80 + 66].fill(90);
    }
    for row in 1..33 {
        for x in 1..33 {
            uv[row * 96 + x * 2] = 96;
            uv[row * 96 + x * 2 + 1] = 160;
        }
    }
    let old = (y.clone(), uv.clone());
    let color = planes::color(1, 2, 3, Color::Unknown);
    let f = planes::frame(
        (64, 64),
        (68, 68),
        (2, 2),
        [
            planes::Plane {
                bytes: &y,
                row: 80,
                pixel: 1,
            },
            planes::Plane {
                bytes: &uv,
                row: 96,
                pixel: 2,
            },
            planes::Plane {
                bytes: &uv[1..],
                row: 96,
                pixel: 2,
            },
        ],
        color,
    )
    .unwrap();
    let tight = [96, 160].repeat(64 * 32 / 2);
    let reference =
        super::super::h264::pixels((64, 64), (64, 64), &vec![90; 4096], 64, &tight, 64, color)
            .unwrap();
    assert_eq!(f.rgb, reference.rgb);
    assert!(!f.monochrome);
    assert_eq!((y, uv), old);
    let (y, u, v) = (vec![90; 4096], vec![96; 2048], vec![160; 2048]);
    let f = planes::frame(
        (64, 64),
        (64, 64),
        (0, 0),
        [
            planes::Plane {
                bytes: &y,
                row: 64,
                pixel: 1,
            },
            planes::Plane {
                bytes: &u,
                row: 64,
                pixel: 1,
            },
            planes::Plane {
                bytes: &v,
                row: 64,
                pixel: 1,
            },
        ],
        color,
    )
    .unwrap();
    assert_eq!(f.rgb, reference.rgb);
}
#[test]
fn truncated_stride_crop_and_pixel_bounds_fail_before_output() {
    let (y, u, v) = (vec![90; 4096], vec![128; 1024], vec![128; 1024]);
    for mode in 0..8 {
        let (mut row, mut pixel, mut crop, mut storage) = (64, 1, (0, 0), (64, 64));
        let mut yy = y.as_slice();
        let mut uu = u.as_slice();
        match mode {
            0 => row = 63,
            1 => pixel = 2,
            2 => crop = (1, 0),
            3 => crop = (2, 0),
            4 => storage = (3856, 2160),
            5 => yy = &y[..4095],
            6 => uu = &u[..1023],
            _ => row = usize::MAX,
        };
        assert!(
            planes::frame(
                (64, 64),
                storage,
                crop,
                [
                    planes::Plane {
                        bytes: yy,
                        row,
                        pixel
                    },
                    planes::Plane {
                        bytes: uu,
                        row: 32,
                        pixel: 1
                    },
                    planes::Plane {
                        bytes: &v,
                        row: 32,
                        pixel: 1
                    }
                ],
                Color::Unknown
            )
            .is_err()
        );
    }
}
#[test]
fn missing_keys_mean_bt709_video_range_but_hdr_and_bt2020_stay_monochrome() {
    assert!(matches!(planes::color(1, 1, 3, Color::Unknown), Color::Bt709Full(_)));
    assert!(matches!(planes::color(1, 2, 3, Color::Unknown), Color::Bt709Limited(_)));
    // TASK-0261: complete BT.601/BT.709 keys with SDR or absent transfer show colour.
    assert!(matches!(planes::color(4, 2, 0, Color::Unknown), Color::Bt601Limited(_)));
    assert!(matches!(planes::color(2, 1, 3, Color::Unknown), Color::Bt601Full(_)));
    assert!(matches!(planes::color(1, 2, 0, Color::Unknown), Color::Bt709Limited(_)));
    // Paul, 02.12.: absent matrix or range keys are the common SDR case.
    assert!(matches!(planes::color(0, 2, 3, Color::Unknown), Color::Bt709Limited(_)));
    assert!(matches!(planes::color(1, 0, 3, Color::Unknown), Color::Bt709Limited(_)));
    assert!(matches!(planes::color(0, 0, 0, Color::Unknown), Color::Bt709Limited(_)));
    assert!(matches!(planes::color(4, 0, 0, Color::Unknown), Color::Bt601Limited(_)));
    for args in [
        (6, 2, 3),
        (1, 2, 6),
        (1, 2, 7),
        (1, 2, 1),
    ] {
        assert!(matches!(
            planes::color(args.0, args.1, args.2, Color::Unknown),
            Color::Unknown
        ));
    }
}
/// TASK-0260 (27.11.): the browser's stream signals sRGB transfer (VUI 13),
/// for which MediaCodec has no key, and Codec2 reported default aspects
/// (standard 4) for it; its pictures were shown in black and white. The
/// explicit SPS describes the raw planes; without it nothing is guessed.
#[test]
fn explicit_sps_color_describes_raw_planes_and_absent_sps_keeps_strict_keys() {
    use crate::video_source::Transfer;
    // The actual Edge 158 SPS of the web/native pair test.
    let web = super::super::vui::sps(&[
        0x67, 0x42, 0xc0, 0x1e, 0x8c, 0x68, 0x0a, 0x02, 0xff, 0x96, 0x6e, 0x02, 0x1a, 0x02, 0x0f,
        0x08, 0x84, 0x6a,
    ]);
    assert_eq!(web, Color::Bt709Full(Transfer::Srgb));
    for args in [(0, 0, 0), (4, 2, 0), (1, 1, 3), (1, 2, 3)] {
        assert_eq!(planes::color(args.0, args.1, args.2, web), web, "{args:?}");
    }
}
#[test]
fn full_receive_planes_keep_existing_thumbnail_budget() {
    let (y, u, v) = (
        vec![90; 1280 * 720],
        vec![128; 640 * 360],
        vec![128; 640 * 360],
    );
    let f = planes::frame(
        (1280, 720),
        (1280, 720),
        (0, 0),
        [
            planes::Plane {
                bytes: &y,
                row: 1280,
                pixel: 1,
            },
            planes::Plane {
                bytes: &u,
                row: 640,
                pixel: 1,
            },
            planes::Plane {
                bytes: &v,
                row: 640,
                pixel: 1,
            },
        ],
        Color::Unknown,
    )
    .unwrap();
    // Full-HD display budget since TASK-0218 B23: 720p stays at its own size.
    assert_eq!((f.width, f.height, f.rgb.len()), (1280, 720, 1280 * 720 * 3));
    assert!(f.monochrome);
}
#[tokio::test]
async fn actual_room_owner_holds_binding_until_injected_android_decoder_drop_finishes() {
    let state = Arc::new(Mutex::new(State {
        auto: true,
        ..Default::default()
    }));
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let release = Release(gate.clone());
    state.lock().unwrap().gate = Some(gate);
    let controls = super::super::Controls::default();
    let audio =
        crate::playback::factory_with(Default::default(), Arc::new(|_| panic!("muted output")));
    let keep = state.clone();
    let mut room = super::super::attach_with(
        audio,
        controls.clone(),
        Arc::new(move || Ok(Box::new(Codec::with_session(Fake(keep.clone()))))),
    )();
    let source = room.video.source(uuid::Uuid::new_v4()).unwrap();
    assert!(source.submit(0, unit(true, 0)));
    tokio::time::timeout(Duration::from_secs(5), async {
        while !room.video.state().rows.iter().any(|r| r.frame.is_some()) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(30), room.close())
            .await
            .is_err()
    );
    assert!(controls.state().is_some());
    assert_eq!(state.lock().unwrap().drops, 0);
    drop(release);
    room.close().await.unwrap();
    assert!(controls.state().is_none());
    let s = state.lock().unwrap();
    assert_eq!(s.drops, 1);
    assert!(s.drop_entered && s.threads.iter().all(|id| *id == s.threads[0]));
}
#[tokio::test]
async fn actual_room_owner_polls_late_last_image_without_new_network_input() {
    let state = Arc::new(Mutex::new(State {
        auto: false,
        ..Default::default()
    }));
    let controls = super::super::Controls::default();
    let audio =
        crate::playback::factory_with(Default::default(), Arc::new(|_| panic!("muted output")));
    let keep = state.clone();
    let mut room = super::super::attach_with(
        audio,
        controls,
        Arc::new(move || Ok(Box::new(Codec::with_session(Fake(keep.clone()))))),
    )();
    let source = room.video.source(uuid::Uuid::new_v4()).unwrap();
    assert!(source.submit(0, unit(true, 777)));
    tokio::time::timeout(Duration::from_secs(5), async {
        while state.lock().unwrap().inputs.is_empty() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    state.lock().unwrap().tokens.push_back(0);
    tokio::time::timeout(Duration::from_secs(5), async {
        while !room.video.state().rows.iter().any(|r| r.frame.is_some()) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(state.lock().unwrap().inputs.len(), 1);
    room.close().await.unwrap();
    assert_eq!(state.lock().unwrap().drops, 1);
}

#[path = "../../../../tests/android-video-decoder/color_tests.rs"]
mod color_evidence;
