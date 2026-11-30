//! SPS fixtures use an independent bit writer, not the production SPS helpers.
#[path = "live_tests.rs"]
mod live;
#[path = "session_fixture.rs"]
pub(crate) mod session_fixture;
use crate::macos_screen::stream::codec_fixture::converted;
use crate::video_encoder::{
    Error, Result, Settings, Time,
    macos::{Encoded, MediaTime, Session, screen::Screen},
    screen_sps::{confirm, signal},
};
use std::sync::{Arc, Mutex};

fn settings() -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 750_000,
    }
}
fn time(at: u64, duration: u32) -> Time {
    Time {
        timestamp_us: at,
        duration_us: duration,
    }
}
#[derive(Clone)]
struct Signal {
    vui: bool,
    video: Option<(u32, bool, Option<[u32; 3]>)>,
    chroma: Option<(u32, u32)>,
    timing: Option<(u32, u32, bool)>,
    hrd: Option<u32>,
    restriction: Option<(u32, u32)>,
    progressive: bool,
    profile: u32,
    constraints: u32,
    references: u32,
    extra_tail: bool,
}
impl Default for Signal {
    fn default() -> Self {
        Self {
            vui: true,
            video: Some((5, false, Some([1, 1, 1]))),
            chroma: Some((1, 1)),
            timing: None,
            hrd: None,
            restriction: None,
            progressive: true,
            profile: 66,
            constraints: 0,
            references: 1,
            extra_tail: false,
        }
    }
}
struct Writer(Vec<bool>);
impl Writer {
    fn bits(&mut self, value: u32, n: usize) {
        self.0.extend((0..n).rev().map(|b| value & (1 << b) != 0));
    }
    fn bit(&mut self, value: bool) {
        self.0.push(value);
    }
    fn ue(&mut self, value: u32) {
        let code = value.checked_add(1).unwrap();
        let n = (32 - code.leading_zeros()) as usize;
        self.0.extend(std::iter::repeat_n(false, n - 1));
        self.bits(code, n);
    }
    fn finish(mut self) -> Vec<u8> {
        self.bit(true);
        while !self.0.len().is_multiple_of(8) {
            self.bit(false);
        }
        let mut bytes = vec![0x67];
        let mut zeros = 0;
        for chunk in self.0.chunks_exact(8) {
            let byte = chunk.iter().fold(0, |v, b| (v << 1) | u8::from(*b));
            if zeros == 2 && byte <= 3 {
                bytes.push(3);
                zeros = 0;
            }
            bytes.push(byte);
            zeros = if byte == 0 { zeros + 1 } else { 0 };
        }
        bytes
    }
}
fn sps(settings: Settings, s: Signal) -> Vec<u8> {
    let mut w = Writer(Vec::new());
    w.bits(s.profile, 8);
    w.bits(s.constraints, 8);
    w.bits(30, 8);
    for _ in 0..4 {
        w.ue(0);
    } // seq id, frame num, POC type, POC LSB
    w.ue(s.references);
    w.bit(false);
    w.ue(settings.width.div_ceil(16) - 1);
    w.ue(settings.height.div_ceil(16) - 1);
    w.bit(s.progressive);
    if !s.progressive {
        w.bit(false);
    }
    w.bit(true);
    let crop = settings.width % 16 != 0 || settings.height % 16 != 0;
    w.bit(crop);
    if crop {
        w.ue(0);
        w.ue((16 - settings.width % 16) % 16 / 2);
        w.ue(0);
        w.ue((16 - settings.height % 16) % 16 / 2);
    }
    w.bit(s.vui);
    if s.vui {
        w.bit(false);
        w.bit(false); // aspect / overscan
        w.bit(s.video.is_some());
        if let Some((format, full, description)) = s.video {
            w.bits(format, 3);
            w.bit(full);
            w.bit(description.is_some());
            if let Some(color) = description {
                for v in color {
                    w.bits(v, 8);
                }
            }
        }
        w.bit(s.chroma.is_some());
        if let Some((top, bottom)) = s.chroma {
            w.ue(top);
            w.ue(bottom);
        }
        w.bit(s.timing.is_some());
        if let Some((tick, scale, fixed)) = s.timing {
            w.bits(tick, 32);
            w.bits(scale, 32);
            w.bit(fixed);
        }
        w.bit(s.hrd.is_some());
        if let Some(cpb) = s.hrd {
            w.ue(cpb);
            w.bits(0, 8);
            for _ in 0..=cpb.min(32) {
                w.ue(0);
                w.ue(0);
                w.bit(false);
            }
            for _ in 0..4 {
                w.bits(23, 5);
            }
        }
        w.bit(false); // no VCL HRD
        if s.hrd.is_some() {
            w.bit(false);
        }
        w.bit(false); // no pic_struct SEI
        w.bit(s.restriction.is_some());
        if let Some((reorder, buffered)) = s.restriction {
            w.bit(true);
            for v in [2, 1, 16, 16, reorder, buffered] {
                w.ue(v);
            }
        }
        if s.extra_tail {
            w.bit(false);
        }
    }
    w.finish()
}

