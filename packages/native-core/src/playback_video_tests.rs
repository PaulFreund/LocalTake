use super::*;
use crate::{
    media_clock::{Mapper, SampleTime, SenderTime},
    playback::{DeviceHead, DevicePosition, OutputHead, OutputPoint},
};

fn time(link: Uuid, cname: &[u8], rate: u32, offset: u32, now: Instant) -> SenderTime {
    let base = u32::MAX - 100;
    let mut mapper = Mapper::new(rate, link);
    mapper.bind(7);
    mapper.cname(7, cname);
    mapper.report(7, 1000u64 << 32, base, now - Duration::from_secs(1));
    mapper.report(7, 1001u64 << 32, base.wrapping_add(rate), now);
    mapper
        .map(base.wrapping_add(rate).wrapping_add(offset), now)
        .unwrap()
}
fn setup(now: Instant) -> (Audio, Source, OutputHead, FrameTiming) {
    let audio = Audio::available();
    audio.set_enabled(true);
    audio.ready(audio.state().revision);
    let source = audio.source(Uuid::new_v4()).unwrap();
    let batch = audio.take(audio.state().revision).unwrap().pop().unwrap();
    let link = Uuid::new_v4();
    let head = OutputHead {
        frame: 960,
        queued: 960,
        observed: now,
        uncertainty: Duration::ZERO,
        sources: vec![],
        device: Some(DeviceHead {
            clock: DevicePosition {
                ticks: 480,
                frequency: 48000,
                qpc: 1,
                observed: now,
                uncertainty: Duration::ZERO,
            },
            continuous: true,
            sources: vec![OutputPoint {
                peer: batch.peer,
                stream: batch.stream,
                received: now - Duration::from_millis(100),
                position: SampleTime {
                    timestamp: u32::MAX - 7,
                    fraction: 0.37,
                    sender_time: Some(time(link, b"paired", 48000, 0, now)),
                },
            }],
        }),
    };
    let picture = FrameTiming {
        timestamp: 999,
        received: now,
        sender_time: Some(time(link, b"paired", 90000, 5400, now)),
    };
    (audio, source, head, picture)
}
fn decide(audio: &Audio, peer: Uuid, timing: Option<FrameTiming>, now: Instant) -> VideoPlan {
    plan(&audio.0.inner.lock().unwrap(), peer, timing, now)
}
#[test]
fn picture_waits_for_measured_device_time_without_projecting_old_points_or_pairing_rtp_bases() {
    let now = Instant::now();
    let (audio, _source, mut head, picture) = setup(now);
    let peer = head.device.as_ref().unwrap().sources[0].peer;
    let rev = audio.state().revision;
    audio.head(rev, Some(head.clone()));
    assert_eq!(decide(&audio, peer, Some(picture), now), VideoPlan::Wait);
    // Age of an observation never advances its source position.
    assert_eq!(
        decide(&audio, peer, Some(picture), now + Duration::from_millis(80)),
        VideoPlan::Wait
    );
    let point = &mut head.device.as_mut().unwrap().sources[0];
    point.position = point.position.advance(2880.).unwrap();
    audio.head(rev, Some(head.clone()));
    assert_eq!(
        decide(&audio, peer, Some(picture), now),
        VideoPlan::Present(Some(0))
    );
    head.device.as_mut().unwrap().sources[0].position = head.device.as_ref().unwrap().sources[0]
        .position
        .advance(1440.)
        .unwrap();
    audio.head(rev, Some(head));
    assert!(matches!(
        decide(&audio, peer, Some(picture), now),
        VideoPlan::Present(Some(-30001..=-29999))
    ));
    // The public adapter consumes the same room's Audio, without opening it.
    assert!(matches!(
        audio.video_plan(peer, Some(picture)),
        VideoPlan::Present(Some(_))
    ));
}
#[test]
fn missing_stale_uncontinuous_and_unrelated_audio_clocks_keep_an_independent_preview() {
    let now = Instant::now();
    let (audio, _source, head, picture) = setup(now);
    let peer = head.device.as_ref().unwrap().sources[0].peer;
    let rev = audio.state().revision;
    for kind in 0..10 {
        let mut h = head.clone();
        let d = h.device.as_mut().unwrap();
        match kind {
            0 => d.continuous = false,
            1 => d.clock.observed -= Duration::from_millis(101),
            2 => d.clock.uncertainty = Duration::from_millis(11),
            3 => d.sources[0].received -= Duration::from_millis(501),
            4 => d.sources[0].stream = Uuid::new_v4(),
            5 => d.sources[0].peer = Uuid::new_v4(),
            6 => d.sources[0].position.sender_time = None,
            7 => {
                d.sources[0].position.sender_time =
                    Some(time(Uuid::new_v4(), b"paired", 48000, 0, now))
            }
            8 => {
                let link = Uuid::new_v4();
                d.sources[0].position.sender_time = Some(time(link, b"other cname", 48000, 0, now));
                // Same link but a distinct SDES identity is still unrelated.
                let pic = FrameTiming {
                    sender_time: Some(time(link, b"paired", 90000, 5400, now)),
                    ..picture
                };
                audio.head(rev, Some(h));
                assert_eq!(
                    decide(&audio, peer, Some(pic), now),
                    VideoPlan::Present(None)
                );
                continue;
            }
            _ => h.queued = 0,
        }
        audio.head(rev, Some(h));
        assert_eq!(
            decide(&audio, peer, Some(picture), now),
            VideoPlan::Present(None),
            "case {kind}"
        );
    }
    audio.head(rev, Some(head));
    assert_eq!(
        decide(
            &audio,
            peer,
            Some(picture),
            now + Duration::from_millis(101)
        ),
        VideoPlan::Present(None)
    );
    assert_eq!(decide(&audio, peer, None, now), VideoPlan::Present(None));
    for received in [
        now - Duration::from_millis(251),
        now + Duration::from_millis(1),
    ] {
        assert_eq!(
            decide(
                &audio,
                peer,
                Some(FrameTiming {
                    received,
                    ..picture
                }),
                now
            ),
            VideoPlan::Drop
        );
    }
}
#[test]
fn failed_replaced_muted_or_closed_audio_cannot_keep_scheduling_a_picture() {
    for kind in 0..4 {
        let now = Instant::now();
        let (audio, source, head, picture) = setup(now);
        let peer = head.device.as_ref().unwrap().sources[0].peer;
        let rev = audio.state().revision;
        audio.head(rev, Some(head));
        assert_eq!(decide(&audio, peer, Some(picture), now), VideoPlan::Wait);
        let _replacement = match kind {
            0 => {
                source.failed();
                None
            }
            1 => audio.source(peer),
            2 => {
                audio.set_enabled(false);
                audio.set_enabled(true);
                audio.ready(audio.state().revision);
                None
            }
            _ => {
                audio.close();
                None
            }
        };
        assert_eq!(
            decide(&audio, peer, Some(picture), now),
            VideoPlan::Present(None)
        );
    }
}
