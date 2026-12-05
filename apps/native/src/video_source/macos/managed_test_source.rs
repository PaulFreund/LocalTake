//! Explicit synthetic registration for managed-owner tests. No OS API or sensor.
use super::*;
use crate::{video_source, video_worker};
use localtake_native_core::PreparedTake;
use std::sync::atomic::AtomicUsize;

pub(crate) fn settings(_: localtake_native_core::Quality) -> Settings {
    Settings {
        width: 16,
        height: 16,
        rate_num: 30,
        rate_den: 1,
        bitrate: 2_000_000,
    }
}
#[derive(Default)]
pub(crate) struct Probe {
    callback: Mutex<Option<Callback>>,
    source_state: Mutex<Option<tokio::sync::watch::Receiver<video_source::State>>>,
    occupied: Arc<AtomicBool>,
    device_id: Option<&'static str>,
    pub(crate) prepared: AtomicUsize,
    pub(crate) starts: AtomicUsize,
    pub(crate) stops: AtomicUsize,
    pub(crate) drains: AtomicUsize,
    pub(crate) disposed: AtomicUsize,
    stop_gate: (Mutex<bool>, Condvar),
}
impl Probe {
    pub(crate) fn for_device(id: &'static str, occupied: Arc<AtomicBool>) -> Self {
        Self {
            device_id: Some(id),
            occupied,
            ..Self::default()
        }
    }
    fn device_id(&self) -> &str {
        self.device_id.unwrap_or("private-synthetic-camera-identifier")
    }
    fn observed(self: &Arc<Self>, factory: video_source::Factory) -> video_source::Factory {
        let probe = self.clone();
        Arc::new(move |plan, settings, input| {
            let result = factory(plan, settings, input);
            if let Ok((_, state)) = &result {
                *probe.source_state.lock().unwrap() = Some(state.clone());
            }
            result
        })
    }
    pub(crate) fn sample_diagnostic(&self, plan: &PreparedTake, at_us: u64, index: u64) -> String {
        let phase = self
            .callback
            .lock()
            .unwrap()
            .as_ref()
            .map(Callback::diagnostic_phase);
        let source = self
            .source_state
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| *s.borrow());
        let loss = self
            .callback
            .lock()
            .unwrap()
            .as_ref()
            .map(|c| c.0.test_loss_diagnostic());
        let now_us = plan.origin().elapsed().as_micros();
        format!(
            "managed synthetic acquisition: index={index} planned_us={at_us} now_us={now_us} lag_us={} phase={phase:?} source={source:?} loss={loss:?} prepared={} starts={} stops={} drains={} disposed={}",
            now_us.saturating_sub(at_us as u128),
            self.prepared.load(Ordering::Acquire),
            self.starts.load(Ordering::Acquire),
            self.stops.load(Ordering::Acquire),
            self.drains.load(Ordering::Acquire),
            self.disposed.load(Ordering::Acquire)
        )
    }
    pub(crate) fn ios_live_factory(
        self: &Arc<Self>,
        camera: &video_source::ios::Camera,
        room: Arc<AtomicBool>,
    ) -> video_source::LiveFactory {
        let shared = self.clone();
        camera.factory_scoped_with(
            settings(localtake_native_core::Quality::P720),
            self.occupied.clone(),
            move |_| FakeLive(Fake(shared.clone())),
            Some(room),
        )
    }
    pub(crate) fn live_sample(&self, origin: Instant, value: u8) -> Result<bool> {
        let local = origin.elapsed().as_nanos() as u64;
        let stamp = super::original_tests::fact(
            origin,
            local,
            Time {
                value: 60,
                scale: 30,
                flags: 1,
                epoch: 0,
            },
            0,
        );
        self.callback
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .fill_timed(stamp, |out| {
                out.fill(value);
                Ok(Color::Bt709Limited(video_source::Transfer::Bt709))
            })
    }
    pub(crate) fn ios_factory(
        self: &Arc<Self>,
        camera: &video_source::ios::Camera,
        room: Arc<AtomicBool>,
    ) -> video_source::Factory {
        let shared = self.clone();
        self.observed(camera.original_scoped_with(
            self.occupied.clone(),
            move |_| Fake(shared.clone()),
            Some(room),
        ))
    }
    pub(crate) fn factory(self: &Arc<Self>) -> video_source::Factory {
        let shared = self.clone();
        self.observed(Arc::new(move |plan, settings, input| {
            input.validate_macos_camera_binding(&plan, settings)?;
            let shared = shared.clone();
            video_source::Source::spawn(plan, settings, input, move |control| {
                original::run(control, move |wake| {
                    Owner::prepare_original_with(
                        "private-synthetic-camera-identifier".into(),
                        settings,
                        shared.occupied.clone(),
                        move || Fake(shared),
                        wake,
                    )
                })
            })
        }))
    }
    pub(crate) fn running(&self) -> bool {
        self.callback
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|c| c.0.phase() == Phase::Running)
    }
    pub(crate) fn sample(
        &self,
        plan: &PreparedTake,
        at_us: u64,
        index: u64,
    ) -> video_worker::macos_camera::Origin {
        // Clock qualification can fail before callback admission. Keep the
        // acquisition context for that failure as well as a callback loss.
        struct Diagnostic<'a>(&'a Probe, &'a PreparedTake, u64, u64);
        impl Drop for Diagnostic<'_> {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    eprintln!("{}", self.0.sample_diagnostic(self.1, self.2, self.3));
                }
            }
        }
        let _diagnostic = Diagnostic(self, plan, at_us, index);
        let stamp = super::original_tests::fact(
            plan.origin(),
            at_us * 1000,
            Time {
                value: 60 + index as i64,
                scale: 30,
                flags: 1,
                epoch: 0,
            },
            0,
        );
        let duration = Time {
            value: 1,
            scale: 30,
            flags: 1,
            epoch: 0,
        };
        let callback = self.callback.lock().unwrap().as_ref().unwrap().clone();
        assert_eq!(
            callback.0.synthetic_original(stamp, duration, |b| {
                b.fill(40 + index as u8);
                Ok(Color::Bt709Limited(video_source::Transfer::Bt709))
            }),
            Ok(true)
        );
        video_worker::macos_camera::Origin {
            stamp,
            duration,
            sequence: index + 1,
        }
    }
    pub(crate) fn lose(&self) {
        self.callback.lock().unwrap().as_ref().unwrap().dropped();
    }
    pub(crate) fn hold_stop(&self) {
        *self.stop_gate.0.lock().unwrap() = true;
    }
    pub(crate) fn release_stop(&self) {
        *self.stop_gate.0.lock().unwrap() = false;
        self.stop_gate.1.notify_all();
    }
}
struct Fake(Arc<Probe>);
impl Registration for Fake {
    fn prepare(&mut self, id: &str, _: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, self.0.device_id());
        assert!(callback.original());
        *self.0.callback.lock().unwrap() = Some(callback);
        self.0.prepared.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        Ok(())
    }
    fn start(&mut self) -> Result<()> {
        self.0.starts.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stops.fetch_add(1, Ordering::AcqRel);
        let held = self.0.stop_gate.0.lock().unwrap();
        let (held, timed) = self
            .0
            .stop_gate
            .1
            .wait_timeout_while(held, Duration::from_secs(5), |held| *held)
            .unwrap();
        if *held || timed.timed_out() {
            return Err(Error::Timeout);
        }
        Ok(())
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.drains.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.0.disposed.fetch_add(1, Ordering::AcqRel);
    }
}
struct FakeLive(Fake);
impl Registration for FakeLive {
    fn prepare(&mut self, id: &str, _: Layout, callback: Callback) -> Result<()> {
        assert_eq!(id, self.0.0.device_id());
        assert!(!callback.original());
        *self.0.0.callback.lock().unwrap() = Some(callback);
        self.0.0.prepared.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        self.0.check()
    }
    fn start(&mut self) -> Result<()> {
        self.0.start()
    }
    fn stop(&mut self) -> Result<()> {
        self.0.stop()
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.0.detach_and_drain()
    }
}
