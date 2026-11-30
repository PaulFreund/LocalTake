use super::*;
fn config() -> Vec<u8> {
    vec![
        1, 66, 0xe0, 31, 0xff, 0xe1, 0, 4, 0x67, 66, 0xe0, 31, 1, 0, 2, 0x68, 1,
    ]
}
fn picture(size: usize) -> Vec<u8> {
    let mut b = (size as u32).to_be_bytes().to_vec();
    b.push(0x65);
    b.resize(size + 4, 1);
    b
}

#[test]
fn screen_consent_pause_and_old_stop_are_independent_of_camera() {
    let camera = Camera::default();
    let screen = Screen::default();
    assert!(!screen.offered() && !screen.state().allowed);
    assert!(screen.source(&config()).is_none());
    screen.set_enabled(true);
    assert!(screen.offered());
    assert!(!camera.offered());
    let old_revision = screen.capture_revision().unwrap();
    let mut old = screen.source_at_revision(old_revision, &config()).unwrap();
    let old_stop = old.stopper();
    old.frame_at_revision(old_revision, 1, true, &picture(20));
    assert!(screen.state().active);
    assert!(!camera.state().active);
    camera.set_enabled(true);
    let mut camera_source = camera.source(&config()).unwrap();
    camera_source.frame(1, true, &picture(20));
    screen.set_enabled(false);
    assert!(camera.state().active);
    assert!(!screen.state().active);
    assert!(screen.offered());
    screen.set_enabled(true);
    old.frame_at_revision(old_revision, 2, true, &picture(20));
    assert!(!screen.state().active);
    assert!(screen.source_at_revision(old_revision, &config()).is_none());
    let revision = screen.capture_revision().unwrap();
    let mut current = screen.source_at_revision(revision, &config()).unwrap();
    current.frame_at_revision(revision, 3, true, &picture(20));
    old_stop.close();
    drop(old);
    assert!(screen.state().active && camera.state().active);
    camera.set_enabled(false);
    assert!(screen.state().active);
    current.stopper().close();
    assert!(!screen.state().active);
}
#[test]
fn screen_errors_and_stale_failures_cannot_change_camera_or_replacement() {
    let camera = Camera::default();
    camera.set_enabled(true);
    let mut camera_source = camera.source(&config()).unwrap();
    camera_source.frame(1, true, &picture(20));
    let screen = Screen::default();
    screen.set_enabled(true);
    let revision = screen.capture_revision().unwrap();
    assert!(screen.source_at_revision(revision, &[]).is_none());
    assert!(screen.state().error.starts_with("Live-Bildschirm:"));
    assert!(camera.state().error.is_empty() && camera.state().active);
    let mut source = screen.source(&config()).unwrap();
    source.frame(4, true, &picture(20));
    source.frame(4, true, &picture(20));
    assert!(screen.state().error.starts_with("Live-Bildschirm:"));
    assert!(camera.state().active);
    screen.set_enabled(false);
    screen.set_enabled(true);
    let current = screen.capture_revision().unwrap();
    let previous_error = screen.state().error;
    screen.failed(revision, "stale failure");
    assert_eq!(screen.state().error, previous_error);
    assert!(screen.preparing(current));
    assert!(screen.state().error.is_empty());
}
#[test]
fn screen_encoded_queue_keeps_existing_byte_and_frame_bounds() {
    let screen = Screen::default();
    screen.set_enabled(true);
    let mut source = screen.source(&config()).unwrap();
    let bytes = picture(900_000);
    for at in 1..=80 {
        source.frame(at, true, &bytes);
    }
    let state = screen.inner.lock().unwrap();
    assert!(state.frames.len() <= MAX_FRAMES);
    assert!(state.bytes <= MAX_BYTES);
    assert!(state.frames.len() <= MAX_BYTES / bytes.len());
    drop(state);
    screen.set_enabled(false);
    assert!(screen.inner.lock().unwrap().frames.is_empty());
    assert_eq!(screen.inner.lock().unwrap().bytes, 0);
}
