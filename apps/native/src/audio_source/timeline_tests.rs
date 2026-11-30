use super::super::super::media_take::{
    Input, Take, TrackSpec,
    tests::{prepared_plan, start_plan},
};
use super::*;
use localtake_native_core::{PreparedTake, originals::Archive};
use std::sync::Arc;

#[test]
fn failure_snapshot_separates_adjacent_clock_errors_and_retains_the_accepted_prefix() {
    let origin = Instant::now();
    let first_at = origin + Duration::from_millis(100);
    let qpc = 10_000_000;
    for (offset_hns, now_ms, kind) in [
        (-1i64, 110u64, "previous"),
        (100_000, 104, "future"),
        (100_000, 1111, "old"),
        (130_000, 120, "anchor"),
    ] {
        let mut packets = Packets::new(
            float_format(48000, 1),
            Correlation::new(origin, first_at, qpc, first_at).unwrap(),
        );
        let mut accepted = 0;
        packets
            .push(
                Packet {
                    position: 0,
                    qpc_hns: qpc,
                    frames: 480,
                    flags: SILENT,
                    bytes: None,
                },
                first_at,
                |_, _, values| {
                    accepted += values.len();
                    Ok(())
                },
            )
            .unwrap();
        let next_hns = (qpc as i64 + offset_hns) as u64;
        let now = origin + Duration::from_millis(now_ms);
        assert_eq!(
            packets.push(
                Packet {
                    position: 480,
                    qpc_hns: next_hns,
                    frames: 480,
                    flags: SILENT,
                    bytes: None,
                },
                now,
                |_, _, values| {
                    accepted += values.len();
                    Ok(())
                },
            ),
            Err(Error::Timestamp),
            "{kind}"
        );
        let state = packets.clock_snapshot(next_hns, now);
        assert_eq!(state.anchor, Some((0, qpc)));
        assert_eq!(state.expected_position, Some(480));
        assert_eq!(state.previous_hns, Some(qpc));
        assert_eq!(state.now_local_ns, Some(u128::from(now_ms) * 1_000_000));
        assert_eq!(
            state.sample_local_ns,
            100_000_000 + i128::from(offset_hns) * 100
        );
        match kind {
            "previous" => assert!(next_hns <= state.previous_hns.unwrap()),
            "future" => assert!(state.sample_local_ns - now_ms as i128 * 1_000_000 > 5_000_000),
            "old" => assert!(now_ms as i128 * 1_000_000 - state.sample_local_ns > 1_000_000_000),
            "anchor" => assert!(offset_hns.abs_diff(100_000) > 20_100),
            _ => unreachable!(),
        }
        assert_eq!(accepted, 480);
        assert_eq!(
            packets.push(
                Packet {
                    position: 480,
                    qpc_hns: qpc + 100_000,
                    frames: 480,
                    flags: SILENT,
                    bytes: None
                },
                first_at + Duration::from_millis(10),
                |_, _, _| panic!("failed timeline emitted another sample"),
            ),
            Err(Error::State)
        );
    }
}

