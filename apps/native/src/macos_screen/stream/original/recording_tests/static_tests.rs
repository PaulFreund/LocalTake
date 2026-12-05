//! Held presentations keep exactly one acquisition and versioned raw facts.
use super::*;
fn copy(
    shared: &Arc<Shared>,
    originals: &mut Originals,
    plan: &PreparedTake,
    at: u64,
    index: u64,
) -> Arc<OriginalCopy> {
    emit(shared, plan, at, index);
    Arc::new(OriginalCopy::new(&originals.take().unwrap().unwrap()).unwrap())
}
#[test]
fn held_packets_keep_raw_acquisition_and_mark_only_presentation_as_held() {
    // Keep the last held packet below the limit after rounding both clock boundaries.
    let mut h = Harness::with_span(settings(), 900);
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    let image = copy(&shared, &mut originals, &h.plan, h.first(), 0);
    let durations = [250_000, 250_000, (h.end() - h.first() - 500_000) as u32];
    let mut at = h.first();
    for d in durations {
        source.present(image.clone(), at, d, None).unwrap();
        at += u64::from(d);
    }
    source.source_done();
    h.input.stop(h.stop.clone()).unwrap();
    let report = h.finish(true, 3);
    let values = payloads(&h.segment_bytes(&report));
    assert_eq!(values.len(), 3);
    for (i, p) in values.iter().enumerate() {
        assert_eq!(p.len(), 189);
        assert_eq!(p[16], 2);
        assert_eq!(&p[17..162], &values[0][17..162]);
        assert_eq!(u64::from_be_bytes(p[137..145].try_into().unwrap()), 1);
        assert_eq!(p[188], u8::from(i > 0));
        assert_eq!(
            u64::from_be_bytes(p[162..170].try_into().unwrap()),
            h.first() + i as u64 * 250_000
        );
        assert_eq!(
            u32::from_be_bytes(p[170..174].try_into().unwrap()),
            durations[i]
        );
    }
    assert_eq!(
        Arc::strong_count(&image),
        1,
        "queue/mux/source keep no hidden pixel owner after join"
    );
    let inputs = h.factory.inputs();
    assert!(inputs[1..].iter().all(|f| f.2 == inputs[1].2));
    assert_eq!(
        h.track.settings["nativeMacScreenHold"],
        "same-qualified-acquisition-max500ms-lookahead100ms-idr2s-v1"
    );
}
#[test]
fn a_second_copy_with_equal_raw_facts_cannot_impersonate_the_held_image() {
    let mut h = Harness::new(settings());
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    emit(&shared, &h.plan, h.first(), 0);
    let frame = originals.take().unwrap().unwrap();
    let image = Arc::new(OriginalCopy::new(&frame).unwrap());
    let other = Arc::new(OriginalCopy::new(&frame).unwrap());
    source.present(image, h.first(), 250_000, None).unwrap();
    assert_eq!(
        source.present(other, h.first() + 250_000, 250_000, None),
        Err(worker::Error::Input)
    );
    drop(source);
    h.finish(false, 1);
}
#[test]
fn held_admission_rejects_first_held_rewind_gap_and_oversized_interval() {
    for case in 0..4 {
        let mut h = Harness::new(settings());
        let mut source = h.source(settings());
        let (shared, mut originals) = fixture(&h.plan, settings(), 7);
        let image = copy(&shared, &mut originals, &h.plan, h.first(), 0);
        if case > 0 {
            source
                .present(image.clone(), h.first(), 250_000, None)
                .unwrap();
        }
        let (at, duration) = match case {
            0 => (h.first() + 1, 1),
            1 => (h.first() + 249_999, 1),
            2 => (h.first() + 250_001, 1),
            _ => (h.first() + 250_000, 500_001),
        };
        assert_eq!(
            source.present(image, at, duration, None),
            Err(worker::Error::Input)
        );
        drop(source);
        // The worker must close negatively even without a completed sample.
        let out = h.worker.close_blocking().unwrap();
        assert_ne!(out.status.state, State::Saved);
        assert!(out.status.error.is_some());
        assert_eq!(out.status.frames, u64::from(case > 0));
    }
}
#[test]
fn an_older_image_cannot_resume_holding_after_a_new_acquisition() {
    let mut h = Harness::new(settings());
    let mut source = h.source(settings());
    let (shared, mut originals) = fixture(&h.plan, settings(), 7);
    let first = copy(&shared, &mut originals, &h.plan, h.first(), 0);
    source
        .present(first.clone(), h.first(), 250_000, None)
        .unwrap();
    let second = copy(&shared, &mut originals, &h.plan, h.first() + 250_000, 1);
    source
        .present(second, h.first() + 250_000, 250_000, None)
        .unwrap();
    assert_eq!(
        source.present(first, h.first() + 500_000, 250_000, None),
        Err(worker::Error::Input)
    );
    drop(source);
    h.finish(false, 2);
}
