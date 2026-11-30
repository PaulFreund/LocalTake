use super::*;
#[test]
fn live_thumbnail_pause_does_not_stop_source_and_terminal_stop_seals_all_copies() {
    let (mut source, p, view, control) = started();
    let preview = control.preview();
    assert!(preview.set_enabled(true));
    wait(|| p.emit([19, 47, 91, 255], Color::Srgb));
    let mut image = None;
    wait(|| {
        image = preview.take();
        image.is_some()
    });
    assert!(
        image
            .unwrap()
            .rgb
            .chunks_exact(3)
            .all(|p| p == [91, 47, 19])
    );
    wait(|| view.count() == 1);
    assert_eq!(p.starts.load(Ordering::Acquire), 1);
    assert_eq!(p.stops.load(Ordering::Acquire), 0);
    preview.set_enabled(false);
    wait(|| p.emit([1, 2, 3, 255], Color::Srgb));
    wait(|| view.count() == 2);
    assert!(preview.take().is_none());
    assert_eq!(p.stops.load(Ordering::Acquire), 0);
    control.stop();
    assert!(preview.closed());
    assert!(!preview.set_enabled(true));
    assert_eq!(end(&mut source), Ok(()));
    assert!(control.worker_joined());
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
}
