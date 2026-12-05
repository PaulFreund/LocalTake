use super::*;
#[derive(Clone)]
pub(crate) struct Fixture {
    data: Arc<Data>,
    occupied: Arc<AtomicBool>,
    output: Arc<Mutex<(String, usize, f64, isize, bool)>>,
}
struct Duplex(Fake, Arc<Mutex<(String, usize, f64, isize, bool)>>);
impl Backend for Duplex {
    fn supports_output(&self) -> bool {
        true
    }
    fn output_route(&self) -> Result<OutputRoute> {
        self.0.0.step("output_route")?;
        let (uid, outputs, sample_rate, channels, configured) = self.1.lock().unwrap().clone();
        Ok(OutputRoute {
            uid,
            outputs,
            sample_rate,
            channels,
            configured,
        })
    }
    fn authorized(&self) -> bool {
        self.0.authorized()
    }
    fn idle(&self) -> Result<()> {
        self.0.idle()
    }
    fn category(&mut self) -> Result<()> {
        self.0.category()
    }
    fn activate(&mut self) -> Result<()> {
        self.0.activate()
    }
    fn inputs(&self) -> Result<Inventory> {
        self.0.inputs()
    }
    fn select(&mut self, uid: &str) -> Result<()> {
        self.0.select(uid)
    }
    fn route(&self) -> Result<Route> {
        self.0.route()
    }
    fn clear_preference(&mut self) -> Result<()> {
        self.0.clear_preference()
    }
    fn deactivate(&mut self) -> Result<()> {
        self.0.deactivate()
    }
    fn restore_idle(&mut self) -> Result<()> {
        self.0.restore_idle()
    }
}
impl Fixture {
    pub(crate) fn new() -> Self {
        Self::for_input("private-selected-input")
    }
    pub(crate) fn for_input(uid: &str) -> Self {
        Self {
            data: Data::for_input(uid),
            occupied: slot(),
            output: Arc::new(Mutex::new((
                "private-system-output".into(),
                1,
                48000.,
                2,
                true,
            ))),
        }
    }
    pub(crate) fn prepare(&self, life: Lifecycle) -> Result<Owner<impl Backend + use<>>> {
        let (data, output) = (self.data.clone(), self.output.clone());
        Owner::prepare_with(
            self.data.selected_uid.clone(),
            life,
            self.occupied.clone(),
            move |signal| {
                data.step("watch")?;
                *data.signal.lock().unwrap() = Some(signal);
                Ok(Duplex(Fake(data), output))
            },
        )
    }
    pub(crate) fn count(&self, step: &str) -> usize {
        self.data.count(step)
    }
    pub(crate) fn set_input_format(&self, sample_rate: f64, channels: isize) {
        let mut route = self.data.route.lock().unwrap();
        route.2 = sample_rate;
        route.3 = channels;
    }
    pub(crate) fn occupied(&self) -> bool {
        self.occupied.load(Ordering::Acquire)
    }
    pub(crate) fn interrupt(&self) {
        self.data.signal().event(Event::Interruption);
    }
    pub(crate) fn fail(&self, step: &'static str) {
        self.data.failures.lock().unwrap().push(step);
    }
}

#[test]
fn unsupported_output_request_does_not_retire_an_input_only_session() {
    let data = Data::new();
    let mut owner = owner(&data, &slot());
    let input = owner.access().unwrap();
    assert!(matches!(owner.output_access(), Err(Error::Route)));
    assert_eq!(input.check(), Ok(()));
    assert_eq!(owner.close(), Ok(Close::Closed));
    assert_eq!(data.count("deactivate"), 1);
}
#[test]
fn output_snapshot_requires_one_exact_finite_supported_route() {
    for value in [
        ("".into(), 1, 48000., 2, true),
        ("bad\0uid".into(), 1, 48000., 2, true),
        ("uid".into(), 0, 48000., 2, true),
        ("uid".into(), 2, 48000., 2, true),
        ("uid".into(), 1, f64::NAN, 2, true),
        ("uid".into(), 1, 48000.5, 2, true),
        ("uid".into(), 1, 48000., 0, true),
        ("uid".into(), 1, 48000., 9, true),
        ("uid".into(), 1, 48000., 2, false),
    ] {
        let fixture = Fixture::new();
        *fixture.output.lock().unwrap() = value;
        let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
        assert!(matches!(owner.output_access(), Err(Error::Route)));
        assert_eq!(owner.close(), Ok(Close::Closed));
        assert!(!fixture.occupied());
    }
}
#[test]
fn output_uid_or_format_change_revokes_both_roles_without_fallback() {
    for change in 0..3 {
        let fixture = Fixture::new();
        let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
        let input = owner.access().unwrap();
        let output = owner.output_access().unwrap();
        assert_eq!(output.selected_uid(), "private-system-output");
        assert_eq!(
            output.settings(),
            Settings {
                sample_rate: 48000,
                channels: 2
            }
        );
        {
            let mut route = fixture.output.lock().unwrap();
            match change {
                0 => route.0 = "other-output".into(),
                1 => route.2 = 44100.,
                _ => route.3 = 1,
            }
        }
        assert!(matches!(owner.output_access(), Err(Error::Route)));
        assert!(input.check().is_err());
        assert!(output.check().is_err());
        assert_eq!(owner.close(), Ok(Close::Closed));
        assert_eq!(fixture.count("category"), 1);
    }
}
#[test]
fn dropped_output_receipt_quarantines_the_session_without_native_retry() {
    let fixture = Fixture::new();
    let mut owner = fixture.prepare(Lifecycle::default()).unwrap();
    let output = owner.output_access().unwrap();
    let ticket = output.claim().unwrap();
    assert!(matches!(output.claim(), Err(Error::Busy)));
    assert!(matches!(owner.output_access(), Err(Error::Busy)));
    drop(ticket);
    let error = owner.close().unwrap_err();
    assert!(matches!(error, Error::Release(_)));
    assert_eq!(owner.close(), Err(error));
    assert_eq!(fixture.count("deactivate"), 0);
    assert!(fixture.occupied());
}
#[test]
fn short_lifecycle_and_os_interruptions_revoke_input_and_output() {
    for os_event in [false, true] {
        let life = Lifecycle::default();
        let fixture = Fixture::new();
        let mut owner = fixture.prepare(life.clone()).unwrap();
        let input = owner.access().unwrap();
        let output = owner.output_access().unwrap();
        if os_event {
            fixture.interrupt();
        } else {
            life.suspend();
            life.resume();
        }
        assert!(input.check().is_err());
        assert!(output.check().is_err());
        assert!(matches!(output.claim(), Err(Error::Interrupted)));
        assert_eq!(owner.close(), Ok(Close::Closed));
        assert!(!fixture.occupied());
    }
}