struct State {
    sps: Vec<u8>,
    pps: Vec<u8>,
    inputs: Vec<(Time, bool, Vec<u8>)>,
    resets: usize,
    completes: usize,
    encode_error: Option<Error>,
    complete_error: bool,
}
struct Fake(Arc<Mutex<State>>);
impl Session for Fake {
    fn encode(&mut self, bytes: &[u8], time: Time, key: bool) -> Result<Encoded> {
        let mut s = self.0.lock().unwrap();
        if let Some(error) = s.encode_error {
            return Err(error);
        }
        s.inputs.push((time, key, bytes.to_vec()));
        Ok(Encoded {
            pts: MediaTime::from_us(time.timestamp_us),
            duration: MediaTime::from_us(u64::from(time.duration_us)),
            dts: MediaTime::default(),
            width: 16,
            height: 16,
            sps: s.sps.clone(),
            pps: s.pps.clone(),
            nal_width: 4,
            avc: vec![0, 0, 0, 2, if key { 0x65 } else { 0x41 }, 0x80],
        })
    }
    fn complete(&mut self) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.completes += 1;
        if s.complete_error {
            Err(Error::Platform("synthetic complete", -8))
        } else {
            Ok(())
        }
    }
    fn reset(&mut self) -> Result<()> {
        self.0.lock().unwrap().resets += 1;
        Ok(())
    }
}
fn codec(signal: Signal) -> (Screen<Fake>, Arc<Mutex<State>>) {
    let state = Arc::new(Mutex::new(State {
        sps: sps(settings(), signal),
        pps: vec![0x68, 0xce, 0x80],
        inputs: Vec::new(),
        resets: 0,
        completes: 0,
        encode_error: None,
        complete_error: false,
    }));
    (
        Screen::with_test_session(settings(), Fake(state.clone())).unwrap(),
        state,
    )
}

#[test]
fn actual_converter_bytes_enter_screen_codec_with_exact_live_time_and_unmodified_sps() {
    let (mut codec, state) = codec(Signal::default());
    assert_eq!(codec.description().err(), Some(Error::State));
    codec.prime().unwrap();
    let original = state.lock().unwrap().sps.clone();
    let description = codec.description().unwrap().to_vec();
    assert_eq!(&description[8..8 + original.len()], original);
    converted(settings(), |frame| {
        let raw = frame.source_meta();
        let timing = frame.timing();
        let mut packets = Vec::new();
        for t in [time(0, 33_333), time(33_333, 500_000)] {
            codec
                .push(frame, t, &mut |p| {
                    packets.push(p);
                    Ok(())
                })
                .unwrap();
        }
        codec
            .finish(&mut |_| panic!("no invented drain output"))
            .unwrap();
        let s = state.lock().unwrap();
        assert_eq!(s.inputs.len(), 3); // discarded probe, then two real inputs
        assert!(s.inputs[1].1);
        assert!(!s.inputs[2].1);
        assert_eq!(s.inputs[1].2, frame.bytes());
        assert_eq!(s.inputs[2].2, frame.bytes());
        assert_eq!(s.inputs[1].0, time(0, 33_333));
        assert_eq!(s.inputs[2].0, time(33_333, 500_000));
        assert_eq!(s.resets, 1);
        assert_eq!(s.completes, 2);
        assert_eq!(packets.len(), 2);
        assert!(packets[0].key);
        assert!(!packets[1].key);
        assert_eq!(packets[1].duration_us, 500_000);
        assert_eq!(frame.source_meta(), raw);
        assert_eq!(frame.timing(), timing);
        assert_eq!(raw.pts.value, 600);
        assert_eq!(raw.pts.scale, 30);
        assert_eq!(raw.duration.flags, 16);
        assert_eq!(codec.description().unwrap(), description);
        assert_eq!(
            codec.push(frame, time(533_333, 1), &mut |_| Ok(())),
            Err(Error::State)
        );
    });
}

