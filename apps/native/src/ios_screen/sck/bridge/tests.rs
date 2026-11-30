//! Actual joint owners, process leases, worker and partial Take/finalizer.
//! Native SDK, pixels and codec are synthetic; all source objects stay !Send.
use super::*;
use crate::ios_screen::{
    Consent,
    frames::{
        Meta,
        bgra::{
            Storage,
            tests::{Owned, PLAN, meta},
        },
        ordered::Frame,
    },
    original::{
        input::Input,
        owner::{MainOwner, Owner as Joint},
        scope::Scope,
        take::Take,
        worker::Consumer,
    },
    process::{self, fixture as gate},
};
use crate::{
    media_take::FinalizerStage,
    video_encoder::{
        Settings, Time,
        macos::ios_screen::original::fixture::{Factory, Gate},
    },
    video_source::macos::original_tests::fact,
    video_worker::Spec,
};
use localtake_native_core::{
    Lifecycle, PreparedTake, StartedTake,
    originals::{Archive, SourceState},
};
use std::{
    rc::Rc,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
};
fn settings() -> Settings {
    Settings {
        width: 16,
        height: 32,
        rate_num: 30,
        rate_den: 1,
        bitrate: 750_000,
    }
}
fn pause(gate: &Gate) {
    let mut value = gate.0.lock().unwrap();
    value.0 = true;
    gate.1.notify_all();
    let (value, timeout) = gate
        .1
        .wait_timeout_while(value, std::time::Duration::from_secs(5), |v| !v.1)
        .unwrap();
    assert!(
        !timeout.timed_out() && value.1,
        "new bridge fixture gate deadline"
    );
}
struct Control {
    phase: Mutex<Phase>,
    port: Mutex<Option<Arc<Port>>>,
    held: AtomicBool,
    requested: AtomicBool,
    opens: AtomicUsize,
    drops: AtomicUsize,
    drop_gates: AtomicBool,
    main: ThreadId,
}
impl Control {
    fn new(phase: Phase) -> Arc<Self> {
        Arc::new(Self {
            phase: Mutex::new(phase),
            port: Mutex::new(None),
            held: AtomicBool::new(false),
            requested: AtomicBool::new(false),
            opens: AtomicUsize::new(0),
            drops: AtomicUsize::new(0),
            drop_gates: AtomicBool::new(false),
            main: thread::current().id(),
        })
    }
    fn port(&self) -> Arc<Port> {
        self.port.lock().unwrap().as_ref().unwrap().clone()
    }
    fn close(&self) {
        self.requested.store(true, Ordering::Release);
        if !self.held.load(Ordering::Acquire) {
            self.port().stop();
            let mut phase = self.phase.lock().unwrap();
            if !matches!(*phase, Phase::Ended(_) | Phase::Retained(_)) {
                *phase = Phase::Closing;
            }
        }
    }
    fn end(&self, result: Result<()>) {
        self.port().stop();
        *self.phase.lock().unwrap() = Phase::Ended(result);
    }
}
struct Fake {
    control: Arc<Control>,
    _main: Rc<()>,
}
impl Source for Fake {
    fn phase(&self) -> Phase {
        *self.control.phase.lock().unwrap()
    }
    fn request_close(&self) {
        self.control.close();
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        assert_eq!(thread::current().id(), self.control.main);
        self.control.drop_gates.store(
            process::sdk().load(Ordering::Acquire) && process::media().load(Ordering::Acquire),
            Ordering::Release,
        );
        self.control.drops.fetch_add(1, Ordering::AcqRel);
    }
}
fn bridge(port: Arc<Port>, control: Arc<Control>, fail: bool) -> Bridge<Fake> {
    Bridge::new(port, move |media, sdk, port| {
        assert_eq!(process::check_media(media), Ok(()));
        assert_eq!(process::check_sdk(sdk), Ok(()));
        assert_eq!(thread::current().id(), control.main);
        control.opens.fetch_add(1, Ordering::AcqRel);
        if fail {
            return Err(Error::Unavailable);
        }
        *control.port.lock().unwrap() = Some(port);
        Ok(Fake {
            control,
            _main: Rc::new(()),
        })
    })
}
#[derive(Default)]
struct Probe {
    created: AtomicUsize,
    frames: AtomicUsize,
    dropped: AtomicUsize,
    fail: AtomicBool,
    block: Option<Arc<Gate>>,
}
struct Counter {
    input: Input,
    start: StartedTake,
    probe: Arc<Probe>,
}
impl Consumer for Counter {
    fn frame(&mut self, frame: &Frame) -> Result<()> {
        if self.probe.fail.load(Ordering::Acquire) {
            return Err(Error::Format);
        }
        let time = Time {
            timestamp_us: (self.start.local_start_ms() * 1000.).round() as u64
                + (frame.sequence() - 1) * 33_333,
            duration_us: 33_333,
        };
        let sample = self.input.frame(frame, time)?;
        assert_eq!(sample.picture().bytes().len(), 768);
        self.probe.frames.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn finish(&mut self, input: Result<()>) -> Result<()> {
        input
    }
}
impl Drop for Counter {
    fn drop(&mut self) {
        if let Some(gate) = &self.probe.block {
            pause(gate);
        }
        self.probe.dropped.fetch_add(1, Ordering::AcqRel);
    }
}
struct Case {
    prepared: PreparedTake,
    start: StartedTake,
    scope: Scope,
    port: Arc<Port>,
    control: Arc<Control>,
}
impl Case {
    fn new(phase: Phase) -> Self {
        let (_clock, prepared, start, _stop) = crate::media_take::tests::plans();
        let scope = Scope::new(prepared.origin(), Lifecycle::default());
        let port = Port::for_take(PLAN, Storage::BgraSrgb, &scope, &prepared).unwrap();
        Self {
            prepared,
            start,
            scope,
            port,
            control: Control::new(phase),
        }
    }
    fn open(&self, probe: Arc<Probe>, fail: bool) -> Result<Joint<Bridge<Fake>>> {
        let port = self.port.clone();
        let control = self.control.clone();
        let start = self.start.clone();
        Joint::start_take_in_process(
            &self.scope,
            PLAN,
            &self.prepared,
            settings(),
            move |_| Ok(bridge(port, control, fail)),
            Arc::new(|| {}),
            move |mut input| {
                input.start(start.clone())?;
                probe.created.fetch_add(1, Ordering::AcqRel);
                Ok(Counter {
                    input,
                    start,
                    probe,
                })
            },
        )
    }
    fn frame(&self, n: i64) -> Result<bool> {
        let m = meta(n, 1);
        self.port.submit_timed_bgra(
            m,
            &Owned::new(),
            fact(self.prepared.origin(), n as u64 * 1_000_000, m.pts, 100),
            || Ok(()),
        )
    }
}
fn done(owner: &mut Joint<Bridge<Fake>>, expected: Result<()>) {
    gate::wait(|| MainOwner::poll(owner) == Phase::Ended(expected));
    gate::free();
}
#[test]
fn exact_external_port_and_sdk_borrow_survive_until_source_drop_and_consumer_join() {
    let _serial = gate::SERIAL.lock().unwrap();
    gate::free();
    let c = Case::new(Phase::Running);
    let held = Arc::new(Gate::default());
    let probe = Arc::new(Probe {
        block: Some(held.clone()),
        ..Default::default()
    });
    let mut owner = c.open(probe.clone(), false).unwrap();
    assert!(Arc::ptr_eq(&c.control.port(), &c.port));
    assert_eq!(c.frame(1), Ok(true));
    gate::wait(|| probe.frames.load(Ordering::Acquire) == 1);
    c.scope.request_close();
    MainOwner::poll(&mut owner);
    gate::wait(|| held.entered());
    assert!(process::sdk().load(Ordering::Acquire) && process::media().load(Ordering::Acquire));
    c.control.end(Ok(()));
    MainOwner::poll(&mut owner);
    assert_eq!(c.control.drops.load(Ordering::Acquire), 1);
    assert!(c.control.drop_gates.load(Ordering::Acquire));
    assert!(!process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert_ne!(c.scope.phase(), Phase::Ended(Ok(())));
    held.open();
    done(&mut owner, Ok(()));
    assert_eq!(probe.dropped.load(Ordering::Acquire), 1);
}
#[test]
fn closing_pending_start_requests_native_close_without_fabricating_its_ack() {
    let _serial = gate::SERIAL.lock().unwrap();
    gate::free();
    let c = Case::new(Phase::Starting);
    let probe = Arc::new(Probe::default());
    let mut owner = c.open(probe.clone(), false).unwrap();
    c.scope.request_close();
    assert_eq!(MainOwner::poll(&mut owner), Phase::Closing);
    assert!(c.control.requested.load(Ordering::Acquire));
    assert_eq!(c.control.drops.load(Ordering::Acquire), 0);
    assert!(process::sdk().load(Ordering::Acquire) && process::media().load(Ordering::Acquire));
    c.control.end(Err(Error::Interrupted));
    done(&mut owner, Err(Error::Interrupted));
    assert_eq!(probe.frames.load(Ordering::Acquire), 0);
}
#[test]
fn joint_stop_cannot_close_sck_port_before_an_already_admitted_callback_returns() {
    let _serial = gate::SERIAL.lock().unwrap();
    gate::free();
    let c = Case::new(Phase::Running);
    let probe = Arc::new(Probe::default());
    let mut owner = c.open(probe.clone(), false).unwrap();
    c.control.held.store(true, Ordering::Release);
    c.scope.request_close();
    MainOwner::poll(&mut owner);
    assert!(c.port.accepting());
    assert_eq!(c.frame(1), Ok(true));
    gate::wait(|| probe.frames.load(Ordering::Acquire) == 1);
    c.control.held.store(false, Ordering::Release);
    c.control.close();
    c.control.end(Ok(()));
    done(&mut owner, Ok(()));
}
#[test]
fn consumer_failure_keeps_sdk_and_media_owned_until_actual_native_retirement() {
    let _serial = gate::SERIAL.lock().unwrap();
    gate::free();
    let c = Case::new(Phase::Running);
    let probe = Arc::new(Probe::default());
    probe.fail.store(true, Ordering::Release);
    let mut owner = c.open(probe.clone(), false).unwrap();
    c.frame(1).unwrap();
    gate::wait(|| c.port.failure() == Some(Error::Format));
    MainOwner::poll(&mut owner);
    assert!(c.control.requested.load(Ordering::Acquire));
    assert!(process::sdk().load(Ordering::Acquire) && process::media().load(Ordering::Acquire));
    assert_eq!(c.control.drops.load(Ordering::Acquire), 0);
    c.control.end(Err(Error::Format));
    done(&mut owner, Err(Error::Format));
}
#[test]
fn opener_preflight_failure_starts_no_consumer_and_releases_the_actual_gates() {
    let _serial = gate::SERIAL.lock().unwrap();
    gate::free();
    let c = Case::new(Phase::Starting);
    let probe = Arc::new(Probe::default());
    assert!(matches!(
        c.open(probe.clone(), true),
        Err(Error::Unavailable)
    ));
    gate::free();
    assert_eq!(c.control.opens.load(Ordering::Acquire), 1);
    assert_eq!(c.control.drops.load(Ordering::Acquire), 0);
    assert_eq!(probe.created.load(Ordering::Acquire), 0);
}
#[test]
fn foreign_port_or_missing_media_proof_never_reaches_the_native_opener() {
    let _serial = gate::SERIAL.lock().unwrap();
    gate::free();
    for foreign in [false, true] {
        let c = Case::new(Phase::Starting);
        let b = bridge(c.port.clone(), c.control.clone(), false);
        let port = if foreign {
            Port::for_take(PLAN, Storage::BgraSrgb, &c.scope, &c.prepared).unwrap()
        } else {
            c.port.clone()
        };
        let media = Permit::acquire(process::media()).unwrap();
        let opened = crate::ios_screen::Owner::start_ordered_with_media(
            Consent::app_screen(Lifecycle::default()).unwrap(),
            process::sdk(),
            b,
            Arc::new(|| {}),
            port,
            None,
            if foreign { Some(&media) } else { None },
        );
        assert!(matches!(opened, Err(Error::State)));
        assert_eq!(c.control.opens.load(Ordering::Acquire), 0);
        drop(media);
        gate::free();
    }
}
#[test]
fn mismatched_external_geometry_is_rejected_before_sdk_open() {
    let _serial = gate::SERIAL.lock().unwrap();
    gate::free();
    let c = Case::new(Phase::Starting);
    let control = c.control.clone();
    let port = c.port.clone();
    let result = Joint::start_take_in_process(
        &c.scope,
        crate::ios_screen::frames::Plan {
            width: 32,
            height: 16,
        },
        &c.prepared,
        settings(),
        move |_| Ok(bridge(port, control, false)),
        Arc::new(|| {}),
        |_| -> Result<Counter> { panic!("foreign geometry created consumer") },
    );
    assert!(matches!(result, Err(Error::Format)));
    assert_eq!(c.control.opens.load(Ordering::Acquire), 0);
    gate::free();
}
#[test]
fn scoped_port_reaches_real_take_store_and_finalizer_join_as_partial_only() {
    let _serial = gate::SERIAL.lock().unwrap();
    gate::free();
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    let (clock, prepared, start, _) = crate::media_take::tests::plans();
    let stop = start
        .stop(
            prepared.recording_id(),
            start.server_start_ms() + 100.,
            &clock,
        )
        .unwrap();
    let scope = Scope::new(prepared.origin(), Lifecycle::default());
    let returned = Arc::new(Gate::default());
    let blocked = returned.clone();
    let (mut take, ready) = Take::<Bridge<Fake>>::prepare_bound_test(
        archive,
        prepared.clone(),
        Spec {
            participant_name: "Synthetic SCK bridge".into(),
            label: "Private screen".into(),
            settings: settings(),
        },
        scope.clone(),
        move |stage| {
            if stage == FinalizerStage::BeforeReturn {
                pause(&blocked)
            }
        },
    )
    .unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(ready)
        .unwrap()
        .unwrap();
    let port = Port::for_take(PLAN, Storage::BgraSrgb, &scope, &prepared).unwrap();
    let exact = port.clone();
    let control = Control::new(Phase::Running);
    let native = control.clone();
    let codec = Factory::default();
    let enc = codec.clone();
    let at = (start.local_start_ms() * 1000.).round() as u64;
    take.start(
        start,
        &scope,
        PLAN,
        move |_| Ok(bridge(exact, native, false)),
        Arc::new(|| {}),
        move || enc.create(settings()).map_err(|_| Error::Platform),
        move |_| {
            Ok(Time {
                timestamp_us: at,
                duration_us: 100_000,
            })
        },
    )
    .unwrap();
    let m: Meta = meta(1, 1);
    port.submit_timed_bgra(
        m,
        &Owned::new(),
        fact(prepared.origin(), 1_000_000, m.pts, 100),
        || Ok(()),
    )
    .unwrap();
    gate::wait(|| codec.0.lock().unwrap().inputs.len() == 2);
    take.request_close(Some(stop)).unwrap();
    take.poll();
    assert!(Arc::ptr_eq(&control.port(), &port));
    assert!(process::sdk().load(Ordering::Acquire) && process::media().load(Ordering::Acquire));
    control.end(Ok(()));
    gate::wait(|| {
        take.poll();
        returned.entered()
    });
    assert!(take.poll().is_none());
    assert!(!process::sdk().load(Ordering::Acquire));
    assert!(process::media().load(Ordering::Acquire));
    assert_eq!(scope.phase(), Phase::Closing);
    returned.open();
    let mut report = None;
    gate::wait(|| {
        report = take.poll();
        report.is_some()
    });
    let report = report.unwrap().unwrap();
    assert!(!report.complete && !report.coverage_verified);
    assert_eq!(take.status().captured_seconds, 0.);
    assert_ne!(take.status().state, SourceState::Saved);
    assert!(
        report.tracks[0]
            .settings
            .contains_key("nativeIosScreenDraft")
    );
    assert_eq!(codec.0.lock().unwrap().drops, 1);
    assert_eq!(control.drops.load(Ordering::Acquire), 1);
    gate::free();
}
