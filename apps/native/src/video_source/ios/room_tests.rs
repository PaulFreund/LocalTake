use super::*;
use crate::{
    media_recorder::Spec,
    source_choices::{self, Selection},
};

fn builder(
    shared: Arc<Shared>,
    occupied: Arc<AtomicBool>,
) -> Arc<dyn Fn(&Camera, Arc<AtomicBool>) -> LiveFactory + Send + Sync> {
    Arc::new(move |camera, room| {
        let shared = shared.clone();
        camera.factory_scoped_with(
            settings(),
            occupied.clone(),
            move |_| Fake(shared.clone()),
            Some(room),
        )
    })
}
fn add(selection: &Selection, life: Lifecycle, shared: Arc<Shared>, occupied: Arc<AtomicBool>) {
    selection
        .lock()
        .unwrap()
        .add_ios_camera_with(
            camera(life),
            "Friendly camera".into(),
            builder(shared, occupied),
        )
        .unwrap();
}
fn live(spec: &Spec) -> LiveFactory {
    let Spec::Video {
        live_source: Some(factory),
        ..
    } = spec
    else {
        panic!("private video spec")
    };
    factory.clone()
}
#[test]
fn room_freeze_is_inert_and_old_unbound_and_consumed_factories_never_adopt_a_new_room() {
    let life = Lifecycle::default();
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let selection: Selection = Default::default();
    add(&selection, life.clone(), shared.clone(), occupied.clone());
    let unbound = live(&selection.lock().unwrap().specs()[0]);
    assert!(matches!(
        unbound(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    let (specs, room) = source_choices::freeze(selection.clone()).unwrap();
    assert_eq!(shared.prepares.load(Ordering::Acquire), 0);
    assert!(matches!(
        unbound(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    let old = live(&specs[0]);
    let (mut source, state, _) = spawn(&old);
    ready(&state);
    drop(room);
    assert!(matches!(
        old(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    source.start_live(Arc::new(View::default())).unwrap();
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut source), Err(video_source::Error::Unavailable));
    assert_eq!(shared.starts.load(Ordering::Acquire), 0);
    assert_eq!(shared.stops.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 1);
    assert!(!occupied.load(Ordering::Acquire));
    assert!(source_choices::freeze(selection.clone()).is_none());
    selection
        .lock()
        .unwrap()
        .replace_ios_camera_with(
            0,
            camera(life),
            "Same UID".into(),
            builder(shared.clone(), occupied.clone()),
        )
        .unwrap();
    let (fresh, room) = source_choices::freeze(selection.clone()).unwrap();
    assert!(matches!(
        old(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    let (mut source, state, _) = spawn(&live(&fresh[0]));
    ready(&state);
    assert_eq!(close(&mut source), Ok(()));
    drop(room);
}
#[test]
fn dropping_exact_room_during_copy_rejects_bytes_and_closes_actual_observer() {
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let selection: Selection = Default::default();
    add(
        &selection,
        Lifecycle::default(),
        shared.clone(),
        occupied.clone(),
    );
    let (specs, room) = source_choices::freeze(selection).unwrap();
    let (mut source, state, origin) = spawn(&live(&specs[0]));
    ready(&state);
    let view = Arc::new(View::default());
    source.start_live(view.clone()).unwrap();
    let callback = shared.callback();
    let copied = AtomicBool::new(false);
    let mut room = Some(room);
    let mut result = Ok(false);
    wait(|| {
        result = callback.fill_timed(stamp(origin), |out| {
            copied.store(true, Ordering::Release);
            out.fill(88);
            drop(room.take());
            Ok(Color::Bt709Limited(Transfer::Bt709))
        });
        copied.load(Ordering::Acquire)
    });
    assert_eq!(result, Err(Error::Changed));
    callback.fail(Error::Changed);
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut source), Err(video_source::Error::Unavailable));
    assert_eq!(view.frames.load(Ordering::Acquire), 0);
    assert!(view.closed.load(Ordering::Acquire));
    assert!(!occupied.load(Ordering::Acquire));
}
#[test]
fn next_same_uid_room_cannot_prepare_until_actual_old_stop_drain_and_thread_join() {
    let life = Lifecycle::default();
    let shared = Arc::new(Shared::default());
    let occupied = Arc::new(AtomicBool::new(false));
    let selection: Selection = Default::default();
    add(&selection, life.clone(), shared.clone(), occupied.clone());
    let (specs, room) = source_choices::freeze(selection.clone()).unwrap();
    let old_factory = live(&specs[0]);
    let (mut source, state, _) = spawn(&old_factory);
    ready(&state);
    *shared.gate.0.lock().unwrap() = true;
    let join = thread::spawn(move || close(&mut source));
    wait(|| shared.stop_entered.load(Ordering::Acquire));
    drop(room);
    assert!(occupied.load(Ordering::Acquire));
    selection
        .lock()
        .unwrap()
        .replace_ios_camera_with(
            0,
            camera(life),
            "Same UID".into(),
            builder(shared.clone(), occupied.clone()),
        )
        .unwrap();
    let (specs, room) = source_choices::freeze(selection.clone()).unwrap();
    let next = live(&specs[0]);
    let (mut rejected, state, _) = spawn(&next);
    assert_eq!(ended(&state), Err(video_source::Error::Unavailable));
    assert_eq!(close(&mut rejected), Err(video_source::Error::Unavailable));
    assert_eq!(shared.prepares.load(Ordering::Acquire), 1);
    assert_eq!(shared.drains.load(Ordering::Acquire), 0);
    shared.release();
    assert_eq!(join.join().unwrap(), Ok(()));
    assert!(!occupied.load(Ordering::Acquire));
    let (mut source, state, _) = spawn(&next);
    ready(&state);
    assert_eq!(close(&mut source), Ok(()));
    assert_eq!(shared.prepares.load(Ordering::Acquire), 2);
    assert_eq!(shared.drains.load(Ordering::Acquire), 2);
    assert!(matches!(
        old_factory(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
    drop(room);
    assert!(matches!(
        next(Instant::now()),
        Err(video_source::Error::Unavailable)
    ));
}
