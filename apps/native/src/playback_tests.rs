use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
fn encoded() -> Vec<u8> {
    super::super::opus_encoder::Encoder::new()
        .unwrap()
        .packet(
            &(0..960)
                .map(|n| 0.3 * (2. * std::f32::consts::PI * 660. * n as f32 / 48000.).sin())
                .collect::<Vec<_>>(),
        )
        .unwrap()
}
fn packet(sequence: u16, timestamp: u32, bytes: Vec<u8>) -> Packet {
    Packet {
        sequence,
        timestamp,
        sender_time: None,
        bytes,
        received: std::time::Instant::now(),
    }
}
#[test]
fn decoder_conceals_single_loss_across_wrap_and_resets_larger_gaps() {
    let mut peer = Peer::new(Uuid::new_v4()).unwrap();
    let bytes = encoded();
    peer.push(packet(u16::MAX, u32::MAX - 479, bytes.clone()), |_, v| {
        assert_eq!(v.len(), 960)
    })
    .unwrap();
    assert_eq!(
        peer.next.map(|next| (next.sequence, next.timestamp)),
        Some((0, 480))
    );
    peer.push(packet(u16::MAX, u32::MAX - 479, bytes.clone()), |_, _| {
        panic!("duplicate")
    })
    .unwrap();
    assert_eq!(peer.buffer.len(), 960);
    peer.push(packet(1, 1440, bytes.clone()), |timestamp, _| {
        assert_eq!(timestamp, 1440)
    })
    .unwrap();
    assert_eq!(peer.buffer.len(), 2880);
    peer.push(packet(0, 480, bytes.clone()), |_, _| {
        panic!("arrived after concealment")
    })
    .unwrap();
    assert_eq!(peer.buffer.len(), 2880);
    let mut output = [0.0; 640];
    let mut voices = [0; 640];
    let window = peer
        .buffer
        .mix_timed(std::time::Instant::now(), &mut output, &mut voices)
        .unwrap();
    assert!(window.last.sender_time.is_none());
    assert!(voices.iter().all(|count| *count == 1));
    peer.push(packet(5, 5280, bytes.clone()), |_, _| {})
        .unwrap();
    assert_eq!(peer.buffer.len(), 960);
    for n in 6..40 {
        peer.push(
            packet(n, 1440 + u32::from(n - 1) * 960, bytes.clone()),
            |_, _| {},
        )
        .unwrap();
        assert!(peer.buffer.len() <= playout::CAPACITY);
    }
    let before = peer.buffer.len();
    let mut stale = packet(40, 0, bytes);
    stale.received -= Duration::from_secs(1);
    peer.push(stale, |_, _| panic!("stale")).unwrap();
    assert_eq!(peer.buffer.len(), before);
    assert!(peer.push(packet(40, 0, vec![0xff]), |_, _| {}).is_err());
}
#[test]
fn mixer_uses_current_streams_and_finite_normalized_mono_only() {
    let audio = Audio::available();
    audio.set_enabled(true);
    let sources: Vec<_> = (0..3)
        .map(|_| audio.source(Uuid::new_v4()).unwrap())
        .collect();
    let rev = audio.state().revision;
    let mut mixer = Mixer::new();
    let mut reference = Peer::new(Uuid::new_v4()).unwrap();
    let bytes = encoded();
    for source in &sources {
        source.packet(0, 0, &bytes);
    }
    mixer.update(&audio, audio.take(rev).unwrap(), |_, _, v| {
        assert_eq!(v.len(), 960)
    });
    assert!(
        mixer.render(960).iter().all(|v| *v == 0.),
        "priming must not play a partial reserve"
    );
    for n in 1..8u16 {
        for source in &sources {
            source.packet(n, u32::from(n) * 960, &bytes);
        }
    }
    let mut count = 0;
    mixer.update(&audio, audio.take(rev).unwrap(), |_, _, v| {
        count += v.len();
        assert!(v.iter().all(|v| v.is_finite() && v.abs() <= 1.));
    });
    assert_eq!(count, 3 * 7 * 960);
    for n in 0..8u16 {
        reference
            .push(packet(n, u32::from(n) * 960, bytes.clone()), |_, _| {})
            .unwrap();
    }
    let mut expected = vec![0.; 960];
    let mut voices = vec![0; 960];
    reference
        .buffer
        .mix(std::time::Instant::now(), &mut expected, &mut voices);
    let rendered = mixer.render_timed(960);
    assert_eq!(rendered.spans.len(), 3);
    for span in &rendered.spans {
        assert_eq!(span.first.timestamp, 24);
        assert_eq!(span.last.timestamp, 983);
        assert!(span.first.sender_time.is_none());
    }
    let actual = rendered.samples;
    assert!(actual.iter().any(|v| v.abs() > 0.05));
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.000001),
        "identical sources must retain one-source amplitude"
    );
    drop(sources);
    mixer.update(&audio, audio.take(rev).unwrap(), |_, _, _| {});
    assert!(mixer.peers.is_empty() && mixer.render(960).iter().all(|v| *v == 0.));
}
#[test]
fn output_time_is_published_only_after_the_backend_accepts_the_quantum() {
    struct ObservedOutput {
        audio: Audio,
        fail: bool,
        step: usize,
        seen: Arc<Mutex<Vec<usize>>>,
    }
    impl Output for ObservedOutput {
        fn capacity(&mut self) -> Result<Option<usize>> {
            if self.step == 0 {
                return Ok(Some(960));
            }
            self.seen
                .lock()
                .unwrap()
                .push(self.audio.state().written.len());
            Ok(None)
        }
        fn write(&mut self, samples: &[f32]) -> Result<()> {
            assert!(samples.iter().any(|v| v.abs() > 0.05));
            self.seen
                .lock()
                .unwrap()
                .push(self.audio.state().written.len());
            self.step += 1;
            if self.fail {
                Err("synthetic write failure")
            } else {
                Ok(())
            }
        }
    }
    for fail in [false, true] {
        let audio = Audio::available();
        audio.set_enabled(true);
        let source = audio.source(Uuid::new_v4()).unwrap();
        let bytes = encoded();
        for n in 0..8u16 {
            source.packet(n, u32::from(n) * 960, &bytes);
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (a, s) = (audio.clone(), seen.clone());
        let backend: Backend = Arc::new(move |_| {
            Ok(Box::new(ObservedOutput {
                audio: a.clone(),
                fail,
                step: 0,
                seen: s.clone(),
            }))
        });
        let mut worker = Worker::spawn(audio.clone(), audio.state().revision, backend).unwrap();
        worker.thread.take().unwrap().join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            if fail { vec![0] } else { vec![0, 1] }
        );
        assert!(audio.state().written.is_empty() && !audio.state().enabled);
    }
}
struct Fake {
    signal: Arc<Signal>,
}
#[test]
fn queue_head_uses_the_prior_accepted_quantum_even_without_new_output_frames() {
    struct Queued {
        audio: Audio,
        step: usize,
        position: Option<Position>,
        seen: Arc<Mutex<Option<port::OutputHead>>>,
    }
    impl Output for Queued {
        fn capacity(&mut self) -> Result<Option<usize>> {
            let (submitted, queued, count) = match self.step {
                0 => (2400, 0, 960),
                1 => (3360, 480, 0),
                _ => {
                    *self.seen.lock().unwrap() = self.audio.state().head;
                    return Ok(None);
                }
            };
            self.step += 1;
            self.position = Some(Position {
                device: None,
                submitted,
                queued,
                observed: std::time::Instant::now(),
                uncertainty: Duration::ZERO,
            });
            Ok(Some(count))
        }
        fn write(&mut self, _: &[f32]) -> Result<()> {
            Ok(())
        }
        fn position(&self) -> Option<Position> {
            self.position
        }
    }
    let audio = Audio::available();
    audio.set_enabled(true);
    let source = audio.source(Uuid::new_v4()).unwrap();
    let bytes = encoded();
    for n in 0..8u16 {
        source.packet(n, u32::from(n) * 960, &bytes);
    }
    let (a, seen) = (audio.clone(), Arc::new(Mutex::new(None)));
    let captured = seen.clone();
    let backend: Backend = Arc::new(move |_| {
        Ok(Box::new(Queued {
            audio: a.clone(),
            step: 0,
            position: None,
            seen: captured.clone(),
        }))
    });
    let mut worker = Worker::spawn(audio.clone(), audio.state().revision, backend).unwrap();
    worker.thread.take().unwrap().join().unwrap();
    let head = seen.lock().unwrap().take().unwrap();
    assert_eq!(head.frame, 2880);
    assert_eq!(head.sources.len(), 1);
    assert_eq!(head.sources[0].position.timestamp, 504);
    assert!(
        audio.state().head.is_none(),
        "output failure clears its last observation"
    );
}
impl Output for Fake {
    fn capacity(&mut self) -> Result<Option<usize>> {
        std::thread::sleep(Duration::from_millis(2));
        Ok((!self.signal.stopped()).then_some(120))
    }
    fn write(&mut self, samples: &[f32]) -> Result<()> {
        assert!(samples.iter().all(|v| v.is_finite()));
        Ok(())
    }
}
async fn until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn output_is_explicit_fast_mute_resume_replaces_revision_and_shutdown_joins() {
    let controls = Controls::default();
    let opens = Arc::new(AtomicUsize::new(0));
    let count = opens.clone();
    let make = factory_with(
        controls.clone(),
        Arc::new(move |signal| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Fake { signal }))
        }),
    );
    let mut port = make();
    tokio::task::yield_now().await;
    assert_eq!(opens.load(Ordering::SeqCst), 0);
    controls.toggle();
    until(|| controls.state().unwrap().ready).await;
    assert_eq!(opens.load(Ordering::SeqCst), 1);
    controls.toggle();
    controls.toggle();
    until(|| opens.load(Ordering::SeqCst) == 2 && controls.state().unwrap().ready).await;
    controls.shutdown();
    port.close().await.unwrap();
    assert!(controls.state().is_none());
    controls.toggle();
    assert!(controls.state().is_none());
}
#[tokio::test(flavor = "current_thread")]
async fn late_backend_fault_is_revision_fenced_and_can_be_explicitly_retried() {
    let controls = Controls::default();
    let make = factory_with(
        controls.clone(),
        Arc::new(|_| Err("synthetic output failure")),
    );
    let mut port = make();
    controls.toggle();
    until(|| {
        controls
            .state()
            .is_some_and(|s| s.error == "synthetic output failure" && !s.enabled)
    })
    .await;
    let stale = port.audio.state().revision;
    controls.toggle();
    port.audio.failed(stale, "late error");
    until(|| {
        controls
            .state()
            .is_some_and(|s| s.error == "synthetic output failure" && !s.enabled)
    })
    .await;
    port.close().await.unwrap();
    assert!(controls.state().is_none());
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_room_close_keeps_binding_until_actual_output_drop_returns() {
    use std::sync::Condvar;
    struct Held(Fake, Arc<(Mutex<bool>, Condvar)>);
    impl Output for Held {
        fn capacity(&mut self) -> Result<Option<usize>> {
            self.0.capacity()
        }
        fn write(&mut self, values: &[f32]) -> Result<()> {
            self.0.write(values)
        }
    }
    impl Drop for Held {
        fn drop(&mut self) {
            let mut released = self.1.0.lock().unwrap();
            while !*released {
                released = self.1.1.wait(released).unwrap();
            }
        }
    }
    let controls = Controls::default();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = gate.clone();
    let make = factory_with(
        controls.clone(),
        Arc::new(move |signal| Ok(Box::new(Held(Fake { signal }, held.clone())))),
    );
    let mut port = make();
    struct Release(Arc<(Mutex<bool>, Condvar)>);
    impl Drop for Release {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
            self.0.1.notify_all();
        }
    }
    let _release = Release(gate.clone());
    controls.toggle();
    until(|| controls.state().unwrap().ready).await;
    // Always release before assertions or an unwinding runtime could wait for
    // its own intentionally held blocking thread.
    let timed_out = tokio::time::timeout(Duration::from_millis(20), port.close())
        .await
        .is_err();
    let retained = controls.state().is_some();
    let route_locked = controls
        .select_output(Some("android-output:7"), "new output")
        .is_err();
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    port.close().await.unwrap();
    assert!(timed_out && retained && route_locked && controls.state().is_none());
    assert!(
        controls
            .select_output(Some("android-output:7"), "new output")
            .is_ok()
    );
}

