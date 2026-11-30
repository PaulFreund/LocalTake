use super::*;
use crate::{macos_screen::stream::codec_fixture::Series, video_encoder::Settings};
fn settings(width: u32, height: u32) -> Settings {
    Settings {
        width,
        height,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
#[test]
fn disabled_port_does_not_copy_and_thumbnail_uses_exact_srgb_source_pixels() {
    let now = Instant::now();
    let mut source = Series::new(settings(16, 16), now);
    let preview = Preview::default();
    source.frame(1, 37, |frame| preview.offer_at(frame, now));
    assert!(preview.take().is_none());
    assert!(preview.0.state.lock().unwrap().next.is_none());
    assert!(preview.set_enabled(true));
    source.frame(2, 37, |frame| preview.offer_at(frame, now));
    let image = preview.take().unwrap();
    assert_eq!((image.width, image.height), (16, 16));
    assert_eq!(image.rgb.len(), 16 * 16 * 3);
    assert!(image.rgb.chunks_exact(3).all(|p| p == [111, 18, 37]));
}
#[test]
fn one_latest_slot_and_200ms_budget_do_not_create_capture_frames_or_time() {
    let now = Instant::now();
    let mut source = Series::new(settings(16, 16), now);
    let preview = Preview::default();
    preview.set_enabled(true);
    source.frame(1, 1, |f| preview.offer_at(f, now));
    source.frame(2, 2, |f| {
        preview.offer_at(f, now + Duration::from_millis(199))
    });
    assert_eq!(&preview.take().unwrap().rgb[..3], &[3, 0, 1]);
    assert!(preview.take().is_none());
    source.frame(3, 3, |f| {
        preview.offer_at(f, now + Duration::from_millis(200))
    });
    source.frame(4, 4, |f| {
        preview.offer_at(f, now + Duration::from_millis(400))
    });
    assert_eq!(&preview.take().unwrap().rgb[..3], &[12, 2, 4]);
    assert!(preview.take().is_none());
}
#[test]
fn max_profile_thumbnail_stays_in_320_by_180_and_preserves_input() {
    let now = Instant::now();
    let mut source = Series::new(settings(1920, 1080), now);
    let preview = Preview::default();
    preview.set_enabled(true);
    source.frame(1, 79, |f| {
        let before = f.bytes().to_vec();
        let info = (f.sequence(), f.source_meta(), f.timing());
        preview.offer_at(f, now);
        assert_eq!(f.bytes(), before);
        assert_eq!((f.sequence(), f.source_meta(), f.timing()), info);
    });
    let image = preview.take().unwrap();
    assert_eq!(
        (image.width, image.height, image.rgb.len()),
        (320, 180, 172800)
    );
    assert!(image.rgb.chunks_exact(3).all(|p| p == [237, 39, 79]));
}
#[test]
fn pause_drops_pixels_and_close_cannot_rearm_through_stale_copy() {
    let now = Instant::now();
    let mut source = Series::new(settings(16, 16), now);
    let preview = Preview::default();
    let stale = preview.clone();
    assert!(preview.same_source(&stale));
    assert!(!preview.same_source(&Preview::default()));
    preview.set_enabled(true);
    source.frame(1, 1, |f| preview.offer_at(f, now));
    assert!(stale.set_enabled(false));
    assert!(preview.take().is_none());
    preview.set_enabled(true);
    source.frame(2, 2, |f| preview.offer_at(f, now));
    preview.close();
    assert!(stale.closed());
    assert!(!stale.set_enabled(true));
    assert!(stale.take().is_none());
    source.frame(3, 3, |f| stale.offer_at(f, now + PERIOD));
    assert!(preview.take().is_none());
}
#[test]
fn contended_preview_skips_without_waiting_or_mutating_acquisition() {
    let now = Instant::now();
    let mut source = Series::new(settings(16, 16), now);
    let preview = Preview::default();
    preview.set_enabled(true);
    let mut held = preview.0.state.lock().unwrap();
    source.frame(1, 1, |f| preview.offer_at(f, now));
    assert!(held.next.is_none() && held.latest.is_none());
    held.enabled = false;
    drop(held);
    assert!(preview.take().is_none());
}