#[test]
fn missing_probe_metadata_never_publishes_a_description_or_resets() {
    for signal in [
        Signal {
            vui: false,
            ..Signal::default()
        },
        Signal {
            video: None,
            ..Signal::default()
        },
        Signal {
            chroma: None,
            ..Signal::default()
        },
    ] {
        let (mut codec, state) = codec(signal);
        assert_eq!(codec.prime(), Err(Error::Bitstream));
        assert_eq!(codec.description().err(), Some(Error::State));
        assert_eq!(codec.prime(), Err(Error::State));
        let s = state.lock().unwrap();
        assert_eq!(s.inputs.len(), 1);
        assert_eq!(s.resets, 0);
    }
}

#[test]
fn every_output_rechecks_actual_color_and_chroma_after_a_good_probe() {
    for signal in [
        Signal {
            video: Some((5, true, Some([1, 1, 1]))),
            ..Signal::default()
        },
        Signal {
            video: Some((5, false, Some([1, 13, 1]))),
            ..Signal::default()
        },
        Signal {
            chroma: Some((0, 0)),
            ..Signal::default()
        },
        Signal {
            chroma: None,
            ..Signal::default()
        },
    ] {
        let (mut codec, state) = codec(Signal::default());
        codec.prime().unwrap();
        state.lock().unwrap().sps = sps(settings(), signal);
        converted(settings(), |frame| {
            assert_eq!(
                codec.push(frame, time(0, 33_333), &mut |_| panic!(
                    "unconfirmed packet"
                )),
                Err(Error::Bitstream)
            );
            assert_eq!(
                codec.push(frame, time(0, 33_333), &mut |_| Ok(())),
                Err(Error::State)
            );
        });
        assert_eq!(codec.description().err(), Some(Error::State));
    }
}

#[test]
fn valid_changed_parameter_sets_cannot_replace_the_probe_epoch() {
    for pps in [false, true] {
        let (mut codec, state) = codec(Signal::default());
        codec.prime().unwrap();
        if pps {
            state.lock().unwrap().pps.push(0x80);
        } else {
            state.lock().unwrap().sps = sps(
                settings(),
                Signal {
                    constraints: 0x40,
                    ..Signal::default()
                },
            );
        }
        converted(settings(), |frame| {
            assert_eq!(
                codec.push(frame, time(0, 33_333), &mut |_| panic!("changed epoch")),
                Err(Error::Bitstream)
            );
        });
    }
}

#[test]
fn exact_converter_settings_are_required_before_native_submission_and_error_is_sticky() {
    for other in [
        Settings {
            width: 32,
            ..settings()
        },
        Settings {
            bitrate: 1_000_000,
            ..settings()
        },
        Settings {
            rate_num: 15,
            ..settings()
        },
    ] {
        let (mut codec, state) = codec(Signal::default());
        codec.prime().unwrap();
        converted(other, |frame| {
            assert_eq!(
                codec.push(frame, time(0, 33_333), &mut |_| Ok(())),
                Err(Error::Input)
            );
            assert_eq!(
                codec.push(frame, time(0, 33_333), &mut |_| Ok(())),
                Err(Error::State)
            );
        });
        assert_eq!(state.lock().unwrap().inputs.len(), 1);
    }
}

