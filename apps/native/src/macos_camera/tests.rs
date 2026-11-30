use super::*;
use crate::{devices::Kind, source_choices, video_worker::macos_camera::tests::InputProbe};
use std::{sync::atomic::AtomicUsize, time::Instant};
const SENTINEL: video_source::Error = video_source::Error::Platform("explicit Mac fixture", 7);
fn camera(life: Lifecycle, calls: Arc<AtomicUsize>) -> Camera {
    Camera::new(
        "private-mac-camera".into(),
        life,
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(true)),
        Arc::new(move |_, admission| {
            let (count, a) = (calls.clone(), admission.clone());
            let (count2, b) = (calls.clone(), admission);
            Routes {
                original: Arc::new(move |_, _, _| {
                    a.check()?;
                    count.fetch_add(1, Ordering::AcqRel);
                    Err(SENTINEL)
                }),
                live: Arc::new(move |_| {
                    b.check()?;
                    count2.fetch_add(1, Ordering::AcqRel);
                    Err(SENTINEL)
                }),
            }
        }),
    )
    .unwrap()
}
pub(super) fn live(spec: &Spec) -> video_source::LiveFactory {
    let Spec::MacCamera {
        live_source: Some(route),
        ..
    } = spec
    else {
        panic!("Mac provenance lost")
    };
    route.clone()
}
fn original(
    spec: &Spec,
) -> video_source::Result<(
    video_source::Source,
    tokio::sync::watch::Receiver<video_source::State>,
)> {
    let Spec::MacCamera {
        source, settings, ..
    } = spec
    else {
        panic!("Mac provenance lost")
    };
    let (plan, _, _) = video_source::macos::original_tests::plans(100);
    let settings = settings(localtake_native_core::Quality::P720);
    let frames = InputProbe::new(&plan, settings);
    source(plan, settings, frames.input())
}
#[test]
fn typed_original_and_live_factories_need_one_room_and_old_copies_cannot_rebind() {
    let selection: source_choices::Selection = Default::default();
    let calls = Arc::new(AtomicUsize::new(0));
    selection
        .lock()
        .unwrap()
        .set_macos_camera(
            None,
            camera(Lifecycle::default(), calls.clone()),
            "Private label".into(),
        )
        .unwrap();
    let unbound = selection.lock().unwrap().specs().remove(0);
    assert_eq!(
        original(&unbound).err(),
        Some(video_source::Error::Unavailable)
    );
    assert_eq!(
        live(&unbound)(Instant::now()).err(),
        Some(video_source::Error::Unavailable)
    );
    assert_eq!(calls.load(Ordering::Acquire), 0);
    // Regression (Paul, 25.11.): the chosen Mac camera is live in the room;
    // before, its asynchronous arrival reset the request and PRIDE sent nothing.
    assert!(selection.lock().unwrap().live_requested());
    let (specs, room) = source_choices::freeze(selection.clone()).unwrap();
    assert_eq!(specs[0].label(), "Kamera 1");
    assert_eq!(original(&specs[0]).err(), Some(SENTINEL));
    assert_eq!(live(&specs[0])(Instant::now()).err(), Some(SENTINEL));
    assert_eq!(calls.load(Ordering::Acquire), 2);
    assert!(source_choices::freeze(selection.clone()).is_none());
    drop(room);
    assert_eq!(
        original(&specs[0]).err(),
        Some(video_source::Error::Unavailable)
    );
    assert_eq!(
        live(&specs[0])(Instant::now()).err(),
        Some(video_source::Error::Unavailable)
    );
    assert!(!selection.lock().unwrap().has_camera());
    assert!(source_choices::freeze(selection.clone()).is_none());
    assert_eq!(calls.load(Ordering::Acquire), 2);
}
#[test]
fn sleep_wake_permanently_invalidates_choice_and_room_factories() {
    let life = Lifecycle::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut selected = camera(life.clone(), calls.clone());
    let room = selected.bind();
    let spec = room.spec();
    life.suspend();
    life.resume();
    assert!(!selected.current());
    assert!(!selected.ready());
    assert_eq!(
        original(&spec).err(),
        Some(video_source::Error::Unavailable)
    );
    assert_eq!(
        live(&spec)(Instant::now()).err(),
        Some(video_source::Error::Unavailable)
    );
    assert_eq!(calls.load(Ordering::Acquire), 0);
}
#[test]
fn generic_add_and_replace_cannot_bypass_scoped_choice_and_replacement_keeps_live() {
    let selection: source_choices::Selection = Default::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut choices = selection.lock().unwrap();
    choices
        .set_macos_camera(
            None,
            camera(Lifecycle::default(), calls.clone()),
            "A".into(),
        )
        .unwrap();
    assert!(
        choices
            .add(Kind::Camera, "other-camera".into(), "B".into())
            .is_err()
    );
    assert!(
        choices
            .replace(0, Kind::Camera, "other-camera".into(), "B".into())
            .is_err()
    );
    choices.choose_live(true).unwrap();
    choices
        .set_macos_camera(Some(0), camera(Lifecycle::default(), calls), "B".into())
        .unwrap();
    assert!(choices.live_requested());
    assert_eq!(choices.len(), 1);
}
