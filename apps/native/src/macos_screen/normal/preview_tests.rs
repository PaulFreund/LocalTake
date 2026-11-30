use super::*;
use crate::macos_screen::stream::{Color, Progress};

impl Fixture {
    fn preview_live(&mut self) {
        self.open();
        self.app.invoke_grant_macos_screen_live(true);
        self.app.invoke_choose_macos_screen(false, true);
        self.clock.until(|| self.platform.picks() == 1);
        self.platform.complete(0, Ok(()));
        self.clock
            .until(|| !self.platform.0.borrow().probes.is_empty());
        let probe = self.platform.probe(0);
        self.clock
            .until(|| probe.shared.lock().progress() == Progress::Running);
        self.clock
            .until(|| self.app.get_macos_screen_preview_available());
        assert!(!self.app.get_macos_screen_preview());
        assert!(!self.app.get_screen_has_frame());
        self.app.invoke_grant_macos_screen_preview(true);
        assert!(self.app.get_macos_screen_preview());
        self.clock
            .until(|| probe.emit([17, 39, 111, 255], Color::Srgb));
        self.clock.until(|| self.app.get_screen_has_frame());
        let size = self.app.get_screen_image().size();
        assert_eq!((size.width, size.height), (320, 180));
    }
}
#[test]
fn preview_action_never_picks_opens_or_grants_live_or_original() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.app.invoke_grant_macos_screen_preview(true);
        assert!(!h.app.get_macos_screen_preview());
        assert!(!h.app.get_macos_screen_preview_available());
        assert!(!h.app.get_screen_has_frame());
        assert_eq!(h.platform.picks(), 0);
        assert!(h.platform.0.borrow().probes.is_empty());
        assert!(!h.screen.state().enabled);
        assert!(h.selection.lock().unwrap().macos_screen_channel().is_none());
    });
}
#[test]
fn active_preview_pause_and_new_choice_use_existing_owners_and_clear_pixels() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.preview_live();
        assert_eq!(h.platform.0.borrow().probes.len(), 1);
        assert_eq!(h.platform.0.borrow().factories.len(), 1);
        assert_eq!(h.platform.probe(0).starts.load(Ordering::Acquire), 1);
        h.app.invoke_grant_macos_screen_preview(false);
        assert!(!h.app.get_macos_screen_preview());
        assert!(!h.app.get_screen_has_frame());
        assert!(h.screen.state().enabled);
        assert_eq!(h.platform.probe(0).stops.load(Ordering::Acquire), 0);
        h.app.invoke_grant_macos_screen_preview(true);
        assert!(h.app.get_macos_screen_preview());
        h.app.invoke_choose_macos_screen(true, false);
        assert!(!h.app.get_macos_screen_preview());
        assert!(!h.app.get_screen_has_frame());
        h.clock.until(|| h.platform.picks() == 2);
        assert!(!h.app.get_macos_screen_preview());
        assert!(
            h.selection
                .lock()
                .unwrap()
                .macos_screen_channel()
                .unwrap()
                .ready()
        );
    });
}
#[test]
fn interruption_clears_preview_and_cannot_reenable_the_previous_scope() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.preview_live();
        h.lifecycle.suspend();
        h.lifecycle.resume();
        h.app.invoke_refresh_macos_screen();
        assert!(!h.app.get_macos_screen_preview());
        assert!(!h.app.get_macos_screen_preview_available());
        assert!(!h.app.get_screen_has_frame());
        h.app.invoke_grant_macos_screen_preview(true);
        assert!(!h.app.get_macos_screen_preview());
        assert_eq!(h.platform.picks(), 1);
    });
}
