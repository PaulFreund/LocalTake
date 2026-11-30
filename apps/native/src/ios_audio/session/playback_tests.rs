//! Every microphone-specific method panics. The receive-only path must use
//! its own category, the same process slot, and actual output-join contracts.
use super::*;

#[derive(Clone)]
pub(crate) struct Fixture {
    data: Arc<Data>,
    occupied: Arc<AtomicBool>,
}
struct OutputOnly(Arc<Data>);
impl Backend for OutputOnly {
    fn supports_output(&self) -> bool {
        true
    }
    fn playback_category(&mut self) -> Result<()> {
        self.0.step("playback_category")?;
        if let Some(event) = self.0.category_event.lock().unwrap().take() {
            self.0.signal().event(event);
        }
        Ok(())
    }
    fn output_route(&self) -> Result<OutputRoute> {
        self.0.step("output_route")?;
        let (uid, outputs, sample_rate, channels, configured) =
            self.0.route.lock().unwrap().clone();
        if self.0.route_event.swap(false, Ordering::AcqRel) {
            self.0.signal().event(Event::Route);
        }
        Ok(OutputRoute {
            uid,
            outputs,
            sample_rate,
            channels,
            configured,
        })
    }
    fn authorized(&self) -> bool {
        panic!("receive-only must not query microphone permission")
    }
    fn category(&mut self) -> Result<()> {
        panic!("receive-only must not set recording policy")
    }
    fn inputs(&self) -> Result<Inventory> {
        panic!("receive-only must not query input inventory")
    }
    fn select(&mut self, _: &str) -> Result<()> {
        panic!("receive-only cannot select input")
    }
    fn route(&self) -> Result<Route> {
        panic!("receive-only cannot inspect input route")
    }
    fn clear_preference(&mut self) -> Result<()> {
        panic!("receive-only never changes input preference")
    }
    fn idle(&self) -> Result<()> {
        self.0.step("idle")
    }
    fn activate(&mut self) -> Result<()> {
        self.0.step("activate")
    }
    fn deactivate(&mut self) -> Result<()> {
        self.0.step("deactivate")
    }
    fn restore_idle(&mut self) -> Result<()> {
        self.0.step("restore")
    }
}
impl Fixture {
    pub(crate) fn new() -> Self {
        let data = Data::new();
        data.authorized.store(false, Ordering::Release);
        *data.route.lock().unwrap() = ("private-system-output".into(), 1, 48000., 2, true);
        Self {
            data,
            occupied: slot(),
        }
    }
    pub(crate) fn prepare(&self, life: Lifecycle) -> Result<Owner<impl Backend + use<>>> {
        let data = self.data.clone();
        Owner::prepare_playback_with(life, self.occupied.clone(), move |signal| {
            data.step("watch")?;
            *data.signal.lock().unwrap() = Some(signal);
            Ok(OutputOnly(data))
        })
    }
    pub(crate) fn count(&self, step: &str) -> usize {
        self.data.count(step)
    }
    pub(crate) fn occupied(&self) -> bool {
        self.occupied.load(Ordering::Acquire)
    }
    pub(crate) fn fail(&self, step: &'static str) {
        self.data.failures.lock().unwrap().push(step);
    }
    pub(crate) fn interrupt(&self) {
        self.data.signal().event(Event::Interruption);
    }
}

#[test]
fn denied_microphone_policy_does_not_block_explicit_playback_or_expose_input() {
    let f = Fixture::new();
    let mut owner = f.prepare(Lifecycle::default()).unwrap();
    assert!(matches!(owner.access(), Err(Error::Input)));
    assert_eq!(owner.rearm_input(), Err(Error::Input));
    let access = owner.output_access().unwrap();
    assert_eq!(access.selected_uid(), "private-system-output");
    assert_eq!(
        access.settings(),
        Settings {
            sample_rate: 48000,
            channels: 2
        }
    );
    assert_eq!(access.check(), Ok(()));
    assert_eq!(f.count("playback_category"), 1);
    assert_eq!(f.count("activate"), 1);
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(f.count("deactivate"), 1);
    assert_eq!(f.count("restore"), 1);
    assert!(!f.occupied());
}

#[test]
fn shared_process_slot_excludes_capture_until_playback_is_actually_released() {
    let f = Fixture::new();
    let capture = Data::new();
    let mut owner = f.prepare(Lifecycle::default()).unwrap();
    let ticket = owner.output_access().unwrap().claim().unwrap();
    assert!(matches!(
        make(&capture, &f.occupied, Lifecycle::default()),
        Err(Error::Busy)
    ));
    assert_eq!(capture.count("watch"), 0);
    assert_eq!(owner.close(), Ok(Close::Pending));
    assert!(matches!(
        make(&capture, &f.occupied, Lifecycle::default()),
        Err(Error::Busy)
    ));
    ticket.joined(true);
    assert_eq!(owner.close(), Ok(Close::Closed));
    let mut record = make(&capture, &f.occupied, Lifecycle::default()).unwrap();
    assert!(record.access().is_ok());
    assert_eq!(record.close(), Ok(Close::Closed));
}