#[test]
fn invalid_live_times_never_submit_or_infer_duration_from_capture() {
    for invalid in [time(0, 0), time(u64::MAX, 1), time(0, 1_000_001)] {
        let (mut codec, state) = codec(Signal::default());
        codec.prime().unwrap();
        converted(settings(), |frame| {
            assert_eq!(
                codec.push(frame, invalid, &mut |_| Ok(())),
                Err(Error::Timing)
            )
        });
        assert_eq!(state.lock().unwrap().inputs.len(), 1);
    }
    let (mut codec, state) = codec(Signal::default());
    codec.prime().unwrap();
    converted(settings(), |frame| {
        codec.push(frame, time(0, 100), &mut |_| Ok(())).unwrap();
        assert_eq!(
            codec.push(frame, time(101, 100), &mut |_| Ok(())),
            Err(Error::Timing)
        );
    });
    assert_eq!(state.lock().unwrap().inputs.len(), 2);
}

#[test]
fn screen_settings_match_the_bounded_integer_rate_converter_plan() {
    for invalid in [
        Settings {
            width: 3842,
            ..settings()
        },
        Settings {
            height: 2162,
            ..settings()
        },
        Settings {
            rate_num: 30_000,
            rate_den: 1001,
            ..settings()
        },
    ] {
        assert_eq!(
            crate::video_encoder::macos::screen::validate(invalid),
            Err(Error::Input)
        );
    }
    for valid in [
        settings(),
        Settings {
            width: 1920,
            height: 1080,
            rate_num: 60,
            ..settings()
        },
    ] {
        assert_eq!(crate::video_encoder::macos::screen::validate(valid), Ok(()));
    }
}

#[test]
fn screen_sink_and_final_complete_errors_remain_terminal() {
    let (mut codec, _) = codec(Signal::default());
    codec.prime().unwrap();
    converted(settings(), |frame| {
        assert_eq!(
            codec.push(frame, time(0, 1), &mut |_| Err(Error::Sink)),
            Err(Error::Sink)
        );
        assert_eq!(codec.finish(&mut |_| Ok(())), Err(Error::State));
    });
    let (mut codec, state) = self::codec(Signal::default());
    codec.prime().unwrap();
    state.lock().unwrap().complete_error = true;
    assert_eq!(
        codec.finish(&mut |_| Ok(())),
        Err(Error::Platform("synthetic complete", -8))
    );
    assert_eq!(codec.description().err(), Some(Error::State));
}

#[test]
fn strict_confirmation_accepts_explicit_metadata_and_never_rewrites_input() {
    for setting in [
        settings(),
        Settings {
            width: 640,
            height: 360,
            ..settings()
        },
    ] {
        for signal in [
            Signal::default(),
            Signal {
                video: Some((2, false, Some([1, 1, 1]))),
                timing: Some((1001, 60_000, false)),
                ..Signal::default()
            },
        ] {
            let bytes = sps(setting, signal);
            let before = bytes.clone();
            assert_eq!(confirm(&bytes, setting), Ok(()));
            assert_eq!(bytes, before);
        }
    }
}

#[test]
fn every_missing_unknown_or_conflicting_color_field_is_rejected() {
    let mut signals = vec![
        Signal {
            vui: false,
            ..Signal::default()
        },
        Signal {
            video: None,
            ..Signal::default()
        },
        Signal {
            video: Some((5, false, None)),
            ..Signal::default()
        },
        Signal {
            video: Some((5, true, Some([1, 1, 1]))),
            ..Signal::default()
        },
    ];
    for index in 0..3 {
        for value in [0, 2, 6, 9, 13, 255] {
            let mut color = [1, 1, 1];
            color[index] = value;
            signals.push(Signal {
                video: Some((5, false, Some(color))),
                ..Signal::default()
            });
        }
    }
    for signal in signals {
        assert_eq!(
            confirm(&sps(settings(), signal), settings()),
            Err(Error::Bitstream)
        );
    }
}

#[test]
fn both_chroma_locations_must_explicitly_be_centered_type_one() {
    assert_eq!(
        confirm(
            &sps(
                settings(),
                Signal {
                    chroma: None,
                    ..Signal::default()
                }
            ),
            settings()
        ),
        Err(Error::Bitstream)
    );
    for top in 0..=6 {
        for bottom in 0..=6 {
            assert_eq!(
                confirm(
                    &sps(
                        settings(),
                        Signal {
                            chroma: Some((top, bottom)),
                            ..Signal::default()
                        }
                    ),
                    settings()
                ),
                if top == 1 && bottom == 1 {
                    Ok(())
                } else {
                    Err(Error::Bitstream)
                }
            );
        }
    }
}

