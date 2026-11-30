use super::*;
use crate::video_display::Decoder as _;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

#[path = "../../../../tests/ios-video-decoder/lifecycle_tests.rs"]
mod ios_lifecycle;

// Existing protocol test fixture, not an actual encoded picture or decoder.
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
    inputs: Vec<(Vec<u8>, i64)>,
    copies: usize,
    drops: usize,
    picture_drops: Arc<AtomicUsize>,
    fail_start: bool,
    fail_decode: bool,
    fail_pixels: bool,
    pts_delta: i64,
    invalid_pts: bool,
    invalid_duration: bool,
    wrong_duration: bool,
    threads: Vec<std::thread::ThreadId>,
    drop_gate: Option<Arc<(Mutex<bool>, Condvar)>>,
    drop_entered: bool,
}
struct Fake(Arc<Mutex<State>>);
struct Picture(Arc<AtomicUsize>);
impl Drop for Picture {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}
impl Session for Fake {
    type Picture = Picture;
    fn start(&mut self, format: &Format) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.threads.push(std::thread::current().id());
        s.starts += 1;
        assert_eq!((format.width, format.height), (64, 64));
        if s.fail_start {
            Err("synthetic start")
        } else {
            Ok(())
        }
    }
    fn decode(&mut self, avc: &[u8], token: i64) -> Result<Output<Picture>> {
        let mut s = self.0.lock().unwrap();
        s.threads.push(std::thread::current().id());
        s.inputs.push((avc.to_vec(), token));
        if s.fail_decode {
            return Err("synthetic decode");
        }
        Ok(Output {
            picture: Picture(s.picture_drops.clone()),
            pts: if s.invalid_pts {
                MediaTime::default()
            } else {
                MediaTime::from_hns(token + s.pts_delta)
            },
            duration: if s.invalid_duration {
                MediaTime::default()
            } else {
                MediaTime::from_hns(timing::STEP + i64::from(s.wrong_duration))
            },
        })
    }
    fn pixels(&mut self, _: Picture, format: &Format) -> Result<port::Frame> {
        let mut s = self.0.lock().unwrap();
        s.threads.push(std::thread::current().id());
        s.copies += 1;
        if s.fail_pixels {
            return Err("synthetic pixels");
        }
        drop(s);
        pixels(
            (format.width, format.height),
            (64, 64),
            &vec![90; 64 * 64],
            64,
            &vec![128; 64 * 32],
            64,
            Color::Unknown,
        )
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        let gate = {
            let mut s = self.0.lock().unwrap();
            s.threads.push(std::thread::current().id());
            s.drop_entered = true;
            s.drop_gate.clone()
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
fn codec() -> (Codec<Fake>, Arc<Mutex<State>>) {
    let state = Arc::new(Mutex::new(State::default()));
    (Codec::with_session(Fake(state.clone())), state)
}
struct Release(Arc<(Mutex<bool>, Condvar)>);
impl Drop for Release {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.0.1.notify_all();
    }
}

#[test]
fn valid_annex_b_becomes_explicit_avc_and_preserves_rtp_wrap_receive_age_and_pixels() {
    let (mut c, s) = codec();
    let first = unit(true, u32::MAX - 100);
    let at = first.received;
    let frame = c.decode(&first, true).unwrap().unwrap();
    assert_eq!((frame.width, frame.height), (64, 64));
    assert!(frame.monochrome && frame.rgb.iter().all(|b| *b == 90));
    let stamp = frame.timing.unwrap();
    assert_eq!(
        (stamp.timestamp, stamp.received, stamp.sender_time),
        (first.timestamp, at, None)
    );
    assert!(frame.presentation.is_none());
    let second = unit(false, 2899);
    let frame = c.decode(&second, true).unwrap().unwrap();
    assert_eq!(frame.timing.unwrap().timestamp, 2899);
    let s = s.lock().unwrap();
    assert_eq!(s.starts, 1);
    assert_eq!(
        s.inputs,
        [
            (vec![0, 0, 0, 2, 0x65, 0x80], 0),
            (vec![0, 0, 0, 2, 0x41, 0x80], timing::STEP)
        ]
    );
    assert_eq!(s.copies, 2);
}
#[test]
fn missing_key_parameters_or_excessive_nonbaseline_input_never_starts_native_session() {
    let mut missing_sps = unit(true, 0);
    missing_sps.bytes = vec![0, 0, 0, 1, 0x68, 0x80, 0, 0, 0, 1, 0x65, 0x80];
    let mut missing_pps = unit(true, 0);
    missing_pps.bytes = [vec![0, 0, 0, 1], sps(64, 64), vec![0, 0, 0, 1, 0x65, 0x80]].concat();
    let mut high = unit(true, 0);
    high.bytes[5] = 100;
    let mut huge = unit(true, 0);
    huge.bytes = vec![0; port::MAX_UNIT + 1];
    let mut large = unit(true, 0);
    large.bytes = [
        vec![0, 0, 0, 1],
        // Above the live limit (3840x2160 since 25.11.).
        sps(3840, 2176),
        vec![0, 0, 0, 1, 0x68, 0x80, 0, 0, 0, 1, 0x65, 0x80],
    ]
    .concat();
    for u in [unit(false, 0), missing_sps, missing_pps, high, huge, large] {
        let (mut c, s) = codec();
        assert!(c.decode(&u, true).is_err());
        assert_eq!(s.lock().unwrap().starts, 0);
        assert!(s.lock().unwrap().inputs.is_empty());
    }
}
#[test]
fn key_marker_mismatch_duplicate_and_changed_parameters_fail_before_os_input() {
    for mode in 0..4 {
        let (mut c, s) = codec();
        c.decode(&unit(true, 0), false).unwrap();
        let mut u = unit(true, 3000);
        match mode {
            0 => u.key = false,
            1 => {
                let old = u.bytes.clone();
                u.bytes.extend(old);
            }
            2 => {
                let at = u.bytes.windows(2).position(|b| b == [0x68, 0x80]).unwrap();
                u.bytes[at + 1] ^= 1;
            }
            _ => {
                let n = u.bytes.len();
                u.bytes[n - 2] = 0x41;
            }
        }
        assert!(c.decode(&u, true).is_err());
        assert_eq!(s.lock().unwrap().inputs.len(), 1);
    }
}
#[test]
fn malformed_nals_and_empty_vcl_fail_before_session_creation() {
    for tail in [
        vec![0, 0, 0, 1],
        vec![0, 0, 0, 1, 0xe5, 0x80],
        vec![0, 0, 0, 1, 0x74, 0x80],
        vec![0, 0, 0, 1, 0x06, 0x80],
    ] {
        let (mut c, s) = codec();
        let mut u = unit(true, 0);
        u.bytes.truncate(u.bytes.len() - 6);
        u.bytes.extend(tail);
        assert!(c.decode(&u, true).is_err());
        assert_eq!(s.lock().unwrap().starts, 0);
    }
}
#[test]
fn skipped_and_stale_images_advance_reference_decode_without_rgb_copy_or_age_refresh() {
    let (mut c, s) = codec();
    assert!(c.decode(&unit(true, 0), false).unwrap().is_none());
    let mut late = unit(false, 3000);
    late.received = Instant::now() - Duration::from_millis(300);
    assert!(c.decode(&late, true).unwrap().is_none());
    let next = unit(false, 6000);
    let frame = c.decode(&next, true).unwrap().unwrap();
    assert_eq!(frame.timing.unwrap().received, next.received);
    let s = s.lock().unwrap();
    assert_eq!(s.inputs.len(), 3);
    assert_eq!(s.copies, 1);
    assert_eq!(s.picture_drops.load(Ordering::Acquire), 3);
}
#[test]
fn invalid_unknown_or_previous_output_token_is_never_stamped_with_current_input() {
    for mode in 0..3 {
        let (mut c, s) = codec();
        c.decode(&unit(true, 0), false).unwrap();
        {
            let mut s = s.lock().unwrap();
            match mode {
                0 => s.pts_delta = 1,
                1 => s.pts_delta = -timing::STEP,
                _ => s.invalid_pts = true,
            };
        }
        assert!(c.decode(&unit(false, 3000), true).is_err());
        assert_eq!(s.lock().unwrap().copies, 0);
        assert!(c.decode(&unit(true, 6000), true).is_err());
    }
}
#[test]
fn unavailable_duration_is_not_invented_but_a_conflicting_valid_duration_fails() {
    let (mut c, s) = codec();
    s.lock().unwrap().invalid_duration = true;
    assert!(c.decode(&unit(true, 0), true).unwrap().is_some());
    let (mut c, s) = codec();
    s.lock().unwrap().wrong_duration = true;
    assert!(c.decode(&unit(true, 0), true).is_err());
    assert_eq!(s.lock().unwrap().copies, 0);
}
#[test]
fn start_decode_and_pixel_failures_remain_failed_and_release_the_owner_once() {
    for mode in 0..3 {
        let (mut c, s) = codec();
        {
            let mut s = s.lock().unwrap();
            match mode {
                0 => s.fail_start = true,
                1 => s.fail_decode = true,
                _ => s.fail_pixels = true,
            };
        }
        assert!(c.decode(&unit(true, 0), true).is_err());
        let before = s.lock().unwrap().inputs.len();
        assert!(c.decode(&unit(true, 3000), true).is_err());
        assert_eq!(s.lock().unwrap().inputs.len(), before);
        drop(c);
        assert_eq!(s.lock().unwrap().drops, 1);
    }
}
#[test]
fn padded_bottom_crop_uses_only_visible_rows_and_existing_color_conversion() {
    let y = vec![90; 80 * 80];
    let uv = vec![128; 96 * 40];
    let old = (y.clone(), uv.clone());
    let mono = pixels((64, 64), (64, 80), &y, 80, &uv, 96, Color::Unknown).unwrap();
    assert_eq!((mono.width, mono.height), (64, 64));
    assert!(mono.monochrome && mono.rgb.iter().all(|b| *b == 90));
    let colored = pixels(
        (64, 64),
        (64, 80),
        &y,
        80,
        &uv,
        96,
        Color::Bt709Limited(crate::video_source::Transfer::Srgb),
    )
    .unwrap();
    assert!(!colored.monochrome);
    assert!(colored.rgb.iter().all(|b| (*b as i32 - 86).abs() <= 1));
    assert_eq!((y, uv), old);
}
#[test]
fn plane_bounds_strides_crop_and_large_dimensions_fail_without_partial_output() {
    let y = vec![90; 4096];
    let uv = vec![128; 2048];
    for (visible, decoded, ys, uvs, yl, ul) in [
        ((64, 64), (64, 64), 63, 64, 4096, 2048),
        ((64, 64), (64, 64), 64, 64, 4095, 2048),
        ((64, 64), (64, 64), 64, 64, 4096, 2047),
        ((66, 64), (64, 64), 64, 64, 4096, 2048),
        ((64, 63), (64, 64), 64, 64, 4096, 2048),
        ((64, 64), (3856, 2160), 64, 64, 4096, 2048),
        ((64, 64), (64, 64), usize::MAX, 64, 4096, 2048),
    ] {
        assert!(
            pixels(
                visible,
                decoded,
                &y[..yl],
                ys,
                &uv[..ul],
                uvs,
                Color::Unknown
            )
            .is_err()
        );
    }
}
#[test]
fn receive_thumbnail_is_bounded_and_retains_real_aspect_ratio() {
    let y = vec![90; 1280 * 720];
    let uv = vec![128; 1280 * 360];
    let frame = pixels(
        (1280, 720),
        (1280, 720),
        &y,
        1280,
        &uv,
        1280,
        Color::Unknown,
    )
    .unwrap();
    // Full-HD display budget since TASK-0218 B23: 720p stays at its own size.
    assert_eq!(
        (frame.width, frame.height, frame.rgb.len()),
        (1280, 720, 1280 * 720 * 3)
    );
    let y = vec![90; 64 * 128];
    let uv = vec![128; 64 * 64];
    let frame = pixels((64, 128), (64, 128), &y, 64, &uv, 64, Color::Unknown).unwrap();
    assert_eq!((frame.width, frame.height), (64, 128));
}
#[tokio::test]
async fn actual_room_owner_uses_mac_adapter_with_injected_codec_and_closes_behind_held_drop() {
    let state = Arc::new(Mutex::new(State::default()));
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let release = Release(gate.clone());
    state.lock().unwrap().drop_gate = Some(gate);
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
    let frame = room.video.state().rows[0].frame.clone().unwrap();
    assert_eq!((frame.width, frame.height), (64, 64));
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
