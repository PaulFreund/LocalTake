//! Normal callbacks, room binding, lifecycle and Java barrier; no OS is opened.
use super::*;
#[test]
fn live_only_room_close_during_preview_drain_never_transfers_owner_early() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        f.pick();
        f.app.invoke_start_screen_preview();
        f.clock.until(|| f.activity.probe.count("start") == 1);
        f.app.invoke_choose_screen_live(true);
        let lease = f.lease();
        assert!(!lease.admitted());
        let (_, mut scope) = source_choices::freeze(f.selection.clone()).unwrap();
        scope.bind_screen(Default::default());
        scope.bind_android_scope(Instant::now());
        f.app.set_source_choice_locked(true);
        f.activity.probe.hold_pause(true);
        f.clock.until(|| {
            f.ui.poll();
            f.activity.probe.count("pause") == 1
        });
        assert!(f.ui.owner.borrow().is_some() && f.ui.construction.borrow().is_none());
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
        f.activity.phase.set(0);
        for _ in 0..10 {
            f.clock.step();
            f.ui.poll();
        }
        assert!(!closing.is_finished() && !lease.released());
        assert!(f.ui.construction.borrow().is_none());
        assert_eq!(f.activity.probe.count("qualified"), 0);
        f.activity.probe.hold_pause(false);
        f.clock.until(|| {
            f.ui.poll();
            closing.is_finished()
        });
        drop(closing.join().unwrap());
        f.ui.poll();
        assert!(lease.released());
        assert_eq!(f.activity.claims.get(), 1);
        f.close();
    });
}
#[test]
fn reserved_original_replacement_stays_unconstructed_until_its_new_explicit_original_consent() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        let (scope, first, _) = super::live_tests::room(&f);
        let old = f.lease();
        first.request_close();
        f.clock.until(|| {
            f.ui.poll();
            first.completion().is_some()
        });
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            old.released() && f.ui.request.get() == 0
        });
        f.app.invoke_choose_screen();
        f.activity.phase.set(2);
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_recording_ready()
        });
        for _ in 0..20 {
            f.clock.step();
            f.ui.poll();
        }
        assert!(f.ui.owner.borrow().is_some() && f.ui.construction.borrow().is_none());
        assert!(f.ui.channel.borrow().is_none() && !f.lease().admitted());
        assert!(!f.app.get_screen_live_can_request());
        f.app.invoke_choose_screen_live(true);
        assert!(!f.app.get_screen_live_requested());
        f.accept();
        f.clock.until(|| {
            f.ui.poll();
            f.ui.channel.borrow().is_some()
        });
        assert!(f.ui.channel.borrow().as_ref().unwrap().original_allowed());
        super::live_tests::close(&f, scope);
    });
}
fn live_choice(f: &Fixture) {
    f.pick();
    assert!(f.app.get_screen_live_can_request());
    f.app.invoke_choose_screen_live(true);
    assert!(f.app.get_screen_live_requested());
    assert!(!f.lease().admitted());
    assert!(!f.app.get_android_screen_sdr_accepted());
    assert!(!f.app.get_android_screen_timing_accepted());
}
fn room(
    f: &Fixture,
) -> (
    source_choices::Consent,
    Channel,
    localtake_native_core::live::Screen,
) {
    live_choice(f);
    let (specs, mut scope) = source_choices::freeze(f.selection.clone()).unwrap();
    assert!(specs.is_empty());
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
#[test]
fn normal_live_only_grant_has_no_original_track_and_initial_recorder_does_not_wait() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        let (scope, channel, screen) = room(&f);
        f.clock.until(|| f.activity.probe.count("qualified") == 1);
        assert!(!channel.original_allowed() && !channel.ready());
        assert!(channel.available());
        assert!(f.selection.lock().unwrap().specs().is_empty());
        assert!(!f.app.get_screen_recording_selected());
        assert!(!f.app.get_screen_recording_ready());
        let (_commands, inputs) = tokio::sync::mpsc::channel(4);
        let (_shutdown, stopped) = tokio::sync::watch::channel(false);
        let (updates, _) = tokio::sync::watch::channel(Default::default());
        let mut io = localtake_native_core::recording::Io {
            commands: inputs,
            shutdown: stopped,
            updates,
        };
        let sources = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                tokio::time::timeout(
                    Duration::from_millis(200),
                    scope.initial_android_sources(vec![], &mut io),
                )
                .await
                .unwrap()
                .unwrap()
            });
        assert!(sources.is_empty());
        f.app.set_android_screen_sdr_accepted(true);
        f.app.set_android_screen_timing_accepted(true);
        f.app.invoke_authorize_screen();
        assert!(
            !f.lease().admitted(),
            "a live-only room cannot grow an Original layout slot"
        );
        assert!(!channel.original_allowed());
        f.app.invoke_toggle_screen_live();
        assert!(!screen.state().enabled);
        f.app.invoke_toggle_screen_live();
        assert!(screen.state().enabled);
        assert_eq!(f.activity.claims.get(), 1);
        super::live_tests::close(&f, scope);
    });
}
#[test]
fn same_grant_can_add_original_only_by_its_explicit_confirmations_before_room_open() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        live_choice(&f);
        let lease = f.lease();
        f.app.invoke_authorize_screen();
        assert!(!lease.admitted());
        f.accept();
        assert!(lease.is(&f.lease()) && lease.admitted());
        assert!(
            f.app.get_screen_live_requested(),
            "same grant retains separate Live consent"
        );
        let (_, mut scope) = source_choices::freeze(f.selection.clone()).unwrap();
        scope.bind_screen(Default::default());
        scope.bind_android_scope(Instant::now());
        f.app.set_source_choice_locked(true);
        f.clock.until(|| {
            f.ui.poll();
            f.ui.channel.borrow().is_some()
        });
        let channel = f.ui.channel.borrow().clone().unwrap();
        assert!(channel.original_allowed() && channel.ready());
        assert_eq!(f.selection.lock().unwrap().specs().len(), 1);
        assert_eq!(f.activity.claims.get(), 1);
        super::live_tests::close(&f, scope);
    });
}
#[test]
fn live_only_source_can_be_revoked_and_reselected_only_after_actual_sdk_and_java_release() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        let (scope, first, screen) = room(&f);
        let old = f.lease();
        f.app.invoke_clear_screen();
        f.clock.until(|| {
            f.ui.poll();
            first.completion().is_some()
        });
        assert!(!screen.state().enabled && !old.released());
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 1);
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            old.released() && f.ui.request.get() == 0
        });
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 2);
        assert!(!f.app.get_screen_live_requested());
        assert!(!f.app.get_screen_live_can_request());
        f.activity.phase.set(2);
        f.clock.until(|| {
            f.ui.poll();
            f.ui.channel.borrow().is_some()
        });
        assert!(!f.lease().admitted());
        assert!(f.app.get_screen_live_can_request());
        assert!(!f.app.get_screen_live_requested() && !screen.state().enabled);
        f.app.invoke_choose_screen_live(true);
        assert!(screen.state().enabled);
        assert_ne!(f.lease().revision(), old.revision());
        assert!(f.selection.lock().unwrap().specs().is_empty());
        super::live_tests::close(&f, scope);
    });
}
#[test]
fn lifecycle_revokes_live_only_channel_after_owner_has_moved_off_main() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        let (scope, channel, screen) = room(&f);
        assert!(f.ui.owner.borrow().is_none());
        assert!(!f.lease().admitted());
        f.lifecycle.suspend();
        f.ui.poll();
        assert!(f.lease().closing());
        assert!(!screen.state().enabled);
        f.lifecycle.resume();
        f.clock.until(|| {
            f.ui.poll();
            channel.completion().is_some()
        });
        f.app.invoke_choose_screen_live(true);
        assert!(!screen.state().enabled);
        assert_eq!(f.activity.claims.get(), 1);
        super::live_tests::close(&f, scope);
    });
}