#[tokio::test(flavor = "current_thread")]
async fn output_choice_stays_volatile_and_locked_for_the_entire_room_binding() {
    let controls = Controls::default();
    assert!(controls.output_choice().requested().is_none());
    controls
        .select_output(Some("android-output:7"), "Headset\nname")
        .unwrap();
    assert_eq!(controls.output_choice().requested(), Some(7));
    assert!(
        !controls.output_hint().contains("android-output:")
            && !controls.output_hint().contains('\n')
    );
    let observed = Arc::new(Mutex::new(Vec::new()));
    let (selected, seen) = (controls.clone(), observed.clone());
    let make = factory_with(
        controls.clone(),
        Arc::new(move |signal| {
            seen.lock()
                .unwrap()
                .push(selected.output_choice().requested());
            Ok(Box::new(Fake { signal }))
        }),
    );
    let mut port = make();
    assert!(!controls.state().unwrap().enabled);
    assert!(controls.select_output(None, "").is_err());
    controls.toggle();
    until(|| controls.state().unwrap().ready).await;
    assert!(
        controls
            .select_output(Some("android-output:8"), "Other")
            .is_err()
    );
    controls.toggle();
    until(|| !controls.state().unwrap().enabled).await;
    assert!(
        controls
            .select_output(Some("android-output:8"), "Other")
            .is_err()
    );
    port.close().await.unwrap();
    assert_eq!(*observed.lock().unwrap(), vec![Some(7)]);
    controls
        .select_output(Some("android-output:8"), "Other")
        .unwrap();
    assert_eq!(controls.output_choice().requested(), Some(8));
    controls.select_output(None, "").unwrap();
    assert!(controls.output_choice().requested().is_none());
    controls.shutdown();
    assert!(
        controls
            .select_output(Some("android-output:7"), "Headset")
            .is_err()
    );
    assert!(Controls::default().output_choice().requested().is_none());
}
#[test]
fn desktop_output_choice_validates_ids_and_names_the_chosen_output() {
    let controls = Controls::default();
    assert_eq!(controls.desktop_output(), None);
    assert!(controls.desktop_output_hint().starts_with("Ausgang: "));
    for bad in ["", "a\nb", &"x".repeat(1025)] {
        assert!(controls.select_desktop_output(Some((bad, "Kopfhörer"))).is_err());
    }
    controls
        .select_desktop_output(Some(("{0.0.0.00000000}.{abc}", "Kopf\nhörer")))
        .unwrap();
    assert_eq!(
        controls.desktop_output().map(|(id, _)| id).as_deref(),
        Some("{0.0.0.00000000}.{abc}")
    );
    assert_eq!(controls.desktop_output_hint(), "Ausgang: Kopf hörer.");
    controls.select_desktop_output(None).unwrap();
    assert_eq!(controls.desktop_output(), None);
    controls.shutdown();
    assert!(controls.select_desktop_output(None).is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn desktop_output_follows_default_and_keeps_two_receivers_on_the_existing_room() {
    const NAMES: [&str; 2] = ["Monitor", "Kopfhörer"];
    struct Routed {
        output: Fake,
        device: usize,
        system: bool,
        default: Arc<AtomicUsize>,
        available: Arc<AtomicUsize>,
    }
    impl Output for Routed {
        fn capacity(&mut self) -> Result<Option<usize>> {
            if self.available.load(Ordering::Acquire) & (1 << self.device) == 0 {
                return Err("synthetic selected device removed");
            }
            self.output.capacity()
        }
        fn write(&mut self, values: &[f32]) -> Result<()> {
            self.output.write(values)
        }
        fn name(&self) -> Option<&str> {
            Some(NAMES[self.device])
        }
        fn default_route_changed(&mut self, _: bool) -> Result<bool> {
            Ok(self.system && self.default.load(Ordering::Acquire) != self.device)
        }
    }
    let controls = Controls::default().start_on();
    let default = Arc::new(AtomicUsize::new(0));
    let available = Arc::new(AtomicUsize::new(0b11));
    let selection = controls.clone();
    let system = default.clone();
    let devices = available.clone();
    let make = factory_with(
        controls.clone(),
        Arc::new(move |signal| {
            let choice = selection.desktop_output();
            let device = match choice.as_ref().map(|(id, _)| id.as_str()) {
                None => system.load(Ordering::Acquire),
                Some("monitor") => 0,
                Some("headset") => 1,
                _ => return Err("synthetic output access denied"),
            };
            Ok(Box::new(Routed {
                output: Fake { signal },
                device,
                system: choice.is_none(),
                default: system.clone(),
                available: devices.clone(),
            }))
        }),
    );
    let mut port = make();
    let peers = [Uuid::new_v4(), Uuid::new_v4()];
    let sources = peers.map(|peer| port.audio.source(peer).unwrap());
    let bytes = encoded();
    let feed = |first: u16| {
        for n in first..first + 8 {
            for source in &sources {
                source.packet(n, u32::from(n) * 960, &bytes);
            }
        }
    };
    let ready = |name| {
        let s = port.audio.state();
        s.ready && s.output_name.as_deref() == Some(name) && s.peers == 2
    };
    let heard_both = || {
        let s = port.audio.state();
        peers
            .iter()
            .all(|peer| s.written.iter().any(|w| w.span.peer == *peer))
    };

    until(|| ready(NAMES[0])).await;
    feed(0);
    until(heard_both).await;
    let original = port.audio.state().revision;
    default.store(1, Ordering::Release);
    until(|| ready(NAMES[1])).await;
    assert!(port.audio.state().revision > original);
    feed(8);
    until(heard_both).await;

    controls
        .select_desktop_output(Some(("monitor", NAMES[0])))
        .unwrap();
    until(|| ready(NAMES[0])).await;
    let selected = port.audio.state().revision;
    default.store(0, Ordering::Release);
    default.store(1, Ordering::Release);
    feed(16);
    until(heard_both).await;
    assert_eq!(port.audio.state().revision, selected);
    assert!(ready(NAMES[0]));

    available.store(0b10, Ordering::Release);
    until(|| port.audio.state().error == "synthetic selected device removed").await;
    assert!(!port.audio.state().enabled);
    assert!(port.audio.state().output_name.is_none());
    assert_eq!(controls.desktop_output().unwrap().0, "monitor");
    assert_eq!(port.audio.state().peers, 2);
    controls.select_desktop_output(None).unwrap();
    assert!(!port.audio.state().enabled);
    controls.toggle();
    until(|| ready(NAMES[1])).await;
    feed(24);
    until(heard_both).await;

    controls
        .select_desktop_output(Some(("denied", "Gesperrt")))
        .unwrap();
    until(|| port.audio.state().error == "synthetic output access denied").await;
    assert!(!port.audio.state().enabled);
    assert!(port.audio.state().output_name.is_none());
    assert_eq!(port.audio.state().peers, 2);
    port.close().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn desktop_rebind_waits_for_actual_close_and_opens_only_the_latest_choice() {
    use std::sync::Condvar;
    #[derive(Default)]
    struct Hold {
        entered: AtomicUsize,
        released: Mutex<bool>,
        wake: Condvar,
    }
    impl Hold {
        fn release(&self) {
            *self.released.lock().unwrap() = true;
            self.wake.notify_all();
        }
    }
    struct Release(Arc<Hold>);
    impl Drop for Release {
        fn drop(&mut self) {
            self.0.release();
        }
    }
    struct Held {
        output: Fake,
        hold: Arc<Hold>,
    }
    impl Output for Held {
        fn capacity(&mut self) -> Result<Option<usize>> {
            self.output.capacity()
        }
        fn write(&mut self, values: &[f32]) -> Result<()> {
            self.output.write(values)
        }
    }
    impl Drop for Held {
        fn drop(&mut self) {
            let mut released = self.hold.released.lock().unwrap();
            self.hold.entered.fetch_add(1, Ordering::Release);
            while !*released {
                released = self.hold.wake.wait(released).unwrap();
            }
        }
    }
    let controls = Controls::default().start_on();
    let opened = Arc::new(Mutex::new(Vec::new()));
    let hold = Arc::new(Hold::default());
    let selection = controls.clone();
    let seen = opened.clone();
    let gate = hold.clone();
    let make = factory_with(
        controls.clone(),
        Arc::new(move |signal| {
            seen.lock()
                .unwrap()
                .push(selection.desktop_output().map(|(id, _)| id));
            Ok(Box::new(Held {
                output: Fake { signal },
                hold: gate.clone(),
            }))
        }),
    );
    let mut port = make();
    let _release = Release(hold.clone());
    until(|| port.audio.state().ready).await;
    controls.select_desktop_output(Some(("a", "A"))).unwrap();
    until(|| hold.entered.load(Ordering::Acquire) == 1).await;
    controls.select_desktop_output(Some(("b", "B"))).unwrap();
    controls.toggle();
    controls.toggle();
    assert_eq!(*opened.lock().unwrap(), vec![None]);
    hold.release();
    until(|| port.audio.state().ready).await;
    assert_eq!(*opened.lock().unwrap(), vec![None, Some("b".into())]);
    port.close().await.unwrap();
}
