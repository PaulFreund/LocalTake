//! Normal callbacks with held real producer/SDK retirement; no window is shown.
use super::*;
struct Release(Probe);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.hold_pause(false);
        self.0.hold_close(false);
    }
}
#[test]
fn live_before_take_pauses_sdk_and_waits_for_actual_drain_before_callback_resume() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        let (scope, channel, screen) = super::live_tests::room(&f);
        let probe = f.activity.probe.clone();
        let _release = Release(probe.clone());
        f.clock.until(|| probe.count("qualified") == 1);
        assert!(channel.ready(), "room Live must not consume the original");
        assert_eq!(f.activity.claims.get(), 1);
        assert!(f.app.get_screen_recording_selected());
        probe.hold_pause(true);
        f.app.invoke_toggle_screen_live();
        f.clock.until(|| probe.count("pause") == 1);
        assert!(!screen.state().enabled);
        // Rapid explicit resume does not skip the old consumer's native drain.
        f.app.invoke_toggle_screen_live();
        for _ in 0..20 {
            f.clock.step();
            f.ui.poll();
        }
        assert_eq!(probe.count("qualified"), 1);
        assert!(channel.ready());
        assert!(!f.lease().closing());
        probe.hold_pause(false);
        f.clock.until(|| probe.count("qualified") == 2);
        assert_eq!(f.activity.claims.get(), 1);
        assert!(channel.ready());
        super::live_tests::close(&f, scope);
        assert!(!screen.state().enabled);
    });
}
