use super::*;
use std::{sync::atomic::AtomicUsize, time::Instant};
fn setup() -> (
    Input,
    Arc<AtomicUsize>,
    Lifecycle,
    Arc<AtomicBool>,
    Arc<AtomicBool>,
) {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let lifecycle = Lifecycle::default();
    let catalog = Arc::new(AtomicBool::new(true));
    let owner = Arc::new(AtomicBool::new(true));
    let input = Input::new(
        "private-mac-input".into(),
        Settings {
            sample_rate: 48000,
            channels: 1,
        },
        lifecycle.clone(),
        catalog.clone(),
        owner.clone(),
        Arc::new(move |id, settings, _, admission| {
            assert_eq!(id, "private-mac-input");
            assert_eq!(settings.sample_rate, 48000);
            admission.check()?;
            count.fetch_add(1, Ordering::AcqRel);
            Err(Error::Unavailable)
        }),
    )
    .unwrap();
    (input, calls, lifecycle, catalog, owner)
}
fn live(spec: Spec) -> super::super::super::LiveFactory {
    let Spec::Audio {
        live_source: Some(live),
        ..
    } = spec
    else {
        panic!("audio spec")
    };
    live
}
#[test]
fn selection_and_unbound_specs_never_reach_the_builder() {
    let (mut input, calls, _, _, _) = setup();
    let unbound = live(input.unbound_spec());
    assert_eq!(unbound(Instant::now()).err(), Some(Error::State));
    assert_eq!(calls.load(Ordering::Acquire), 0);
    let room = input.bind();
    assert_eq!(
        live(room.spec())(Instant::now()).err(),
        Some(Error::Unavailable)
    );
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert!(!input.ready());
}
#[test]
fn room_drop_and_same_uid_reselection_never_revive_retained_factories() {
    let (mut input, calls, _, _, _) = setup();
    let room = input.bind();
    let old = live(room.spec());
    drop(room);
    assert_eq!(old(Instant::now()).err(), Some(Error::State));
    assert_eq!(calls.load(Ordering::Acquire), 0);
    assert!(!input.ready());
    let (mut fresh, fresh_calls, _, _, _) = setup();
    let room = fresh.bind();
    assert_eq!(
        live(room.spec())(Instant::now()).err(),
        Some(Error::Unavailable)
    );
    assert_eq!(fresh_calls.load(Ordering::Acquire), 1);
    assert_eq!(old(Instant::now()).err(), Some(Error::State));
}
#[test]
fn brief_sleep_catalog_replacement_and_ui_retirement_cancel_old_openings() {
    for mode in 0..3 {
        let (mut input, calls, life, catalog, owner) = setup();
        let room = input.bind();
        let old = live(room.spec());
        match mode {
            0 => {
                life.suspend();
                life.resume();
            }
            1 => catalog.store(false, Ordering::Release),
            _ => owner.store(false, Ordering::Release),
        }
        assert_eq!(old(Instant::now()).err(), Some(Error::State));
        assert_eq!(calls.load(Ordering::Acquire), 0);
        assert!(!input.ready());
    }
}
#[test]
fn drop_of_explicit_choice_revokes_a_retained_room_without_native_work() {
    let (mut input, calls, _, _, _) = setup();
    let room = input.bind();
    let old = live(room.spec());
    drop(input);
    assert_eq!(old(Instant::now()).err(), Some(Error::State));
    assert_eq!(calls.load(Ordering::Acquire), 0);
}
#[test]
fn a_room_cannot_be_frozen_again_and_saved_specs_keep_generic_labels() {
    let selection: crate::source_choices::Selection = Default::default();
    let (input, calls, _, _, _) = setup();
    selection
        .lock()
        .unwrap()
        .set_mac_input(None, input, "Private friendly name".into())
        .unwrap();
    assert_eq!(
        live(selection.lock().unwrap().specs().remove(0))(Instant::now()).err(),
        Some(Error::State)
    );
    let (specs, consent) = crate::source_choices::freeze(selection.clone()).unwrap();
    let Spec::Audio { label, .. } = &specs[0] else {
        panic!()
    };
    assert_eq!(label, "Mikrofon 1");
    assert!(crate::source_choices::freeze(selection.clone()).is_none());
    let old = live(specs[0].clone());
    assert_eq!(old(Instant::now()).err(), Some(Error::Unavailable));
    drop(consent);
    assert!(crate::source_choices::freeze(selection.clone()).is_none());
    assert_eq!(old(Instant::now()).err(), Some(Error::State));
    assert_eq!(calls.load(Ordering::Acquire), 1);
    let (fresh, _, _, _, _) = setup();
    selection
        .lock()
        .unwrap()
        .set_mac_input(Some(0), fresh, "New".into())
        .unwrap();
    assert!(crate::source_choices::freeze(selection).is_some());
}
#[test]
fn microphone_replacement_closes_old_openings_and_checks_slots() {
    let selection: crate::source_choices::Selection = Default::default();
    let (first, _, _, _, _) = setup();
    selection
        .lock()
        .unwrap()
        .set_mac_input(None, first, "A".into())
        .unwrap();
    let (extra, _, _, _, _) = setup();
    assert!(
        selection
            .lock()
            .unwrap()
            .set_mac_input(None, extra, "B".into())
            .is_err()
    );
    let (specs, room) = crate::source_choices::freeze(selection.clone()).unwrap();
    let old = live(specs[0].clone());
    let changes = room.source_updates();
    let (replace, _, _, _, _) = setup();
    selection
        .lock()
        .unwrap()
        .set_mac_input(Some(0), replace, "B".into())
        .unwrap();
    assert_eq!(changes.borrow()[0].label(), specs[0].label());
    let replacement = live(changes.borrow()[0].clone());
    assert_eq!(old(Instant::now()).err(), Some(Error::State));
    assert_eq!(replacement(Instant::now()).err(), Some(Error::Unavailable));
    drop(room);
    assert_eq!(old(Instant::now()).err(), Some(Error::State));
    assert_eq!(replacement(Instant::now()).err(), Some(Error::State));
    let (missing, _, _, _, _) = setup();
    assert!(
        selection
            .lock()
            .unwrap()
            .set_mac_input(Some(1), missing, "B".into())
            .is_err()
    );
    selection.lock().unwrap().clear().unwrap();
    assert_eq!(selection.lock().unwrap().len(), 0);
}

#[test]
fn original_factory_keeps_the_prepared_take_and_cannot_outlive_its_room() {
    let (_, plan, _) = crate::media_take::tests::prepared_plan();
    let origin = plan.origin();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let mut input = Input::new(
        "private-mac-input".into(),
        Settings {
            sample_rate: 48000,
            channels: 1,
        },
        Lifecycle::default(),
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(true)),
        Arc::new(move |_, _, capture, admission| {
            admission.check()?;
            let Capture::Recording(plan) = capture else {
                panic!("original factory used live mode")
            };
            assert_eq!(plan.origin(), origin);
            observed.fetch_add(1, Ordering::AcqRel);
            Err(Error::Unavailable)
        }),
    )
    .unwrap();
    let room = input.bind();
    let Spec::Audio { source, .. } = room.spec() else {
        panic!()
    };
    assert_eq!(source(plan.clone()).err(), Some(Error::Unavailable));
    drop(room);
    assert_eq!(source(plan).err(), Some(Error::State));
    assert_eq!(calls.load(Ordering::Acquire), 1);
}