pub(crate) fn wave(rate: u32, channels: u16, tag: u16, bits: u16, valid: u16) -> Vec<u8> {
    let extended = valid != bits;
    let mut bytes = vec![0; if extended { 40 } else { 18 }];
    bytes[0..2].copy_from_slice(&(if extended { 0xfffeu16 } else { tag }).to_le_bytes());
    bytes[2..4].copy_from_slice(&channels.to_le_bytes());
    bytes[4..8].copy_from_slice(&rate.to_le_bytes());
    bytes[8..12].copy_from_slice(&(rate * u32::from(channels) * u32::from(bits / 8)).to_le_bytes());
    bytes[12..14].copy_from_slice(&(channels * (bits / 8)).to_le_bytes());
    bytes[14..16].copy_from_slice(&bits.to_le_bytes());
    if extended {
        bytes[16..18].copy_from_slice(&22u16.to_le_bytes());
        bytes[18..20].copy_from_slice(&valid.to_le_bytes());
        bytes[24..28].copy_from_slice(&u32::from(tag).to_le_bytes());
        bytes[28..40].copy_from_slice(&[0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
    }
    bytes
}
pub(crate) fn float_format(rate: u32, channels: u16) -> Format {
    Format::parse(&wave(rate, channels, 3, 32, 32)).unwrap()
}
pub(crate) fn first_at(start: &StartedTake, format: Format) -> Instant {
    let sample =
        (start.local_start_ms() * f64::from(format.settings().sample_rate) / 1000.).ceil() as u128;
    let ns = (sample * 1_000_000_000).div_ceil(u128::from(format.settings().sample_rate));
    start.prepared().origin() + Duration::from_nanos(ns as u64)
}
pub(crate) async fn writer(
    plan: PreparedTake,
    format: Format,
) -> (tempfile::TempDir, Arc<Archive>, Take, audio_worker::Input) {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let take = Take::prepare(
        archive.clone(),
        plan,
        "Synthetic input".into(),
        vec![TrackSpec::Audio {
            label: "Synthetic input".into(),
            settings: format.settings(),
        }],
    )
    .await
    .unwrap();
    let Input::Audio(input) = take.inputs().remove(0) else {
        unreachable!()
    };
    (root, archive, take, input)
}
#[test]
fn native_pcm_conversion_preserves_sign_channel_order_and_left_aligned_valid_bits() {
    for (bits, valid, bytes, expected) in [
        (
            8,
            8,
            vec![0, 128, 255, 64],
            vec![-1., 0., 127. / 128., -0.5],
        ),
        (
            16,
            16,
            [-32768i16, 0, 32767, 16384]
                .into_iter()
                .flat_map(i16::to_le_bytes)
                .collect(),
            vec![-1., 0., 32767. / 32768., 0.5],
        ),
        (
            24,
            24,
            vec![0, 0, 128, 0, 0, 0, 255, 255, 127, 0, 0, 64],
            vec![-1., 0., 8388607. / 8388608., 0.5],
        ),
        (
            32,
            24,
            [i32::MIN, 0, 0x7fffff00, 0x40000000]
                .into_iter()
                .flat_map(i32::to_le_bytes)
                .collect(),
            vec![-1., 0., 8388607. / 8388608., 0.5],
        ),
        (
            32,
            32,
            [i32::MIN, 0, i32::MAX, 0x40000000]
                .into_iter()
                .flat_map(i32::to_le_bytes)
                .collect(),
            vec![-1., 0., 1., 0.5],
        ),
    ] {
        let format = Format::parse(&wave(44100, 2, 1, bits, valid)).unwrap();
        assert_eq!(format.convert(&bytes).unwrap(), expected);
        assert_eq!(
            format.settings(),
            Settings {
                sample_rate: 44100,
                channels: 2
            }
        );
    }
    for bits in [32, 64] {
        let format = Format::parse(&wave(48000, 2, 3, bits, bits)).unwrap();
        let bytes = if bits == 32 {
            [-0.5f32, 2.]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect::<Vec<_>>()
        } else {
            [-0.5f64, 2.]
                .into_iter()
                .flat_map(f64::to_le_bytes)
                .collect()
        };
        assert_eq!(format.convert(&bytes).unwrap(), [-0.5, 2.]);
    }
}
#[test]
fn unsupported_formats_malformed_blocks_and_nonfinite_pcm_are_rejected() {
    for bytes in [
        wave(48000, 1, 1, 64, 64),
        wave(384000, 1, 3, 32, 32),
        wave(48000, 9, 3, 32, 32),
        vec![0; 17],
    ] {
        assert!(Format::parse(&bytes).is_err());
    }
    let f = float_format(48000, 2);
    for bytes in [
        vec![],
        vec![0; 4],
        vec![0; 4097 * 8],
        [f32::NAN, 0.]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect(),
    ] {
        assert_eq!(f.convert(&bytes), Err(Error::Input));
    }
    let f = Format::parse(&wave(48000, 1, 3, 64, 64)).unwrap();
    for value in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, f64::MAX] {
        assert_eq!(f.convert(&value.to_le_bytes()), Err(Error::Input));
    }
    assert_eq!(f.packet_bytes(0), Err(Error::Input));
    assert_eq!(f.packet_bytes(48001), Err(Error::Input));
    assert_eq!(
        Format::parse(&wave(192000, 8, 3, 64, 64))
            .unwrap()
            .packet_bytes(192000),
        Err(Error::Input)
    );
}
#[test]
fn qpc_correlation_uses_100ns_units_and_rejects_unmeasured_stale_or_future_time() {
    let origin = Instant::now();
    let before = origin + Duration::from_millis(100);
    let after = before + Duration::from_micros(200);
    let qpc = 9_000_000_000;
    let c = Correlation::new(origin, before, qpc, after).unwrap();
    assert_eq!(
        c.instant(qpc + 12345, after).unwrap(),
        before + Duration::from_nanos(100000 + 1234500)
    );
    assert!(Correlation::new(origin, before, qpc, before + Duration::from_micros(5001)).is_err());
    assert!(Correlation::new(origin, before, 0, after).is_err());
    assert!(Correlation::new(origin, before, qpc, origin).is_err());
    assert!(Correlation::new(origin, origin - Duration::from_micros(1), qpc, origin).is_err());
    assert!(c.instant(0, after).is_err());
    assert!(c.instant(qpc + 60_000, after).is_err());
    assert!(c.instant(qpc, before + Duration::from_secs(2)).is_err());
    assert!(c.instant(qpc - 2_000_000, after).is_err());
}
#[tokio::test(flavor = "current_thread")]
async fn counter_or_qpc_fault_drains_only_the_accepted_prefix_and_cannot_be_saved() {
    let format = float_format(48000, 1);
    for mode in 0..7 {
        let (clock, plan, wire) = prepared_plan();
        let (root, archive, mut take, samples) = writer(plan.clone(), format).await;
        // Like the coordinator, issue Start after durable writer preparation.
        // These fault cases test timestamps/prefix drain, not setup latency.
        let (start, stop) = start_plan(&clock, &plan, wire);
        take.start(start.clone()).unwrap();
        let at = first_at(&start, format);
        let qpc = 9_000_000_000;
        let mut timeline = Timeline::new(
            start,
            format,
            Correlation::new(plan.origin(), at, qpc, at).unwrap(),
        )
        .unwrap();
        let values = vec![0u8; 480 * 4];
        timeline
            .push(
                &samples,
                Packet {
                    position: 10000,
                    qpc_hns: qpc,
                    frames: 480,
                    flags: DISCONTINUITY,
                    bytes: Some(&values),
                },
                at,
            )
            .unwrap();
        let mut packet = Packet {
            position: 10480,
            qpc_hns: qpc + 100_000,
            frames: 480,
            flags: 0,
            bytes: Some(&values),
        };
        match mode {
            0 => packet.position += 1,
            1 => packet.position -= 1,
            2 => packet.qpc_hns = qpc - 1,
            3 => packet.qpc_hns = 0,
            4 => packet.flags = TIMESTAMP_ERROR,
            5 => packet.flags = DISCONTINUITY,
            _ => packet.qpc_hns += 60_000,
        }
        assert_eq!(
            timeline.push(&samples, packet, at + Duration::from_millis(20)),
            Err(Error::Timestamp)
        );
        assert_eq!(
            timeline.push(
                &samples,
                Packet {
                    position: 10480,
                    qpc_hns: qpc + 100_000,
                    frames: 480,
                    flags: 0,
                    bytes: Some(&values)
                },
                at + Duration::from_millis(20)
            ),
            Err(Error::State)
        );
        let report = take.close(Some(stop)).await.unwrap();
        assert!(!report.complete);
        assert_eq!(report.segments.len(), 1);
        assert_eq!(report.segments[0].sample_count, Some(480));
        assert_eq!(report.recording.track_ids.len(), 1);
        assert!(std::fs::read_dir(root.path()).is_ok());
        drop(take);
        drop(archive);
    }
}
#[tokio::test(flavor = "current_thread")]
async fn only_explicit_driver_silence_is_saved_and_packet_splits_preserve_exact_counters() {
    let format = float_format(44100, 2);
    let (clock, plan, wire) = prepared_plan();
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let (start, _) = start_plan(&clock, &plan, wire);
    take.start(start.clone()).unwrap();
    let at = first_at(&start, format);
    let qpc = 9_000_000_000;
    let mut timeline = Timeline::new(
        start,
        format,
        Correlation::new(plan.origin(), at, qpc, at).unwrap(),
    )
    .unwrap();
    timeline
        .push(
            &samples,
            Packet {
                position: 123456,
                qpc_hns: qpc,
                frames: 8193,
                flags: SILENT | DISCONTINUITY,
                bytes: None,
            },
            at,
        )
        .unwrap();
    let report = take.close(None).await.unwrap();
    assert_eq!(report.segments.len(), 1);
    assert_eq!(report.segments[0].sample_count, Some(8193));
    assert!(report.segments[0].sample_start.is_some());
    assert!(!report.complete);
    assert!(report.issues.iter().all(|i| !i.contains("Sampleclock")));
}

#[tokio::test(flavor = "current_thread")]
async fn observed_android_stamp_jump_preserves_only_the_accepted_stereo_prefix() {
    use super::super::super::android_audio_contract::sample_time_ns;
    // Actual API36 virtual-input observations, not read-arrival timestamps:
    // 1,024 contiguous frames but 49.7997 ms instead of 21.3333 ms between
    // their mapped starts. A zero XRun count cannot make this clock reliable.
    let first_qpc = sample_time_ns(0, 1201, 438_653_043_000, 48000).unwrap() / 100;
    let next_qpc = sample_time_ns(1024, 3480, 438_728_988_500, 48000).unwrap() / 100;
    assert_eq!(first_qpc, 4_386_280_221);
    assert_eq!(next_qpc - first_qpc, 497_997);
    let format = float_format(48000, 2);
    let (clock, plan, wire) = prepared_plan();
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let (start, stop) = start_plan(&clock, &plan, wire);
    take.start(start.clone()).unwrap();
    let at = first_at(&start, format);
    let mut timeline = Timeline::new(
        start,
        format,
        Correlation::new(plan.origin(), at, first_qpc, at).unwrap(),
    )
    .unwrap();
    let bytes: Vec<_> = [0.25f32, -0.5]
        .into_iter()
        .cycle()
        .take(2048)
        .flat_map(f32::to_le_bytes)
        .collect();
    timeline
        .push(
            &samples,
            Packet {
                position: 0,
                qpc_hns: first_qpc,
                frames: 1024,
                flags: 0,
                bytes: Some(&bytes),
            },
            at,
        )
        .unwrap();
    assert_eq!(
        timeline.push(
            &samples,
            Packet {
                position: 1024,
                qpc_hns: next_qpc,
                frames: 1024,
                flags: 0,
                bytes: Some(&bytes),
            },
            at + Duration::from_millis(80),
        ),
        Err(Error::Timestamp)
    );
    // A later plausible timestamp must not resurrect the failed track.
    assert_eq!(
        timeline.push(
            &samples,
            Packet {
                position: 1024,
                qpc_hns: first_qpc + 213_333,
                frames: 1024,
                flags: 0,
                bytes: Some(&bytes),
            },
            at + Duration::from_millis(80),
        ),
        Err(Error::State)
    );
    let report = take.close(Some(stop)).await.unwrap();
    assert!(!report.complete);
    assert_eq!(report.segments.len(), 1);
    assert_eq!(report.segments[0].sample_count, Some(1024));
    assert_eq!(report.segments[0].byte_length, 8248);
}
