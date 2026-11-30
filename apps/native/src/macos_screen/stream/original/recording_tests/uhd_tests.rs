use super::*;

fn uhd() -> Settings {
    Settings {
        width: 3840,
        height: 2160,
        rate_num: 30,
        rate_den: 1,
        bitrate: 50_000_000,
    }
}

#[test]
fn uhd_original_keeps_geometry_sps_raw_facts_and_saved_archive_after_reopen() {
    let s = uhd();
    let mut h = Harness::with_span(s, 250);
    let mut source = h.source(s);
    let (shared, mut originals) = fixture(&h.plan, s, 7);
    let first = h.first();
    let duration = (h.end() - first) as u32;
    send(
        &shared,
        &mut originals,
        &h.plan,
        &mut source,
        first,
        0,
        duration,
    );
    source.source_done();
    h.input.stop(h.stop.clone()).unwrap();
    let report = h.finish(true, 1);
    assert_eq!(h.track.width, Some(3840));
    assert_eq!(h.track.height, Some(2160));
    assert_eq!(h.track.bitrate, Some(50_000_000.));
    let input = h.factory.inputs();
    assert_eq!(input.len(), 2); // discarded codec probe, then one real input
    assert_eq!(input[1].2.len(), 12_441_600);
    assert_eq!(input[1].0.timestamp_us, first);
    assert_eq!(input[1].0.duration_us, duration);
    let payload = payloads(&h.segment_bytes(&report));
    assert_eq!(payload.len(), 1);
    assert_eq!(
        i64::from_be_bytes(payload[0][17..25].try_into().unwrap()),
        9_007_199_254_740_993
    );
    assert_eq!(
        u64::from_be_bytes(payload[0][121..129].try_into().unwrap()),
        first * 1000
    );
    let Harness {
        worker,
        archive,
        root,
        recording,
        track,
        ..
    } = h;
    drop(worker);
    drop(archive);
    let reopened = Archive::open(root.path()).unwrap();
    let again = reopened
        .scan(recording.recording_id, recording.participant_id)
        .unwrap();
    assert!(again.complete);
    assert_eq!(again.segments, report.segments);
    // Compare at the durable JSON boundary, including its f64 clock roundtrip.
    let expected: Track = serde_json::from_slice(&serde_json::to_vec(&track).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&again.tracks[0]).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
}

#[test]
fn uhd_original_retains_sixteen_mib_queue_and_reports_pressure_as_partial() {
    pressure(uhd(), 1);
}