#[test]
fn playback_snapshot_rejects_invalid_route_before_a_worker_can_claim() {
    for route in [
        ("".into(), 1, 48000., 2, true),
        ("bad\0uid".into(), 1, 48000., 2, true),
        ("output".into(), 0, 48000., 2, true),
        ("output".into(), 2, 48000., 2, true),
        ("output".into(), 1, f64::NAN, 2, true),
        ("output".into(), 1, 48000.5, 2, true),
        ("output".into(), 1, 48000., 0, true),
        ("output".into(), 1, 48000., 9, true),
        ("output".into(), 1, 48000., 2, false),
    ] {
        let f = Fixture::new();
        *f.data.route.lock().unwrap() = route;
        assert!(matches!(f.prepare(Lifecycle::default()), Err(Error::Route)));
        assert_eq!(f.count("deactivate"), 1);
        assert_eq!(f.count("restore"), 1);
        assert!(!f.occupied());
    }
}

#[test]
fn output_route_epoch_and_short_lifecycle_changes_revoke_without_retargeting() {
    for event in 0..6 {
        let f = Fixture::new();
        let life = Lifecycle::default();
        let mut owner = f.prepare(life.clone()).unwrap();
        let output = owner.output_access().unwrap();
        match event {
            0 => f.data.route.lock().unwrap().0 = "different-output".into(),
            1 => f.data.route.lock().unwrap().2 = 44100.,
            2 => f.data.signal().event(Event::Route),
            3 => f.interrupt(),
            4 => f.data.signal().event(Event::MediaReset),
            _ => {
                life.suspend();
                life.resume();
            }
        }
        assert!(owner.output_access().is_err());
        assert!(output.check().is_err());
        assert!(output.claim().is_err());
        assert_eq!(f.count("activate"), 1);
        assert_eq!(owner.close(), Ok(Close::Closed));
        assert!(!f.occupied());
    }
}

#[test]
fn playback_prepare_and_cleanup_failures_preserve_original_slot_and_no_retry() {
    for fail in [
        "watch",
        "idle",
        "playback_category",
        "activate",
        "output_route",
    ] {
        let f = Fixture::new();
        f.fail(fail);
        assert!(f.prepare(Lifecycle::default()).is_err());
        assert!(!f.occupied());
        assert_eq!(
            f.count("playback_category"),
            usize::from(!matches!(fail, "watch" | "idle"))
        );
    }
    for fail in ["deactivate", "restore"] {
        let f = Fixture::new();
        let mut owner = f.prepare(Lifecycle::default()).unwrap();
        f.fail(fail);
        let error = owner.close().unwrap_err();
        assert!(matches!(error, Error::Release(_)));
        assert_eq!(owner.close(), Err(error));
        assert_eq!(f.count("deactivate"), 1);
        assert_eq!(f.count("restore"), 1);
        assert!(f.occupied());
        assert!(matches!(f.prepare(Lifecycle::default()), Err(Error::Busy)));
    }
}

#[test]
fn output_snapshot_races_rollback_before_committing_listen_permission() {
    for change in 0..3 {
        let f = Fixture::new();
        let life = Lifecycle::default();
        match change {
            0 => f.data.route_event.store(true, Ordering::Release),
            1 => *f.data.category_event.lock().unwrap() = Some(Event::Interruption),
            _ => {
                life.suspend();
                life.resume();
            }
        }
        // A new constructor after a completed lifecycle cycle belongs to the
        // new epoch; old preexisting keepers are covered by bridge tests.
        if change == 2 {
            let mut owner = f.prepare(life).unwrap();
            assert_eq!(owner.close(), Ok(Close::Closed));
        } else {
            assert!(f.prepare(life).is_err());
            assert!(!f.occupied());
        }
    }
}

#[test]
fn lost_output_join_receipt_quarantines_receive_only_session_permanently() {
    let f = Fixture::new();
    let mut owner = f.prepare(Lifecycle::default()).unwrap();
    let access = owner.output_access().unwrap();
    let ticket = access.claim().unwrap();
    assert!(matches!(access.claim(), Err(Error::Busy)));
    assert_eq!(owner.close(), Ok(Close::Pending));
    drop(ticket);
    let error = owner.close().unwrap_err();
    assert!(matches!(error, Error::Release(_)));
    assert_eq!(owner.close(), Err(error));
    assert_eq!(f.count("deactivate"), 0);
    assert!(f.occupied());
}

#[test]
fn existing_backend_cannot_be_used_as_playback_without_explicit_opt_in() {
    let d = Data::new();
    let occupied = slot();
    let make_backend = {
        let d = d.clone();
        move |signal| {
            *d.signal.lock().unwrap() = Some(signal);
            Ok(Fake(d))
        }
    };
    assert!(matches!(
        Owner::prepare_playback_with(Lifecycle::default(), occupied.clone(), make_backend),
        Err(Error::Route)
    ));
    assert_eq!(d.count("policy"), 0);
    assert_eq!(d.count("category"), 0);
    assert_eq!(d.count("activate"), 0);
    assert!(!occupied.load(Ordering::Acquire));
}
