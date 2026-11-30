//! Repeated normal UI grants keep the room, layout and actual release barriers.
use super::*;
pub(super) fn room(f: &Fixture) -> (source_choices::Consent, Channel, Instant) {
    f.pick();
    f.accept();
    let (_, scope) = source_choices::freeze(f.selection.clone()).unwrap();
    let origin = Instant::now();
    scope.bind_android_scope(origin);
    f.clock.until(|| {
        f.ui.poll();
        f.ui.channel.borrow().is_some()
    });
    let channel = f.ui.channel.borrow().clone().unwrap();
    (scope, channel, origin)
}
pub(super) fn consumed(f: &Fixture, channel: &Channel) {
    channel.request_close();
    f.clock.until(|| {
        f.ui.poll();
        channel.completion().is_some()
    });
    assert!(!f.lease().released(), "Java service is still held");
    f.activity.phase.set(0);
    f.clock.until(|| {
        f.ui.poll();
        f.lease().released() && f.ui.request.get() == 0
    });
    assert!(f.selection.lock().unwrap().locked());
    assert_eq!(f.selection.lock().unwrap().len(), 1);
    assert!(f.app.get_android_screen_room_actions());
}
pub(super) fn close_room(f: &Fixture, scope: source_choices::Consent) {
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
}
#[test]
fn same_room_requires_actual_sdk_and_service_release_then_new_explicit_contracts() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, first, origin) = room(&f);
        let old = f.lease();
        let changes = scope.source_updates();
        let old_specs = changes.borrow().clone();
        f.activity.probe.hold_close(true);
        first.request_close();
        f.clock.until(|| f.activity.probe.count("drop") == 1);
        for _ in 0..4 {
            f.ui.poll();
            f.app.invoke_choose_screen();
        }
        assert_eq!(f.activity.requests.get(), 1);
        assert!(!old.released());
        f.activity.probe.hold_close(false);
        f.clock.until(|| {
            f.ui.poll();
            first.completion().is_some()
        });
        f.app.invoke_choose_screen();
        assert_eq!(
            f.activity.requests.get(),
            1,
            "native join is not service release"
        );
        consumed(&f, &first);
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 2);
        let next = f.lease();
        assert!(!next.is(&old));
        assert_eq!(next.revision(), old.revision() + 1);
        assert_eq!(next.origin(), Some(origin));
        assert!(!next.admitted());
        assert!(!f.app.get_screen_recording_selected());
        assert!(Arc::ptr_eq(&old_specs, &changes.borrow()));
        assert!(!f.app.get_android_screen_sdr_accepted());
        assert!(!f.app.get_android_screen_timing_accepted());
        // Android pauses for its picker. A pending registered request survives;
        // no service is claimed before explicit Activity resume.
        f.lifecycle.suspend();
        f.activity.phase.set(2);
        f.ui.poll();
        assert!(!next.closing());
        assert_eq!(f.activity.claims.get(), 1);
        f.lifecycle.resume();
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_recording_ready()
        });
        f.app.invoke_authorize_screen();
        assert!(!next.admitted());
        f.app.set_android_screen_sdr_accepted(true);
        f.app.invoke_authorize_screen();
        assert!(!next.admitted());
        f.accept();
        f.clock.until(|| {
            f.ui.poll();
            !Arc::ptr_eq(&old_specs, &changes.borrow())
        });
        let specs = changes.borrow().clone();
        assert_eq!(specs.len(), 1);
        let media_recorder::Spec::AndroidScreen { source, .. } = &specs[0] else {
            panic!("fixed screen slot")
        };
        assert_eq!(source.origin(), origin);
        assert_eq!(source.revision(), next.revision());
        assert!(source.ready());
        assert!(!first.ready());
        assert_eq!(
            f.activity.probe.count("qualified"),
            0,
            "no original before Take start"
        );
        close_room(&f, scope);
        assert!(old.released() && next.released());
        f.close();
    });
}
#[test]
fn disconnect_during_second_picker_waits_for_that_exact_dialog_and_rejects_late_result() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, first, _) = room(&f);
        consumed(&f, &first);
        f.app.invoke_choose_screen();
        let pending = f.lease();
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
            pending.closing()
        });
        assert!(!closing.is_finished());
        assert!(!pending.released());
        let claims = f.activity.claims.get();
        f.activity.phase.set(2); // late success is never claimed for a closed room
        for _ in 0..5 {
            f.ui.poll();
            f.clock.step();
        }
        assert_eq!(f.activity.claims.get(), claims);
        assert!(!closing.is_finished());
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 2);
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            closing.is_finished()
        });
        assert!(pending.released());
        drop(closing.join().unwrap());
        f.ui.poll();
        assert_eq!(f.selection.lock().unwrap().len(), 0);
        f.close();
    });
}
#[test]
fn cancelled_replacement_can_retry_same_room_without_reusing_consent_or_revision() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, first, origin) = room(&f);
        consumed(&f, &first);
        f.app.invoke_choose_screen();
        let cancelled = f.lease();
        f.app.invoke_cancel_screen_picker();
        f.ui.poll();
        assert!(!cancelled.released());
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 2);
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            cancelled.released() && f.ui.request.get() == 0
        });
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 3);
        let next = f.lease();
        assert_eq!(next.revision(), cancelled.revision() + 1);
        assert_eq!(next.origin(), Some(origin));
        assert!(!next.admitted());
        f.activity.phase.set(2);
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_recording_ready()
        });
        f.app.invoke_authorize_screen();
        assert!(!next.admitted());
        close_room(&f, scope); // ungranted but claimed owner is also part of close
        assert!(next.released());
        f.close();
    });
}
#[test]
fn exceptional_main_delegation_does_not_make_same_room_reselection_available() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, _, _) = room(&f);
        let lease = f.lease();
        f.ui.finish_session().unwrap();
        assert!(lease.settled());
        assert!(!lease.released());
        assert!(!f.selection.lock().unwrap().android_screen_can_choose());
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 1);
        drop(scope);
    });
}
#[test]
fn refused_android_request_keeps_the_released_slot_and_does_not_invent_new_release_evidence() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, first, _) = room(&f);
        consumed(&f, &first);
        let old = f.lease();
        f.activity.refuse_next.set(true);
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 1);
        assert!(f.lease().is(&old));
        assert!(f.selection.lock().unwrap().android_screen_is(&old));
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 2);
        assert_eq!(f.lease().revision(), old.revision() + 1);
        assert!(!f.lease().released());
        close_room(&f, scope);
        f.close();
    });
}
#[test]
fn recorded_room_shutdown_blocks_a_picker_before_the_close_future_is_polled() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, first, _) = room(&f);
        let (_commands, inputs) = tokio::sync::mpsc::channel(4);
        let (shutdown, stopped) = tokio::sync::watch::channel(false);
        let (updates, _) = tokio::sync::watch::channel(Default::default());
        let mut io = localtake_native_core::recording::Io {
            commands: inputs,
            shutdown: stopped,
            updates,
        };
        let specs = f.selection.lock().unwrap().specs();
        assert!(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(scope.initial_android_sources(specs, &mut io))
                .is_some()
        );
        consumed(&f, &first);
        shutdown.send_replace(true);
        f.ui.poll();
        assert!(!f.app.get_android_screen_room_actions());
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 1);
        close_room(&f, scope);
        f.close();
    });
}
#[test]
fn disconnect_during_replacement_preview_pause_waits_for_native_cleanup_and_service() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, first, _) = room(&f);
        consumed(&f, &first);
        f.app.invoke_choose_screen();
        f.activity.phase.set(2);
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_recording_ready()
        });
        let pending = f.lease();
        f.app.invoke_start_screen_preview();
        f.clock.until(|| f.activity.probe.count("start") == 1);
        let pauses = f.activity.probe.count("pause");
        f.activity.probe.hold_pause(true);
        f.app.set_android_screen_sdr_accepted(true);
        f.app.set_android_screen_timing_accepted(true);
        f.app.invoke_authorize_screen();
        f.clock
            .until(|| f.activity.probe.count("pause") == pauses + 1);
        assert!(!pending.admitted());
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
            pending.closing()
        });
        f.activity.phase.set(0);
        for _ in 0..5 {
            f.ui.poll();
            f.clock.step();
        }
        assert!(!pending.released());
        assert!(!closing.is_finished());
        f.activity.probe.hold_close(true);
        f.activity.probe.hold_pause(false);
        f.clock.until(|| f.activity.probe.count("drop") == 2);
        assert!(!pending.released());
        assert!(!closing.is_finished());
        f.activity.probe.hold_close(false);
        f.clock.until(|| {
            f.ui.poll();
            closing.is_finished()
        });
        assert!(pending.released());
        assert!(!pending.admitted());
        assert_eq!(f.activity.probe.count("qualified"), 0);
        drop(closing.join().unwrap());
        f.ui.poll();
        f.close();
    });
}
#[test]
fn shutdown_during_positive_android_request_retains_its_dialog_barrier() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, first, _) = room(&f);
        let (_commands, inputs) = tokio::sync::mpsc::channel(4);
        let (shutdown, stopped) = tokio::sync::watch::channel(false);
        let (updates, _) = tokio::sync::watch::channel(Default::default());
        let mut io = localtake_native_core::recording::Io {
            commands: inputs,
            shutdown: stopped,
            updates,
        };
        let specs = f.selection.lock().unwrap().specs();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(scope.initial_android_sources(specs, &mut io))
            .unwrap();
        consumed(&f, &first);
        *f.activity.shutdown_on_request.borrow_mut() = Some(shutdown);
        f.app.invoke_choose_screen();
        assert_eq!(f.activity.requests.get(), 2);
        let pending = f.lease();
        assert!(pending.closing());
        assert!(!pending.released());
        assert!(f.selection.lock().unwrap().android_screen_is(&pending));
        let closing = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(scope.close_android_sources());
            scope
        });
        for _ in 0..5 {
            f.ui.poll();
            f.clock.step();
        }
        assert!(!closing.is_finished());
        assert_eq!(f.activity.claims.get(), 1);
        f.activity.phase.set(0);
        f.clock.until(|| {
            f.ui.poll();
            closing.is_finished()
        });
        assert!(pending.released());
        drop(closing.join().unwrap());
        f.ui.poll();
        f.close();
    });
}
