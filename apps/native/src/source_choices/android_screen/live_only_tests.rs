//! Live-only selection must not enter or block an independent Original layout.
use super::*;
#[tokio::test(flavor = "current_thread")]
async fn live_only_room_keeps_independent_audio_original_complete_and_sdk_live_unchanged() {
    let (plan, start, stop) = crate::video_source::macos::original_tests::plans_with_span(800, 200);
    let probe = crate::android_screen_frame::owner::ui_fixture::Probe::default();
    let native = probe.owner();
    let lease = Lease::pending(9);
    lease.attach(native.stop_control());
    let mut choices = Choices::default();
    // Only construct a validated ID; replace its factories before any opening.
    let mut microphone = Choices::choice(
        Kind::Input,
        "synthetic-unused-id".into(),
        "Synthetic".into(),
    )
    .unwrap();
    microphone.spec = crate::media_recorder::android_live_only_fixture::audio(stop.local_stop_ms());
    choices.entries.push(microphone);
    choices.reserve_android_live(lease.clone()).unwrap();
    choices.choose_android_screen_live(true).unwrap();
    let selection = Arc::new(Mutex::new(choices));
    let (specs, mut scope) = super::super::freeze(selection.clone()).unwrap();
    assert_eq!(specs.len(), 1);
    assert!(!lease.admitted());
    scope.bind_screen(Default::default());
    scope.bind_android_scope(plan.origin());
    let channel = Channel::spawn_live(native, plan.origin(), 9).unwrap();
    selection
        .lock()
        .unwrap()
        .select_android_screen(&lease, &channel)
        .unwrap();
    let (_commands, inputs) = tokio::sync::mpsc::channel(4);
    let (_shutdown, stopped) = watch::channel(false);
    let (updates, _) = watch::channel(Default::default());
    let mut io = recording::Io {
        commands: inputs,
        shutdown: stopped,
        updates,
    };
    let specs = tokio::time::timeout(
        std::time::Duration::from_millis(200),
        scope.initial_android_sources(specs, &mut io),
    )
    .await
    .unwrap()
    .unwrap();
    let report = crate::media_recorder::android_live_only_fixture::record(
        plan,
        start,
        stop,
        specs,
        scope.source_updates(),
    )
    .await;
    assert!(report.complete && !lease.admitted() && channel.available());
    assert_eq!(probe.count("qualified"), 1);
    assert_eq!(
        probe.count("pause"),
        0,
        "unrelated original Prepare/Stop must not stop Screen Live"
    );
    assert_eq!(selection.lock().unwrap().specs().len(), 1);
    channel.close_room().await.unwrap();
    assert!(
        channel
            .completion()
            .unwrap()
            .owner
            .unwrap()
            .actual_owner_thread_joined
    );
    lease.native_joined();
    lease.service_released();
    scope.close_android_sources().await;
    assert!(lease.released());
    assert_eq!(probe.count("drop"), 1);
}
