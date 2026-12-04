use super::*;
#[path = "ios_tests.rs"]
mod ios;
use crate::audio_source::MacQueuePermit;
use std::cell::UnsafeCell;
use std::sync::{Mutex, atomic::AtomicUsize, mpsc};
static SLOTS: [events::Slot; 16] = [const { events::Slot::new() }; 16];
fn queue() -> *mut ffi::Queue {
    ptr::without_provenance_mut(0x9000)
}
struct Buffer {
    raw: UnsafeCell<ffi::QueueBuffer>,
    bytes: Box<[u8; BYTES]>,
}
impl Buffer {
    fn new() -> Box<Self> {
        let mut bytes = Box::new([0xA5; BYTES]);
        let raw = ffi::QueueBuffer {
            capacity: BYTES as u32,
            data: bytes.as_mut_ptr().cast(),
            byte_size: 0,
            user_data: ptr::null_mut(),
            description_capacity: 0,
            descriptions: ptr::null(),
            description_count: 0,
        };
        Box::new(Self {
            raw: UnsafeCell::new(raw),
            bytes,
        })
    }
}
#[derive(Default)]
struct Shared {
    trace: Mutex<Vec<&'static str>>,
    callback: Mutex<Option<Arc<Callback>>>,
    pcm: Mutex<Vec<Vec<u8>>>,
    occupied: Arc<AtomicBool>,
    failure: AtomicU8, // 1 prepare,2 enqueue,3 start,4 stop,5 dispose
    auto_return: AtomicBool,
    hold_prepare: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    hold_dispose: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    disable_after_prime: Mutex<Option<super::super::Audio>>,
}
impl Shared {
    fn add(&self, value: &'static str) {
        self.trace.lock().unwrap().push(value);
    }
    fn callback(&self) -> Arc<Callback> {
        self.callback.lock().unwrap().as_ref().unwrap().clone()
    }
    fn returned(&self, index: usize) {
        let cb = self.callback();
        cb.returned(queue(), cb.buffers[index].load(Ordering::Acquire));
    }
}
struct Fake {
    shared: Arc<Shared>,
    buffers: [Box<Buffer>; BUFFERS],
    _permit: MacQueuePermit,
}
impl Registration for Fake {
    fn prepare(&mut self) -> Result<()> {
        self.shared.add("prepare");
        self.shared
            .callback()
            .token
            .bind(queue())
            .map_err(|_| ROUTE)?;
        if let Some((entered, release)) = self.shared.hold_prepare.lock().unwrap().take() {
            entered.send(()).map_err(|_| INVALID)?;
            release.recv().map_err(|_| INVALID)?;
        }
        if self.shared.failure.load(Ordering::Acquire) == 1 {
            Err("prepare")
        } else {
            Ok(())
        }
    }
    fn buffer(&self, index: usize) -> *mut ffi::QueueBuffer {
        self.buffers[index].raw.get()
    }
    fn enqueue(&mut self, index: usize) -> Result<()> {
        self.shared.add("enqueue");
        self.shared
            .pcm
            .lock()
            .unwrap()
            .push(self.buffers[index].bytes.to_vec());
        if self.shared.failure.load(Ordering::Acquire) == 2 {
            return Err("enqueue");
        }
        if self.shared.auto_return.load(Ordering::Acquire) {
            self.shared.returned(index);
        }
        if self.shared.pcm.lock().unwrap().len() > BUFFERS {
            if let Some(audio) = self.shared.disable_after_prime.lock().unwrap().as_ref() {
                audio.set_enabled(false);
            }
        }
        Ok(())
    }
    fn start(&mut self) -> Result<()> {
        self.shared.add("start");
        if self.shared.failure.load(Ordering::Acquire) == 3 {
            Err("start")
        } else {
            Ok(())
        }
    }
    fn drain(&self) {
        self.shared.add("drain");
    }
    fn stop(&mut self) -> Result<()> {
        self.shared.add("stop");
        if self.shared.failure.load(Ordering::Acquire) == 4 {
            Err("stop")
        } else {
            Ok(())
        }
    }
    fn dispose(&mut self) -> Result<()> {
        self.shared.add("dispose");
        if let Some((entered, release)) = self.shared.hold_dispose.lock().unwrap().take() {
            entered.send(()).map_err(|_| INVALID)?;
            release.recv().map_err(|_| INVALID)?;
        }
        if self.shared.failure.load(Ordering::Acquire) == 5 {
            Err("dispose")
        } else {
            Ok(())
        }
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.shared.add("drop");
    }
}
fn build(index: usize, shared: Arc<Shared>, signal: Arc<Signal>) -> Result<Render<Fake>> {
    let permit = MacQueuePermit::acquire(&shared.occupied).map_err(|_| RELEASE)?;
    let token = SLOTS[index].reserve().map_err(|_| ROUTE)?;
    Render::build(signal, token, move |callback| {
        *shared.callback.lock().unwrap() = Some(callback);
        shared.add("create");
        Ok(Fake {
            shared,
            buffers: std::array::from_fn(|_| Buffer::new()),
            _permit: permit,
        })
    })
}
#[test]
fn pcm_copy_is_exact_bounded_finite_and_preserves_bytes_on_invalid_input() {
    let stream = format();
    assert_eq!(stream.sample_rate, 48000.);
    assert_eq!(stream.channels, 2);
    assert_eq!(stream.bytes_per_frame, 8);
    let mut buffer = Buffer::new();
    let mut values = [0.125; FRAMES];
    values[0] = -2.;
    values[1] = 2.;
    unsafe { fill(buffer.raw.get(), &values) }.unwrap();
    assert_eq!(buffer.raw.get_mut().byte_size as usize, BYTES);
    let actual: Vec<_> = buffer
        .bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    assert_eq!(&actual[..6], &[-1., -1., 1., 1., 0.125, 0.125]);
    assert!(actual.chunks_exact(2).all(|pair| pair[0] == pair[1]));
    let before = buffer.bytes.clone();
    values[FRAMES - 1] = f32::NAN;
    assert_eq!(unsafe { fill(buffer.raw.get(), &values) }, Err(INVALID));
    assert_eq!(
        unsafe { fill(buffer.raw.get(), &[0.; FRAMES - 1]) },
        Err(INVALID)
    );
    assert_eq!(*buffer.bytes, *before);
    buffer.raw.get_mut().capacity -= 1;
    assert_eq!(
        unsafe { fill(buffer.raw.get(), &[0.; FRAMES]) },
        Err(INVALID)
    );
    assert_eq!(
        unsafe { fill(ptr::null_mut(), &[0.; FRAMES]) },
        Err(INVALID)
    );
}
#[test]
fn silent_priming_uses_three_buffers_and_only_returned_index_can_be_rewritten() {
    let shared = Arc::new(Shared::default());
    let mut output = build(0, shared.clone(), Arc::new(Signal::new().unwrap())).unwrap();
    assert_eq!(shared.pcm.lock().unwrap().len(), BUFFERS);
    assert!(
        shared
            .pcm
            .lock()
            .unwrap()
            .iter()
            .all(|b| b.iter().all(|v| *v == 0))
    );
    shared.returned(1);
    assert_eq!(output.capacity(), Ok(Some(FRAMES)));
    assert_eq!(output.capacity(), Err(INVALID));
    output.write(&[0.25; FRAMES]).unwrap();
    assert_eq!(shared.pcm.lock().unwrap().len(), 4);
    // Measured at capacity(): three priming buffers submitted, the two not
    // yet returned still queued (minus what played since the return).
    let position = output.position().unwrap();
    assert!(position.device.is_none());
    assert_eq!(position.submitted, (BUFFERS * FRAMES) as u64);
    assert!(position.queued <= 2 * FRAMES);
    assert!(position.uncertainty <= Duration::from_millis(10));
    output.close().unwrap();
    assert!(!shared.occupied.load(Ordering::Acquire));
}
#[test]
fn foreign_or_duplicate_callback_retires_admission_without_reusing_native_extents() {
    for duplicate in [false, true] {
        let shared = Arc::new(Shared::default());
        let mut output = build(1, shared.clone(), Arc::new(Signal::new().unwrap())).unwrap();
        let cb = shared.callback();
        if duplicate {
            shared.returned(0);
            shared.returned(0);
        } else {
            cb.returned(queue(), ptr::without_provenance_mut(0x1234));
        }
        assert_eq!(output.capacity(), Err(INVALID));
        assert!(!cb.open.load(Ordering::Acquire));
        assert_eq!(shared.pcm.lock().unwrap().len(), 3);
        assert_eq!(output.close(), Err(INVALID));
    }
}
#[test]
fn reported_route_event_is_sticky_and_closed_late_callback_reads_no_buffer() {
    let shared = Arc::new(Shared::default());
    let mut output = build(2, shared.clone(), Arc::new(Signal::new().unwrap())).unwrap();
    let cb = shared.callback();
    SLOTS[2].notify(cb.token.context(), queue(), ffi::CURRENT_DEVICE);
    assert_eq!(output.capacity(), Err(ROUTE));
    assert_eq!(output.close(), Err(ROUTE));
    cb.returned(ptr::null_mut(), ptr::without_provenance_mut(1));
    assert_eq!(cb.error.load(Ordering::Acquire), 0);
    assert!(!shared.occupied.load(Ordering::Acquire));
}
#[test]
fn prepare_enqueue_and_start_failures_close_partial_registration_exactly_once() {
    for stage in [1, 2, 3] {
        let shared = Arc::new(Shared::default());
        shared.failure.store(stage, Ordering::Release);
        assert!(build(3, shared.clone(), Arc::new(Signal::new().unwrap())).is_err());
        let trace = shared.trace.lock().unwrap();
        assert_eq!(trace.iter().filter(|v| **v == "dispose").count(), 1);
        assert_eq!(
            trace.iter().filter(|v| **v == "stop").count(),
            usize::from(stage == 3)
        );
        assert_eq!(trace.last(), Some(&"drop"));
        assert!(!shared.occupied.load(Ordering::Acquire));
    }
}
#[test]
fn stop_failure_releases_permit_only_after_successful_dispose_and_is_cached() {
    let shared = Arc::new(Shared::default());
    let mut output = build(4, shared.clone(), Arc::new(Signal::new().unwrap())).unwrap();
    shared.failure.store(4, Ordering::Release);
    assert_eq!(output.close(), Err("stop"));
    assert_eq!(output.close(), Err("stop"));
    assert!(!shared.occupied.load(Ordering::Acquire));
    assert_eq!(
        shared
            .trace
            .lock()
            .unwrap()
            .iter()
            .filter(|v| **v == "dispose")
            .count(),
        1
    );
}
#[test]
fn failed_dispose_retains_registration_and_process_permit_without_retry() {
    let shared = Arc::new(Shared::default());
    let mut output = build(5, shared.clone(), Arc::new(Signal::new().unwrap())).unwrap();
    shared.failure.store(5, Ordering::Release);
    assert_eq!(output.close(), Err(RELEASE));
    assert_eq!(output.close(), Err(RELEASE));
    assert!(shared.occupied.load(Ordering::Acquire));
    assert!(!shared.trace.lock().unwrap().contains(&"drop"));
    assert!(MacQueuePermit::acquire(&shared.occupied).is_err());
    // One small synthetic registration retained to exercise uncertain disposal;
    // no actual native queue, callback thread, sensor or speaker is created.
}
#[test]
fn stopped_signal_never_enters_the_native_constructor() {
    let signal = Arc::new(Signal::new().unwrap());
    signal.stop();
    let token = SLOTS[6].reserve().unwrap();
    let called = AtomicUsize::new(0);
    let result: Result<Render<Fake>> = Render::build(signal, token, |_| {
        called.fetch_add(1, Ordering::AcqRel);
        Err("unexpected")
    });
    assert!(result.is_err());
    assert_eq!(called.load(Ordering::Acquire), 0);
}
#[test]
fn changed_consent_during_held_prepare_disposes_without_priming_or_start() {
    let audio = super::super::Audio::available();
    audio.set_enabled(true);
    let signal = Arc::new(
        Signal::new()
            .unwrap()
            .with_owner(audio.clone(), audio.state().revision),
    );
    let shared = Arc::new(Shared::default());
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *shared.hold_prepare.lock().unwrap() = Some((entered_tx, release_rx));
    let s = shared.clone();
    let worker = std::thread::spawn(move || build(7, s, signal).err());
    entered_rx.recv().unwrap();
    audio.set_enabled(false);
    release_tx.send(()).unwrap();
    assert_eq!(worker.join().unwrap(), Some(CANCELLED));
    assert!(shared.pcm.lock().unwrap().is_empty());
    assert!(!shared.trace.lock().unwrap().contains(&"start"));
    assert!(!shared.occupied.load(Ordering::Acquire));
}
#[test]
fn capacity_wait_is_cancelled_and_invalid_write_cannot_enqueue_or_retry() {
    let shared = Arc::new(Shared::default());
    let signal = Arc::new(Signal::new().unwrap());
    let s = shared.clone();
    let cancel = signal.clone();
    let (ready_tx, ready_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut output = build(8, s, signal).unwrap();
        ready_tx.send(()).unwrap();
        output.capacity()
    });
    ready_rx.recv().unwrap();
    cancel.stop();
    assert_eq!(worker.join().unwrap(), Ok(None));
    let shared = Arc::new(Shared::default());
    let mut output = build(9, shared.clone(), Arc::new(Signal::new().unwrap())).unwrap();
    shared.returned(0);
    output.capacity().unwrap();
    assert_eq!(output.write(&[f32::INFINITY; FRAMES]), Err(INVALID));
    assert_eq!(output.capacity(), Err(INVALID));
    assert_eq!(shared.pcm.lock().unwrap().len(), 3);
}
#[test]
fn real_playback_worker_requires_explicit_enable_and_uses_the_same_owned_backend() {
    let audio = super::super::Audio::available();
    let shared = Arc::new(Shared::default());
    shared.auto_return.store(true, Ordering::Release);
    *shared.disable_after_prime.lock().unwrap() = Some(audio.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let (s, c) = (shared.clone(), calls.clone());
    let backend: super::super::Backend = Arc::new(move |signal| {
        c.fetch_add(1, Ordering::AcqRel);
        Ok(Box::new(build(10, s.clone(), signal)?))
    });
    let mut idle =
        super::super::Worker::spawn(audio.clone(), audio.state().revision, backend.clone())
            .unwrap();
    idle.thread.take().unwrap().join().unwrap();
    assert_eq!(calls.load(Ordering::Acquire), 0);
    audio.set_enabled(true);
    let mut enabled =
        super::super::Worker::spawn(audio.clone(), audio.state().revision, backend).unwrap();
    enabled.thread.take().unwrap().join().unwrap();
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert!(!audio.state().enabled);
    assert_eq!(shared.pcm.lock().unwrap().len(), 4);
    assert_eq!(shared.trace.lock().unwrap().last(), Some(&"drop"));
}
#[test]
fn held_dispose_keeps_actual_worker_and_permit_until_return_and_ignores_late_callback() {
    let audio = super::super::Audio::available();
    audio.set_enabled(true);
    let signal = Arc::new(
        Signal::new()
            .unwrap()
            .with_owner(audio.clone(), audio.state().revision),
    );
    let shared = Arc::new(Shared::default());
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    *shared.hold_dispose.lock().unwrap() = Some((entered_tx, release_rx));
    let (s, stop) = (shared.clone(), signal.clone());
    let worker = std::thread::spawn(move || {
        let _output = build(11, s, signal).unwrap();
        stop.stop();
    });
    entered_rx.recv().unwrap();
    assert!(!worker.is_finished());
    assert!(shared.occupied.load(Ordering::Acquire));
    shared
        .callback()
        .returned(ptr::null_mut(), ptr::without_provenance_mut(1));
    release_tx.send(()).unwrap();
    worker.join().unwrap();
    assert!(!shared.occupied.load(Ordering::Acquire));
    assert_eq!(shared.trace.lock().unwrap().last(), Some(&"drop"));
}
#[test]
fn actual_property_c_abi_callback_uses_output_slot_and_cannot_poison_a_reused_address() {
    let first = EVENTS.reserve().unwrap();
    first.bind(queue()).unwrap();
    let listener: ffi::PropertyListener = changed;
    listener(first.context(), queue(), ffi::STREAM_DESCRIPTION);
    assert!(first.check().is_err());
    first.close();
    let next = EVENTS.reserve().unwrap();
    next.bind(queue()).unwrap();
    listener(first.context(), queue(), ffi::CURRENT_DEVICE);
    assert_eq!(next.check(), Ok(()));
    next.close();
}
