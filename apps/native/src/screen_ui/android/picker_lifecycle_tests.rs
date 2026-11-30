use super::*;

#[test]
fn only_exact_pending_dialog_without_sdk_or_retirement_can_preserve_room() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        assert!(!f.ui.picker_pending());
        f.app.invoke_choose_screen();
        assert!(f.ui.picker_pending());
        f.ui.closing.set(true);
        assert!(!f.ui.picker_pending());
        f.ui.closing.set(false);
        f.ui.retiring.set(true);
        assert!(!f.ui.picker_pending());
        f.ui.retiring.set(false);
        f.activity.phase.set(2);
        assert!(!f.ui.picker_pending(), "ready grant is not an open dialog");
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_selected()
        });
        f.activity.phase.set(1);
        assert!(
            !f.ui.picker_pending(),
            "an SDK owner must never receive dialog exemption"
        );
        f.close();
    });
}

#[test]
fn in_room_dialog_keeps_exact_pending_lease_but_true_suspend_closes_it() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let (scope, first, _) = super::replacement_tests::room(&f);
        super::replacement_tests::consumed(&f, &first);
        f.app.invoke_choose_screen();
        let pending = f.lease();
        assert!(f.ui.picker_pending());
        f.lifecycle.block_for_dialog();
        f.activity.phase.set(2);
        f.ui.poll();
        assert!(!pending.closing());
        assert_eq!(f.activity.claims.get(), 1);
        assert_eq!(f.lifecycle.interruption_count(), 0);
        f.lifecycle.resume();
        f.clock.until(|| {
            f.ui.poll();
            f.app.get_screen_recording_ready()
        });
        assert!(f.lease().is(&pending));
        assert_eq!(f.activity.claims.get(), 2);
        assert!(!pending.admitted());
        f.lifecycle.suspend();
        f.ui.poll();
        assert!(pending.closing());
        assert!(!f.ui.picker_pending());
        super::replacement_tests::close_room(&f, scope);
        f.close();
    });
}
