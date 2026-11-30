use super::*;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Observed(Mutex<Vec<(Settings, u64, Vec<f32>)>>);
impl super::super::Observer for Observed {
    fn samples(&self, settings: Settings, position: u64, values: &[f32]) {
        self.0
            .lock()
            .unwrap()
            .push((settings, position, values.to_vec()));
    }
    fn close(&self) {}
}

#[test]
fn idle_live_timeline_uses_room_sample_positions_bounded_native_conversion_and_driver_silence() {
    for (rate, channels, tag, bits) in [(44100, 2, 3, 32), (48000, 1, 1, 24)] {
        let format = Format::parse(&tests::wave(rate, channels, tag, bits, bits)).unwrap();
        let observed = Arc::new(Observed::default());
        let origin = Instant::now() - Duration::from_secs(3);
        let at = origin + Duration::from_secs(2);
        let qpc = 9_000_000_000;
        let device = 1_234_567;
        let mut timeline = LiveTimeline::new(
            origin,
            format,
            Correlation::new(origin, at, qpc, at).unwrap(),
            observed.clone(),
        )
        .unwrap();
        let bytes = if tag == 3 {
            (0..4097)
                .flat_map(|_| [0.25f32, -0.125])
                .flat_map(f32::to_le_bytes)
                .collect::<Vec<_>>()
        } else {
            (0..4097).flat_map(|_| [0, 0, 32]).collect()
        };
        timeline
            .push(
                Packet {
                    position: device,
                    qpc_hns: qpc,
                    frames: 4097,
                    flags: DISCONTINUITY,
                    bytes: Some(&bytes),
                },
                at + Duration::from_millis(200),
            )
            .unwrap();
        timeline
            .push(
                Packet {
                    position: device + 4097,
                    qpc_hns: qpc + 4097 * 10_000_000 / u64::from(rate),
                    frames: 1024,
                    flags: SILENT,
                    bytes: None,
                },
                at + Duration::from_millis(200),
            )
            .unwrap();
        let rows = observed.0.lock().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows.iter().map(|r| r.1).collect::<Vec<_>>(),
            [
                u64::from(rate) * 2,
                u64::from(rate) * 2 + 4096,
                u64::from(rate) * 2 + 4097
            ]
        );
        assert_eq!(rows[0].2.len(), 4096 * usize::from(channels));
        assert_eq!(rows[1].2.len(), usize::from(channels));
        assert!(rows.iter().all(|r| r.0 == format.settings()));
        if channels == 2 {
            assert_eq!(&rows[0].2[..2], &[0.25, -0.125]);
        } else {
            assert!(rows[0].2.iter().all(|v| *v == 0.25));
        }
        assert!(rows[2].2.iter().all(|v| *v == 0.));
    }
}

#[test]
fn idle_live_timeline_rejects_gaps_clock_jumps_bad_pcm_and_foreign_origin_without_inventing_samples()
 {
    let origin = Instant::now() - Duration::from_secs(2);
    let at = origin + Duration::from_secs(1);
    let qpc = 1_000_000_000;
    let format = tests::float_format(48000, 1);
    for mode in 0..8 {
        let observed = Arc::new(Observed::default());
        let mut timeline = LiveTimeline::new(
            origin,
            format,
            Correlation::new(origin, at, qpc, at).unwrap(),
            observed.clone(),
        )
        .unwrap();
        let bytes = vec![0.25f32; 480]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        timeline
            .push(
                Packet {
                    position: 12345,
                    qpc_hns: qpc,
                    frames: 480,
                    flags: DISCONTINUITY,
                    bytes: Some(&bytes),
                },
                at,
            )
            .unwrap();
        let nan = vec![f32::NAN; 480]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        let packet = Packet {
            position: if mode == 0 { 12826 } else { 12825 },
            qpc_hns: match mode {
                1 => qpc,
                2 => qpc + 1_000_000,
                _ => qpc + 100_000,
            },
            frames: 480,
            flags: match mode {
                3 => DISCONTINUITY,
                4 => TIMESTAMP_ERROR,
                5 => 8,
                _ => 0,
            },
            bytes: match mode {
                6 => None,
                7 => Some(&nan),
                _ => Some(&bytes),
            },
        };
        assert!(
            timeline
                .push(packet, at + Duration::from_millis(100))
                .is_err()
        );
        assert_eq!(observed.0.lock().unwrap().len(), 1);
        assert_eq!(
            timeline.push(
                Packet {
                    position: 12825,
                    qpc_hns: qpc + 100_000,
                    frames: 480,
                    flags: 0,
                    bytes: Some(&bytes)
                },
                at + Duration::from_millis(100)
            ),
            Err(Error::State)
        );
        assert_eq!(observed.0.lock().unwrap().len(), 1);
    }
    assert!(matches!(
        LiveTimeline::new(
            origin + Duration::from_millis(1),
            format,
            Correlation::new(origin, at, qpc, at).unwrap(),
            Arc::new(Observed::default())
        ),
        Err(Error::Timestamp)
    ));
}
