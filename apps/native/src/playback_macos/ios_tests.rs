use super::super::super::{Audio, Worker};
use super::*;
use crate::ios_audio::session::{Close, tests::duplex::Fixture};
use localtake_native_core::Lifecycle;

static IOS_SLOTS: [events::Slot; 3] = [const { events::Slot::new() }; 3];
struct Receipt {
    fake: Fake,
    signal: Arc<Signal>,
}
impl Registration for Receipt {
    fn prepare(&mut self) -> Result<()> {
        self.fake.prepare()
    }
    fn buffer(&self, index: usize) -> *mut ffi::QueueBuffer {
        self.fake.buffer(index)
    }
    fn enqueue(&mut self, index: usize) -> Result<()> {
        self.fake.enqueue(index)
    }
    fn start(&mut self) -> Result<()> {
        self.fake.start()
    }
    fn drain(&self) {
        self.fake.drain();
    }
    fn stop(&mut self) -> Result<()> {
        self.fake.stop()
    }
    fn dispose(&mut self) -> Result<()> {
        self.fake.dispose()
    }
    fn released(&self, confirmed: bool) {
        self.fake
            .shared
            .add(if confirmed { "released" } else { "uncertain" });
        self.signal.ios_queue_disposed(confirmed);
    }
}
fn check(index: usize, failure: u8) {
    let data = Fixture::new();
    let mut owner = data.prepare(Lifecycle::default()).unwrap();
    let access = owner.output_access().unwrap();
    let shared = Arc::new(Shared::default());
    shared.failure.store(failure, Ordering::Release);
    let observed = shared.clone();
    let audio = Audio::available();
    audio.set_enabled(true);
    let mut worker = Worker::spawn(
        audio.clone(),
        audio.state().revision,
        Arc::new(move |signal| {
            signal.bind_ios_session(access.clone())?;
            let permit = MacQueuePermit::acquire(&observed.occupied).map_err(|_| RELEASE)?;
            let token = IOS_SLOTS[index].reserve().map_err(|_| ROUTE)?;
            let signal_for_native = signal.clone();
            let observed = observed.clone();
            Ok(Box::new(Render::build(signal, token, move |callback| {
                signal_for_native.ios_queue_attempt()?;
                *observed.callback.lock().unwrap() = Some(callback);
                Ok(Receipt {
                    fake: Fake {
                        shared: observed,
                        buffers: std::array::from_fn(|_| Buffer::new()),
                        _permit: permit,
                    },
                    signal: signal_for_native,
                })
            })?))
        }),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !audio.state().ready {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    worker.request_close();
    let receipt = if failure == 0 {
        "released"
    } else {
        "uncertain"
    };
    while !shared.trace.lock().unwrap().contains(&receipt) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    // Native release is already reported; only actual Worker::join may settle.
    assert_eq!(owner.close(), Ok(Close::Pending));
    assert_eq!(data.count("deactivate"), 0);
    worker.join();
    let trace = shared.trace.lock().unwrap().clone();
    let disposed = trace.iter().position(|v| *v == "dispose").unwrap();
    let reported = trace.iter().position(|v| *v == receipt).unwrap();
    assert!(disposed < reported);
    assert_eq!(trace.iter().filter(|v| **v == "dispose").count(), 1);
    if failure == 0 {
        assert_eq!(&trace[disposed..reported], &["dispose", "drain"]);
        assert_eq!(owner.close(), Ok(Close::Closed));
        assert_eq!(data.count("deactivate"), 1);
        assert!(!shared.occupied.load(Ordering::Acquire));
    } else {
        assert!(matches!(
            owner.close(),
            Err(crate::ios_audio::session::Error::Release(_))
        ));
        assert_eq!(data.count("deactivate"), 0);
        assert!(data.occupied());
        assert_eq!(shared.occupied.load(Ordering::Acquire), failure == 5);
    }
}
#[test]
fn shared_queue_acknowledges_only_after_dispose_drain_and_actual_worker_join() {
    check(0, 0);
}
#[test]
fn shared_queue_stop_failure_cannot_prove_ios_session_release() {
    check(1, 4);
}
#[test]
fn shared_queue_dispose_failure_keeps_ios_queue_and_session_quarantined() {
    check(2, 5);
}