#[test]
fn fixed_timing_zero_timebases_and_reserved_signal_values_fail_closed() {
    for signal in [
        Signal {
            timing: Some((1, 60, true)),
            ..Signal::default()
        },
        Signal {
            timing: Some((0, 60, false)),
            ..Signal::default()
        },
        Signal {
            timing: Some((1, 0, false)),
            ..Signal::default()
        },
        Signal {
            video: Some((6, false, Some([1, 1, 1]))),
            ..Signal::default()
        },
    ] {
        assert_eq!(
            confirm(&sps(settings(), signal), settings()),
            Err(Error::Bitstream)
        );
    }
}

#[test]
fn truncated_trailing_and_illegally_escaped_sps_never_confirm() {
    let bytes = sps(settings(), Signal::default());
    for n in 0..bytes.len() {
        assert_eq!(confirm(&bytes[..n], settings()), Err(Error::Bitstream));
    }
    for suffix in [
        &[0][..],
        &[0x80][..],
        &[0, 0, 2][..],
        &[0, 0, 3, 4][..],
        &[0, 0, 3][..],
    ] {
        let mut changed = bytes.clone();
        changed.extend_from_slice(suffix);
        assert_eq!(confirm(&changed, settings()), Err(Error::Bitstream));
    }
    assert_eq!(
        confirm(
            &sps(
                settings(),
                Signal {
                    extra_tail: true,
                    ..Signal::default()
                }
            ),
            settings()
        ),
        Err(Error::Bitstream)
    );
}

#[test]
fn baseline_geometry_progressive_reference_and_reserved_header_bounds_are_checked() {
    for signal in [
        Signal {
            profile: 100,
            ..Signal::default()
        },
        Signal {
            progressive: false,
            ..Signal::default()
        },
        Signal {
            references: 17,
            ..Signal::default()
        },
        Signal {
            constraints: 1,
            ..Signal::default()
        },
    ] {
        assert_eq!(
            confirm(&sps(settings(), signal), settings()),
            Err(Error::Bitstream)
        );
    }
    let mut bytes = sps(settings(), Signal::default());
    bytes[0] = 7;
    assert_eq!(confirm(&bytes, settings()), Err(Error::Bitstream));
    assert_eq!(
        confirm(
            &sps(settings(), Signal::default()),
            Settings {
                width: 18,
                ..settings()
            }
        ),
        Err(Error::Bitstream)
    );
}

#[test]
fn hrd_and_restriction_tail_are_consumed_with_bounded_counts() {
    for signal in [
        Signal {
            hrd: Some(0),
            ..Signal::default()
        },
        Signal {
            hrd: Some(31),
            restriction: Some((0, 1)),
            ..Signal::default()
        },
        Signal {
            restriction: Some((0, 16)),
            ..Signal::default()
        },
    ] {
        assert_eq!(confirm(&sps(settings(), signal), settings()), Ok(()));
    }
    for signal in [
        Signal {
            hrd: Some(32),
            ..Signal::default()
        },
        Signal {
            restriction: Some((1, 1)),
            ..Signal::default()
        },
        Signal {
            restriction: Some((0, 0)),
            ..Signal::default()
        },
        Signal {
            restriction: Some((0, 17)),
            ..Signal::default()
        },
    ] {
        assert_eq!(
            confirm(&sps(settings(), signal), settings()),
            Err(Error::Bitstream)
        );
    }
}

#[test]
fn existing_signal_mode_remains_distinct_idempotent_and_does_not_mutate_raw_sps() {
    let raw = sps(
        settings(),
        Signal {
            vui: false,
            ..Signal::default()
        },
    );
    let before = raw.clone();
    assert_eq!(confirm(&raw, settings()), Err(Error::Bitstream));
    let signaled = signal(&raw, settings()).unwrap();
    assert_eq!(confirm(&signaled, settings()), Ok(()));
    assert_eq!(signal(&signaled, settings()).unwrap(), signaled);
    assert_eq!(raw, before);
}
