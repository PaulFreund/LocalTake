use super::*;
use localtake_native_core::Quality;

#[test]
fn uhd_original_choice_keeps_host_quality_and_does_not_grant_live() {
    headless_ui(|clock| {
        let mut h = Fixture::new(clock);
        h.open();
        h.app.set_quality_index(2);
        assert_eq!(h.platform.picks(), 0);
        h.pick_original();
        assert!(h.app.get_macos_screen_error().is_empty());
        assert_eq!(h.app.get_quality_index(), 2);
        let channel = h.channel();
        assert!(channel.ready());
        assert!(!h.screen.state().enabled);
        let specs = h.selection.lock().unwrap().specs();
        let settings = specs
            .iter()
            .find_map(|spec| match spec {
                crate::media_recorder::Spec::MacScreen { settings, .. } => {
                    Some(settings(Quality::P2160))
                }
                _ => None,
            })
            .unwrap();
        assert_eq!((settings.width, settings.height), (3840, 2160));
        assert_eq!(settings.bitrate, 50_000_000);
        assert_eq!(settings.rate_num, 30);
        assert_eq!(h.platform.picks(), 1);
        h.app.invoke_cancel_macos_screen();
        h.clock.until(|| channel.closed());
    });
}
