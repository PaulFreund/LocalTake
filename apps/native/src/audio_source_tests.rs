use super::super::{
    audio_source::timeline::tests::{float_format, writer},
    media_take::tests::plans,
};
use super::*;
use localtake_native_core::originals::{Archive, OriginalError};
use std::time::Duration;

#[derive(Default)]
struct LiveObserved(std::sync::atomic::AtomicBool);
impl Observer for LiveObserved {
    fn samples(&self, _: Settings, _: u64, _: &[f32]) {}
    fn close(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}
#[tokio::test(flavor = "current_thread")]
async fn idle_live_source_requires_its_own_start_and_cannot_accept_a_recording_writer() {
    let observed = Arc::new(LiveObserved::default());
    let (_, plan, start, _) = plans();
    let format = float_format(48000, 1);
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let (mut source, mut state) = Source::spawn_live(Instant::now(), move |control| {
        control.prepared(format)?;
        let Some(CaptureStart::Live(_)) = control.wait_capture() else {
            return Ok(());
        };
        control.running()?;
        control.wait_until(Instant::now() + Duration::from_secs(3600));
        Ok(())
    })
    .unwrap();
    state
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    assert_eq!(source.start(start, samples), Err(Error::State));
    source.start_live(observed.clone()).unwrap();
    assert_eq!(source.start_live(observed.clone()), Err(Error::State));
    state.wait_for(|s| *s == State::Running).await.unwrap();
    source.close().await.unwrap();
    assert!(observed.0.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(source.start_live(observed.clone()), Err(Error::State));
    let (mut recording, mut state) = Source::spawn(plan, move |control| {
        control.prepared(format)?;
        control.wait_start();
        Ok(())
    })
    .unwrap();
    state
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    assert_eq!(recording.start_live(observed), Err(Error::State));
    recording.close().await.unwrap();
    take.close(None).await.unwrap();
    assert!(matches!(
        Source::spawn_live(Instant::now() + Duration::from_secs(3600), |_| panic!(
            "must not spawn"
        )),
        Err(Error::Timestamp)
    ));
}

#[tokio::test(flavor = "current_thread")]
async fn explicit_selection_and_start_are_bound_to_the_prepared_format_and_take() {
    for id in [String::new(), "x\0y".into(), "x".repeat(4097)] {
        assert!(Microphone::selected(id).is_err());
    }
    // Selection validates only an opaque ID; it performs no native activation.
    assert!(Microphone::selected("synthetic-endpoint-id".into()).is_ok());
    let (_, plan, start, _) = plans();
    let format = float_format(48000, 1);
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let (_rate_root, _rate_archive, mut rate_take, rate_samples) =
        writer(plan.clone(), float_format(44100, 1)).await;
    let (_, foreign, foreign_start, _) = plans();
    let (_foreign_root, _foreign_archive, mut foreign_take, foreign_samples) =
        writer(foreign, format).await;
    let (mut source, mut updates) = Source::spawn(plan, move |control| {
        if !control.prepared(format)? {
            return Ok(());
        }
        if control.wait_start().is_some() {
            control.running()?;
            assert!(!control.wait_until(Instant::now() + Duration::from_secs(3600)));
        }
        Ok(())
    })
    .unwrap();
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    assert_eq!(
        source.start(foreign_start, samples.clone()),
        Err(Error::State)
    );
    assert_eq!(
        source.start(start.clone(), foreign_samples),
        Err(Error::State)
    );
    assert_eq!(source.start(start.clone(), rate_samples), Err(Error::State));
    source.start(start.clone(), samples.clone()).unwrap();
    assert_eq!(
        source.start(start.clone(), samples.clone()),
        Err(Error::State)
    );
    source.close().await.unwrap();
    assert!(matches!(*updates.borrow(), State::Ended(Ok(()))));
    assert_eq!(source.start(start, samples), Err(Error::State));
    take.close(None).await.unwrap();
    rate_take.close(None).await.unwrap();
    foreign_take.close(None).await.unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_source_close_keeps_the_actual_thread_owner_until_join() {
    let (_, plan, start, _) = plans();
    let format = float_format(48000, 1);
    let (root, archive, mut take, samples) = writer(plan.clone(), format).await;
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = gate.clone();
    let owner = archive.clone();
    let (observed, mut observation) = watch::channel(false);
    let (mut source, mut updates) = Source::spawn(plan, move |control| {
        control.prepared(format)?;
        if control.wait_start().is_none() {
            return Ok(());
        }
        control.running()?;
        observed.send_replace(true);
        assert!(!control.wait_until(Instant::now() + Duration::from_secs(3600)));
        let mut released = held.0.lock().unwrap();
        while !*released {
            released = held.1.wait(released).unwrap();
        }
        drop(owner);
        Ok(())
    })
    .unwrap();
    updates
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    source.start(start, samples).unwrap();
    observation.wait_for(|s| *s).await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(10), source.close())
            .await
            .is_err()
    );
    take.close(None).await.unwrap();
    drop(take);
    drop(archive);
    assert!(matches!(
        Archive::open(root.path()),
        Err(OriginalError::Busy)
    ));
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    source.close().await.unwrap();
    source.close().await.unwrap();
    drop(source);
    assert_eq!(*updates.borrow(), State::Ended(Ok(())));
    assert!(Archive::open(root.path()).is_ok());
}
#[tokio::test(flavor = "current_thread")]
async fn shutdown_during_prepare_and_provider_panic_never_publish_late_readiness() {
    let (_, plan, _, _) = plans();
    let format = float_format(48000, 1);
    let (mut source, updates) = Source::spawn(plan.clone(), move |control| {
        assert!(!control.wait_until(Instant::now() + Duration::from_secs(3600)));
        assert!(!control.prepared(format)?);
        assert!(control.wait_start().is_none());
        Ok(())
    })
    .unwrap();
    source.close().await.unwrap();
    assert_eq!(*updates.borrow(), State::Ended(Ok(())));
    let (mut source, mut updates) =
        Source::spawn(plan, |_| panic!("synthetic provider panic")).unwrap();
    updates
        .wait_for(|s| matches!(s, State::Ended(_)))
        .await
        .unwrap();
    assert_eq!(source.close().await, Err(Error::Thread));
    assert_eq!(*updates.borrow(), State::Ended(Err(Error::Thread)));
}
