use super::*;
#[test]
fn original_thumbnail_neither_reacquires_static_content_nor_changes_durable_completion() {
    let mut h = H::new(1400);
    let preview = h.control.preview();
    assert!(preview.set_enabled(true));
    assert_eq!(h.p.starts.load(Ordering::Acquire), 0);
    h.begin();
    h.emit(41);
    let mut image = None;
    wait(|| {
        h.source.progress();
        image = preview.take();
        image.is_some()
    });
    assert!(
        image
            .unwrap()
            .rgb
            .chunks_exact(3)
            .all(|p| p == [30, 20, 41])
    );
    wait(|| {
        h.source.progress();
        h.b.factory.inputs().len() >= 3
    });
    assert!(preview.take().is_none()); // Original presentation holds are not acquisitions.
    assert!(preview.set_enabled(false));
    assert_eq!(h.p.stops.load(Ordering::Acquire), 0);
    assert_eq!(h.p.starts.load(Ordering::Acquire), 1);
    assert_eq!(h.stopped(), Ok(()));
    assert!(preview.closed());
    assert!(!preview.set_enabled(true));
    assert!(h.control.worker_joined());
    let frames = h.b.factory.inputs().len() as u64 - 1;
    assert!(frames >= 2);
    let report = h.b.finish(true, frames);
    assert!(report.complete);
}
