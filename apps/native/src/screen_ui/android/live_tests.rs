//! Normal ScreenUi + DeviceUi callbacks; no window, device query or codec opens.
use super::*;
pub(super) fn room(
    f: &Fixture,
) -> (
    source_choices::Consent,
    Channel,
    localtake_native_core::live::Screen,
) {
    f.pick();
    f.accept();
    assert!(!f.app.get_screen_live_requested());
    assert!(f.app.get_screen_live_can_request());
    f.app.invoke_choose_screen_live(true);
    assert!(f.app.get_screen_live_requested());
    let (_, mut scope) = source_choices::freeze(f.selection.clone()).unwrap();
    let screen = localtake_native_core::live::Screen::default();
    scope.bind_screen(screen.clone());
    scope.bind_android_scope(Instant::now());
    f.app.set_source_choice_locked(true);
    f.clock.until(|| {
        f.ui.poll();
        f.ui.channel.borrow().is_some()
    });
    let channel = f.ui.channel.borrow().clone().unwrap();
    (scope, channel, screen)
}
pub(super) fn close(f: &Fixture, scope: source_choices::Consent) {
    let closing = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(scope.close_android_sources());
        scope
    });
    f.clock.until(|| {
        f.ui.poll();
        f.ui.native_empty()
    });
    f.activity.phase.set(0);
    f.clock.until(|| {
        f.ui.poll();
        closing.is_finished()
    });
    drop(closing.join().unwrap());
    f.ui.poll();
    f.close();
}
#[test]
fn original_consent_does_not_grant_live_and_room_callbacks_only_change_its_live_permission() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        f.app.invoke_choose_screen_live(true);
        assert!(!f.app.get_screen_live_requested());
        let (scope, channel, screen) = room(&f);
        assert!(screen.state().allowed && screen.state().enabled);
        assert!(!screen.state().active);
        assert!(f.selection.lock().unwrap().locked());
        f.app.invoke_choose_screen_live(false);
        assert!(!screen.state().enabled);
        assert!(!f.app.get_screen_live_requested());
        assert!(!f.lease().closing());
        assert!(channel.ready());
        f.app.invoke_choose_screen_live(true);
        assert!(screen.state().enabled && f.app.get_screen_live_requested());
        let first = screen.capture_revision().unwrap();
        f.app.invoke_toggle_screen_live();
        assert!(!screen.state().enabled);
        f.app.invoke_toggle_screen_live();
        assert_ne!(screen.capture_revision(), Some(first));
        assert!(f.app.get_screen_live_requested());
        f.clock.until(|| f.activity.probe.count("qualified") >= 1);
        assert!(
            channel.ready(),
            "idle Live must not consume the Original binding"
        );
        assert!(f.app.get_screen_recording_selected());
        close(&f, scope);
        assert!(!screen.state().enabled);
    });
}
#[test]
fn next_android_selection_and_original_consent_require_a_fresh_live_choice_in_the_same_room() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        let (scope, first, screen) = room(&f);
        let old = f.lease();
        first.request_close();
        f.clock.until(|| {
            f.ui.poll();
            first.completion().is_some()
        });
        assert!(!screen.state().enabled);
        assert!(!f.app.get_screen_live_requested());
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            old.released() && f.ui.request.get() == 0
        });
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 2);
        assert!(!f.app.get_screen_live_requested());
        assert!(!screen.state().enabled);
        f.activity.phase.set(2);
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_recording_ready()
        });
        f.accept();
        f.clock.until(|| {
            f.ui.poll();
            f.ui.channel.borrow().is_some()
        });
        assert!(!f.app.get_screen_live_requested());
        assert!(!screen.state().enabled);
        f.app.invoke_choose_screen_live(true);
        assert!(f.app.get_screen_live_requested() && screen.state().enabled);
        assert_ne!(f.lease().revision(), old.revision());
        close(&f, scope);
    });
}
#[test]
fn room_close_revokes_live_before_waiting_for_native_and_service_and_late_checkbox_cannot_reenable()
{
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        let (scope, _, screen) = room(&f);
        let lease = f.lease();
        f.activity.probe.hold_close(true);
        let closing = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(scope.close_android_sources());
            scope
        });
        f.clock.until(|| {
            f.ui.poll();
            lease.closing()
        });
        assert!(!screen.state().enabled);
        assert!(!lease.released());
        assert!(!closing.is_finished());
        f.app.invoke_choose_screen_live(true);
        assert!(!screen.state().enabled);
        assert!(!f.app.get_screen_live_requested());
        f.activity.probe.hold_close(false);
        f.clock.until(|| {
            f.ui.poll();
            f.ui.native_empty()
        });
        assert!(!closing.is_finished());
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            closing.is_finished()
        });
        drop(closing.join().unwrap());
        f.ui.poll();
        f.close();
    });
}
