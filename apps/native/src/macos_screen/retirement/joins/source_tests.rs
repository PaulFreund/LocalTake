//! Full existing Source/live Worker and both real joiners, synthetic SDK only.
use super::*;
use crate::macos_screen::{Registry, Retirement, live::Worker};
use crate::video_encoder::macos::screen::session_fixture::Factory;
use localtake_native_core::live::Screen;
fn proof() -> Retirement {
    Arc::new(Registry::default()).retirement()
}
fn observed(p: &Arc<Probe>, proof: &Retirement) -> Source<Fake> {
    let fake = p.clone();
    Source::prepare_observed(
        move || Ok(Fake(fake, Rc::new(()))),
        plan(),
        settings(),
        p.origin,
        &AtomicUsize::new(0),
        proof,
    )
    .unwrap()
}
fn held(proof: &Retirement) -> (Source<Fake>, Arc<Probe>, Arc<View>, Control) {
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    let mut source = observed(&p, proof);
    let c = source.control();
    let v = Arc::new(View::default());
    *v.hold.lock().unwrap() = true;
    c.start(v.clone()).unwrap();
    running(&mut source);
    wait(|| p.emit([0, 0, 0, 255], Color::Srgb));
    wait(|| v.entered.load(Ordering::Acquire));
    (source, p, v, c)
}
#[test]
fn prepared_observed_source_keeps_its_reservation_until_existing_joiner_returns() {
    let proof = proof();
    let p = Probe::new(Instant::now());
    let source = observed(&p, &proof);
    let control = source.control();
    proof.close();
    assert!(!proof.workers_joined());
    drop(source);
    wait(|| control.worker_joined() && proof.workers_joined());
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
}
#[test]
fn dropped_source_retires_fake_sdk_before_its_blocked_worker_can_join() {
    let proof = proof();
    let (source, p, view, control) = held(&proof);
    proof.close();
    drop(source);
    assert!(p.shared.retired.load(Ordering::Acquire));
    assert!(proof.retired());
    assert!(!control.worker_joined());
    assert!(!proof.workers_joined());
    view.release();
    wait(|| control.worker_joined() && proof.workers_joined());
    assert_eq!(control.progress(), Progress::Ended(Ok(())));
}
#[test]
fn sealed_observed_source_constructor_starts_no_worker_and_retires_its_driver() {
    let proof = proof();
    proof.close();
    let p = Probe::new(Instant::now());
    let fake = p.clone();
    let result = Source::prepare_observed(
        move || Ok(Fake(fake, Rc::new(()))),
        plan(),
        settings(),
        p.origin,
        &AtomicUsize::new(0),
        &proof,
    );
    assert!(matches!(result, Err(Error::State)));
    assert!(proof.workers_joined());
    assert_eq!(p.starts.load(Ordering::Acquire), 0);
    assert_eq!(p.disposed.load(Ordering::Acquire), 1);
}
#[test]
fn encoder_preparation_failure_keeps_dropped_source_job_accounted_behind_blocked_join() {
    let proof = proof();
    let (first, _, view, first_control) = held(&proof);
    drop(first);
    let p = Probe::new(Instant::now());
    let source = observed(&p, &proof);
    let second_control = source.control();
    let screen = Screen::default();
    screen.set_enabled(true);
    let factory = Factory::new(settings());
    let result = Worker::spawn_observed(
        screen,
        settings(),
        p.origin,
        &AtomicUsize::new(MAX_GUARDS),
        move || factory.create(),
        &proof,
    );
    assert!(matches!(result, Err(Error::Limit)));
    drop(source);
    proof.close();
    assert!(p.shared.retired.load(Ordering::Acquire));
    assert!(!second_control.worker_joined());
    assert!(!proof.workers_joined());
    view.release();
    wait(|| {
        first_control.worker_joined() && second_control.worker_joined() && proof.workers_joined()
    });
}
#[test]
fn observed_encoder_destructor_and_source_have_independent_real_joiners() {
    let proof = proof();
    let p = Probe::new(Instant::now() - Duration::from_secs(1));
    let mut source = observed(&p, &proof);
    let control = source.control();
    let screen = Screen::default();
    screen.set_enabled(true);
    let factory = Factory::new(settings());
    let create = factory.clone();
    let (mut worker, input) = Worker::spawn_observed(
        screen,
        settings(),
        p.origin,
        &AtomicUsize::new(0),
        move || create.create(),
        &proof,
    )
    .unwrap();
    control.start(Arc::new(input.clone())).unwrap();
    running(&mut source);
    wait(|| p.emit([0, 0, 255, 255], Color::Srgb));
    wait(|| {
        worker.progress();
        input.stats().packets > 0
    });
    let block = factory.block_drop();
    proof.close();
    drop(source);
    drop(worker);
    wait(|| block.entered());
    wait(|| control.worker_joined());
    assert!(!proof.workers_joined());
    block.open();
    wait(|| proof.workers_joined());
    assert!(matches!(input.progress(), Progress::Ended(_)));
}
