use super::*;
use crate::{
    media_clock::SampleTime,
    playback::{Audio, OutputHead},
};
use uuid::Uuid;
#[test]
fn device_units_are_normalized_with_integer_arithmetic_and_original_observation_age() {
    let now = Instant::now();
    let p = DevicePosition {
        ticks: 384_001,
        frequency: 384_000,
        qpc: 1,
        observed: now,
        uncertainty: Duration::ZERO,
    };
    assert_eq!(p.frame(), Some((48000, 0.125)));
    assert_eq!(
        DevicePosition {
            ticks: 22050,
            frequency: 44100,
            ..p
        }
        .frame(),
        Some((24000, 0.))
    );
    assert_eq!(
        DevicePosition {
            ticks: u64::MAX,
            frequency: 48000,
            ..p
        }
        .frame(),
        Some((u64::MAX, 0.))
    );
    assert!(
        DevicePosition {
            ticks: u64::MAX,
            frequency: 1,
            ..p
        }
        .frame()
        .is_none()
    );
    assert!(DevicePosition { frequency: 0, ..p }.frame().is_none());
    assert!(p.fresh(now));
    assert!(!DevicePosition { qpc: 0, ..p }.fresh(now));
    assert!(
        !DevicePosition {
            observed: now + Duration::from_secs(1),
            ..p
        }
        .fresh(now)
    );
    assert!(!p.fresh(now + Duration::from_millis(101)));
    assert!(
        !DevicePosition {
            uncertainty: Duration::from_millis(11),
            ..p
        }
        .fresh(now)
    );
}
#[test]
fn device_source_points_keep_input_age_and_cannot_revive_muted_failed_or_replaced_streams() {
    let audio = Audio::available();
    audio.set_enabled(true);
    let rev = audio.state().revision;
    audio.ready(rev);
    let source = audio.source(Uuid::new_v4()).unwrap();
    let batch = audio.take(rev).unwrap().pop().unwrap();
    let now = Instant::now();
    let point = OutputPoint {
        peer: batch.peer,
        stream: batch.stream,
        position: SampleTime {
            timestamp: 17,
            fraction: 0.5,
            sender_time: None,
        },
        received: now - Duration::from_millis(500),
    };
    let clock = DevicePosition {
        ticks: 480,
        frequency: 48000,
        qpc: 1,
        observed: now,
        uncertainty: Duration::ZERO,
    };
    let head = OutputHead {
        frame: 960,
        queued: 960,
        observed: now,
        uncertainty: Duration::ZERO,
        sources: vec![point.clone()],
        device: Some(DeviceHead {
            clock,
            continuous: true,
            sources: vec![point.clone()],
        }),
    };
    audio.head(rev, Some(head.clone()));
    let state = audio.state().head.unwrap();
    assert!(
        state.sources.is_empty(),
        "client point has its own shorter input-age limit"
    );
    assert_eq!(state.device.unwrap().sources[0].received, point.received);
    for kind in 0..4 {
        let mut bad = head.clone();
        let d = bad.device.as_mut().unwrap();
        match kind {
            0 => d.continuous = false,
            1 => d.sources[0].received -= Duration::from_millis(101),
            2 => d.sources[0].stream = Uuid::new_v4(),
            _ => d.clock.ticks = 961,
        };
        audio.head(rev, Some(bad));
        assert!(
            audio
                .state()
                .head
                .unwrap()
                .device
                .unwrap()
                .sources
                .is_empty()
        );
    }
    let replacement = audio.source(batch.peer).unwrap();
    drop(source);
    audio.head(rev, Some(head.clone()));
    assert!(
        audio
            .state()
            .head
            .unwrap()
            .device
            .unwrap()
            .sources
            .is_empty()
    );
    let mut current = head.clone();
    current.device.as_mut().unwrap().sources[0].stream = audio.take(rev).unwrap()[0].stream;
    audio.head(rev, Some(current));
    assert_eq!(audio.state().head.unwrap().device.unwrap().sources.len(), 1);
    replacement.failed();
    assert!(
        audio
            .state()
            .head
            .unwrap()
            .device
            .unwrap()
            .sources
            .is_empty()
    );
    audio.set_enabled(false);
    audio.set_enabled(true);
    audio.ready(audio.state().revision);
    audio.head(rev, Some(head));
    assert!(audio.state().head.is_none());
    audio.close();
    assert!(audio.state().head.is_none());
}
