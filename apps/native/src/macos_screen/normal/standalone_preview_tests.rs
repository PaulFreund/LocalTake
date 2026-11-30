use super::*;
use crate::macos_screen::stream::{Color, Progress};

impl Fixture {
    fn standalone(&mut self) {
        self.open();
        self.app.invoke_choose_macos_screen_preview(true);
        self.clock.until(|| self.platform.picks() == 1);
        self.platform.complete(0, Ok(()));
        self.clock
            .until(|| self.platform.0.borrow().probes.len() == 1);
        self.clock
            .until(|| self.platform.probe(0).shared.lock().progress() == Progress::Running);
        self.clock.until(|| self.app.get_macos_screen_preview());
        self.clock
            .until(|| self.platform.probe(0).emit([9, 41, 107, 255], Color::Srgb));
        self.clock.until(|| self.app.get_screen_has_frame());
    }
}
#[test]
fn normal_local_selection_automatically_shows_only_its_preview_and_pause_stops_capture() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.app.invoke_choose_macos_screen_preview(true);
        assert_eq!(h.platform.picks(), 0);
        h.standalone();
        let probe = h.platform.probe(0);
        assert!(!h.screen.state().enabled && !h.screen.state().active);
        assert!(h.selection.lock().unwrap().macos_screen_channel().is_none());
        assert!(h.platform.0.borrow().factories.is_empty());
        assert_eq!(
            (
                h.app.get_screen_image().size().width,
                h.app.get_screen_image().size().height
            ),
            (320, 180)
        );
        h.app.invoke_grant_macos_screen_preview(false);
        assert!(!h.app.get_screen_has_frame());
        assert!(!h.app.get_macos_screen_preview());
        h.clock
            .until(|| probe.disposed.load(Ordering::Acquire) == 1);
        h.clock
            .until(|| !h.app.get_macos_screen_preview_available());
        h.app.invoke_grant_macos_screen_preview(true);
        assert!(!h.app.get_macos_screen_preview());
        assert_eq!(h.platform.picks(), 1);
        h.app.invoke_choose_macos_screen_preview(false);
        h.clock.until(|| h.platform.picks() == 2);
        assert!(!h.app.get_macos_screen_preview());
        h.platform.complete(1, Ok(()));
        h.clock.until(|| h.app.get_macos_screen_preview());
        assert_eq!(h.platform.0.borrow().probes.len(), 2);
        assert!(h.platform.0.borrow().factories.is_empty());
    });
}
#[test]
fn normal_local_selection_respects_busy_take_and_reserved_original_permissions() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.app.set_busy(true);
        h.app.invoke_choose_macos_screen_preview(false);
        assert_eq!(h.platform.picks(), 0);
        h.app.set_busy(false);
        h.app.set_macos_screen_take_active(true);
        h.app.invoke_choose_macos_screen_preview(false);
        assert_eq!(h.platform.picks(), 0);
        h.app.set_macos_screen_take_active(false);
        h.pick_original();
        let channel = h.channel();
        assert!(channel.ready());
        h.app.invoke_choose_macos_screen_preview(false);
        assert_eq!(h.platform.picks(), 1);
        assert!(channel.ready());
        assert!(!h.app.get_macos_screen_preview());
        assert!(h.platform.0.borrow().probes.is_empty());
        assert!(!h.app.get_macos_screen_error().is_empty());
    });
}
#[test]
fn normal_local_interruption_clears_pixels_and_waits_for_real_source_retirement() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.standalone();
        let p = h.platform.probe(0);
        p.hold_stop.store(true, Ordering::Release);
        h.lifecycle.suspend();
        h.lifecycle.resume();
        h.app.invoke_refresh_macos_screen();
        assert!(!h.app.get_macos_screen_preview());
        assert!(!h.app.get_screen_has_frame());
        assert!(!h.app.get_macos_screen_room_ready());
        h.clock.until(|| p.stops.load(Ordering::Acquire) > 0);
        assert_eq!(p.disposed.load(Ordering::Acquire), 0);
        h.app.invoke_choose_macos_screen_preview(true);
        assert_eq!(h.platform.picks(), 1);
        p.hold_stop.store(false, Ordering::Release);
        p.shared.lock().stopped(Ok(()));
        h.clock.until(|| p.disposed.load(Ordering::Acquire) == 1);
        assert!(h.platform.0.borrow().factories.is_empty());
    });
}
#[test]
fn normal_original_choice_from_local_preview_waits_for_its_actual_join() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.standalone();
        let p = h.platform.probe(0);
        p.hold_stop.store(true, Ordering::Release);
        h.app.invoke_choose_macos_screen(true, false);
        assert!(!h.app.get_macos_screen_preview());
        assert!(!h.app.get_screen_has_frame());
        assert_eq!(h.channel().predecessor(), None);
        for _ in 0..10 {
            h.clock.step();
        }
        assert_eq!(h.platform.picks(), 1);
        p.hold_stop.store(false, Ordering::Release);
        p.shared.lock().stopped(Ok(()));
        h.clock.until(|| h.platform.picks() == 2);
        h.platform.complete(1, Ok(()));
        h.clock.until(|| h.channel().ready());
        assert_eq!(h.channel().predecessor(), Some(Ok(())));
        assert_eq!(p.disposed.load(Ordering::Acquire), 1);
        assert!(!h.screen.state().enabled);
        assert!(!h.app.get_macos_screen_preview());
        assert!(h.platform.0.borrow().factories.is_empty());
        assert_eq!(h.platform.0.borrow().probes.len(), 1);
    });
}
