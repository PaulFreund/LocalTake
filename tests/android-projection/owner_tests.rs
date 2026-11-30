use super::*;
#[path = "original_tests.rs"]
mod original_tests;
#[path = "qualified_tests.rs"]
mod qualified_tests;
#[path = "stream_tests.rs"]
mod stream_tests;
use std::{
    collections::VecDeque,
    rc::Rc,
    thread::{self, ThreadId},
};

#[derive(Default)]
struct Script {
    owner: Option<ThreadId>,
    calls: Vec<&'static str>,
    images: VecDeque<super::super::Result<Option<Frame>>>,
    pause_gate: bool,
    close_gate: bool,
    next_gate: bool,
    check_error: Option<super::super::Error>,
    pause_error: Option<super::super::Error>,
    start_error: Option<super::super::Error>,
    panic_next: bool,
    dropped: bool,
    preview_attempts: Vec<Instant>,
    qualified_first: Option<u64>,
}
#[derive(Clone)]
struct Harness(Arc<(Mutex<Script>, Condvar)>);
struct Unblock(Harness);
impl Drop for Unblock {
    fn drop(&mut self) {
        self.0.edit(|s| {
            s.pause_gate = false;
            s.close_gate = false;
            s.next_gate = false;
        });
    }
}
impl Harness {
    fn new() -> Self {
        Self(Arc::new((Mutex::new(Script::default()), Condvar::new())))
    }
    fn edit(&self, f: impl FnOnce(&mut Script)) {
        f(&mut self.0.0.lock().unwrap());
        self.0.1.notify_all();
    }
    fn wait(&self, predicate: impl Fn(&Script) -> bool) {
        let deadline = deadline();
        let mut s = self.0.0.lock().unwrap();
        while !predicate(&s) {
            let left = deadline
                .checked_duration_since(Instant::now())
                .expect("synthetic owner wait");
            s = self.0.1.wait_timeout(s, left).unwrap().0;
        }
    }
    fn called(&self, name: &str, count: usize) {
        self.wait(|s| s.calls.iter().filter(|n| **n == name).count() >= count);
    }
    fn push(&self, ns: i64) {
        self.edit(|s| s.images.push_back(Ok(Some(image(ns)))));
    }
    fn spawn(&self) -> Owner {
        let h = self.clone();
        let owner = Owner::spawn(move || Ok(Fake::new(h))).unwrap();
        assert_eq!(owner.wait_prepared(deadline()).unwrap(), Some((16, 16)));
        owner
    }
}
// Rc makes the actual synthetic device !Send too. Only its factory crosses the
// thread boundary, exactly as for the real JNI/SDK owner.
struct Fake {
    h: Harness,
    thread: ThreadId,
    _local: Rc<()>,
    reader: super::super::Reader,
}
impl Fake {
    fn new(h: Harness) -> Self {
        let thread = thread::current().id();
        h.edit(|s| {
            assert!(s.owner.is_none());
            s.owner = Some(thread);
            s.calls.push("claim");
        });
        Self {
            h,
            thread,
            _local: Rc::new(()),
            reader: super::super::Reader::new((16, 16)).unwrap(),
        }
    }
    fn call(&self, name: &'static str) {
        assert_eq!(self.thread, thread::current().id());
        self.h.edit(|s| s.calls.push(name));
    }
}
impl Device for Fake {
    fn size(&self) -> (u32, u32) {
        self.call("size");
        (16, 16)
    }
    fn check(&mut self) -> super::super::Result<()> {
        self.call("check");
        self.h.0.0.lock().unwrap().check_error.map_or(Ok(()), Err)
    }
    fn start(&mut self) -> super::super::Result<()> {
        self.call("start");
        self.h.0.0.lock().unwrap().start_error.map_or(Ok(()), Err)
    }
    fn pause(&mut self) -> super::super::Result<()> {
        self.call("pause");
        let mut s = self.h.0.0.lock().unwrap();
        while s.pause_gate {
            s = self.h.0.1.wait(s).unwrap();
        }
        s.pause_error.map_or(Ok(()), Err)
    }
    fn next(&mut self, timeout_ms: u32) -> super::super::Result<Option<Frame>> {
        self.call("next");
        assert_eq!(timeout_ms, 50);
        let mut s = self.h.0.0.lock().unwrap();
        while s.next_gate {
            s = self.h.0.1.wait(s).unwrap();
        }
        let panic_next = s.panic_next;
        if panic_next {
            drop(s);
            panic!("synthetic next panic");
        }
        if s.images.is_empty() {
            s = self
                .h
                .0
                .1
                .wait_timeout(s, Duration::from_millis(u64::from(timeout_ms)))
                .unwrap()
                .0;
        }
        let frame = s.images.pop_front().unwrap_or(Ok(None))?;
        drop(s);
        // Exercise the same real Reader across every consumer switch, rather
        // than inventing a new timestamp sequence for each synthetic consumer.
        frame
            .map(|f| {
                self.reader.read(
                    super::super::Metadata {
                        api: 34,
                        format: 1,
                        data_space: super::super::DATASPACE_SRGB,
                        timestamp_ns: f.timestamp_ns,
                        storage: (16, 16),
                        crop: (0, 0, 16, 16),
                        row: 64,
                        pixel: 4,
                    },
                    &f.bgra,
                )
            })
            .transpose()
    }
    fn preview(&mut self, timeout_ms: u32) -> super::super::Result<Option<Frame>> {
        self.call("preview");
        self.h.edit(|s| s.preview_attempts.push(Instant::now()));
        self.next(timeout_ms)
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.call("close");
        let mut s = self.h.0.0.lock().unwrap();
        while s.close_gate {
            s = self.h.0.1.wait(s).unwrap();
        }
        s.dropped = true;
        self.h.0.1.notify_all();
    }
}
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(5)
}
fn short() -> Instant {
    Instant::now() + Duration::from_millis(10)
}
fn image(ns: i64) -> Frame {
    Frame {
        width: 16,
        height: 16,
        timestamp_ns: ns,
        ready: None,
        color: Some(super::super::ColorFact {
            api: 34,
            data_space: super::super::DATASPACE_SRGB,
        }),
        bgra: [23, 23, 23, 255].repeat(256),
    }
}
fn take(c: &mut Consumer) -> Frame {
    c.next(deadline()).unwrap().unwrap()
}
fn release(c: &Consumer) {
    c.request_close();
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::Paused));
}
fn joined(owner: &mut Owner) -> Completion {
    let out = owner.join();
    assert!(out.actual_owner_thread_joined);
    assert_eq!(owner.join(), out);
    out
}

#[test]
fn one_non_send_device_survives_preview_original_and_consumer_gaps() {
    let h = Harness::new();
    let mut owner = h.spawn();
    let mut preview = owner.acquire(Delivery::Latest).unwrap();
    h.push(101);
    assert_eq!(take(&mut preview), image(101));
    release(&preview);
    assert!(!h.0.0.lock().unwrap().dropped);
    let mut original = owner.acquire(Delivery::FailOnReplace).unwrap();
    // Old controls remain inert even after the newer consumer starts.
    preview.request_close();
    drop(preview);
    h.push(202);
    assert_eq!(take(&mut original), image(202));
    release(&original);
    let mut next_preview = owner.acquire(Delivery::Latest).unwrap();
    original.request_close();
    h.push(303);
    assert_eq!(take(&mut next_preview), image(303));
    release(&next_preview);
    assert_eq!(joined(&mut owner).end, Ok(()));
    let s = h.0.0.lock().unwrap();
    assert_ne!(s.owner, Some(thread::current().id()));
    for (name, count) in [("claim", 1), ("start", 3), ("pause", 3), ("close", 1)] {
        assert_eq!(
            s.calls.iter().filter(|n| **n == name).count(),
            count,
            "{name}"
        );
    }
}
#[test]
fn release_timeout_cannot_free_busy_slot_or_claim_a_thread_join() {
    let h = Harness::new();
    h.edit(|s| s.pause_gate = true);
    let mut owner = h.spawn();
    let _unblock = Unblock(h.clone());
    let c = owner.acquire(Delivery::Latest).unwrap();
    h.called("next", 1);
    c.request_close();
    h.called("pause", 1);
    assert_eq!(c.wait_retired(short()), None);
    assert!(matches!(owner.acquire(Delivery::Latest), Err(Error::Busy)));
    assert!(owner.thread.is_some() && owner.completion.is_none());
    h.edit(|s| s.pause_gate = false);
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::Paused));
    let next = owner.acquire(Delivery::Latest).unwrap();
    c.request_close();
    assert!(matches!(owner.acquire(Delivery::Latest), Err(Error::Busy)));
    release(&next);
    assert_eq!(joined(&mut owner).end, Ok(()));
}
#[test]
fn consumer_drop_keeps_slot_until_exact_pause_returns() {
    let h = Harness::new();
    h.edit(|s| s.pause_gate = true);
    let mut owner = h.spawn();
    let _unblock = Unblock(h.clone());
    let c = owner.acquire(Delivery::Latest).unwrap();
    h.called("next", 1);
    let proof = c.retired.clone();
    drop(c);
    h.called("pause", 1);
    assert_eq!(proof.load(Ordering::Acquire), 0);
    assert!(matches!(owner.acquire(Delivery::Latest), Err(Error::Busy)));
    h.edit(|s| s.pause_gate = false);
    // Wait on the real condition, not a timing assumption.
    let mut s = owner.shared.lock();
    let until = deadline();
    while s.slot.is_some() {
        s = owner
            .shared
            .1
            .wait_timeout(
                s,
                until
                    .checked_duration_since(Instant::now())
                    .expect("retirement deadline"),
            )
            .unwrap()
            .0;
    }
    assert_eq!(proof.load(Ordering::Acquire), 1);
    drop(s);
    assert_eq!(joined(&mut owner).end, Ok(()));
}
#[test]
fn in_flight_frame_is_fenced_before_release_and_never_reaches_new_consumer() {
    let h = Harness::new();
    h.edit(|s| s.next_gate = true);
    let mut owner = h.spawn();
    let _unblock = Unblock(h.clone());
    let mut old = owner.acquire(Delivery::Latest).unwrap();
    h.called("next", 1);
    old.request_close();
    h.push(1001);
    h.edit(|s| s.next_gate = false);
    assert_eq!(old.wait_retired(deadline()), Some(Retirement::Paused));
    assert_eq!(old.next(short()), Err(Error::Released));
    let mut new = owner.acquire(Delivery::Latest).unwrap();
    h.push(2002);
    assert_eq!(take(&mut new).timestamp_ns, 2002);
    release(&new);
    assert_eq!(joined(&mut owner).end, Ok(()));
}
#[test]
fn original_handover_overflow_is_terminal_and_clears_queued_frame() {
    let h = Harness::new();
    let mut owner = h.spawn();
    let mut c = owner.acquire(Delivery::FailOnReplace).unwrap();
    h.push(1);
    h.push(2);
    h.called("close", 1);
    h.wait(|s| s.dropped);
    assert_eq!(c.next(deadline()), Err(Error::Full));
    assert!(matches!(owner.acquire(Delivery::Latest), Err(Error::Full)));
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::OwnerEnded));
    assert!(owner.completion.is_none());
    assert_eq!(joined(&mut owner).end, Err(Error::Full));
}
#[test]
fn latest_handover_keeps_one_frame_and_reports_replacement() {
    let h = Harness::new();
    let mut owner = h.spawn();
    let mut c = owner.acquire(Delivery::Latest).unwrap();
    h.push(3);
    h.push(4);
    h.push(5);
    let mut s = owner.shared.lock();
    let until = deadline();
    while s.replaced < 2 {
        s = owner
            .shared
            .1
            .wait_timeout(
                s,
                until
                    .checked_duration_since(Instant::now())
                    .expect("replacement deadline"),
            )
            .unwrap()
            .0;
    }
    assert_eq!(
        s.slot
            .as_ref()
            .unwrap()
            .frame
            .as_ref()
            .unwrap()
            .timestamp_ns,
        5
    );
    drop(s);
    assert_eq!(take(&mut c), image(5));
    release(&c);
    let out = joined(&mut owner);
    assert_eq!(out.end, Ok(()));
    assert_eq!(out.replaced, 2);
}
#[test]
fn reader_timestamp_sequence_does_not_restart_on_consumer_switch() {
    let h = Harness::new();
    let mut owner = h.spawn();
    let mut old = owner.acquire(Delivery::Latest).unwrap();
    h.push(99);
    take(&mut old);
    release(&old);
    let mut new = owner.acquire(Delivery::FailOnReplace).unwrap();
    h.push(98);
    assert_eq!(
        new.next(deadline()),
        Err(Error::Capture(super::super::Error::Timestamp))
    );
    assert_eq!(
        joined(&mut owner).end,
        Err(Error::Capture(super::super::Error::Timestamp))
    );
}
#[test]
fn no_consumer_health_failure_retires_owner_and_stays_terminal() {
    let h = Harness::new();
    let mut owner = h.spawn();
    h.edit(|s| s.check_error = Some(super::super::Error::Native));
    h.called("close", 1);
    assert_eq!(
        owner.wait_prepared(deadline()),
        Err(Error::Capture(super::super::Error::Native))
    );
    assert!(matches!(
        owner.acquire(Delivery::Latest),
        Err(Error::Capture(super::super::Error::Native))
    ));
    assert_eq!(
        joined(&mut owner).end,
        Err(Error::Capture(super::super::Error::Native))
    );
}
#[test]
fn failed_pause_waits_for_sdk_drop_before_acknowledging_retirement() {
    let h = Harness::new();
    h.edit(|s| {
        s.pause_error = Some(super::super::Error::Native);
        s.close_gate = true;
    });
    let mut owner = h.spawn();
    let c = owner.acquire(Delivery::Latest).unwrap();
    h.called("next", 1);
    let _unblock = Unblock(h.clone());
    c.request_close();
    h.called("close", 1);
    assert_eq!(c.wait_retired(short()), None);
    assert!(!owner.shared.lock().ended);
    assert!(matches!(
        owner.acquire(Delivery::Latest),
        Err(Error::Capture(super::super::Error::Native))
    ));
    h.edit(|s| s.close_gate = false);
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::OwnerEnded));
    assert_eq!(
        joined(&mut owner).end,
        Err(Error::Capture(super::super::Error::Native))
    );
}
#[test]
fn stop_clears_frames_but_join_waits_for_exact_sdk_owner_drop() {
    let h = Harness::new();
    h.edit(|s| s.close_gate = true);
    let mut owner = h.spawn();
    let _unblock = Unblock(h.clone());
    let mut c = owner.acquire(Delivery::Latest).unwrap();
    h.called("next", 1);
    owner.stop_control().request();
    h.called("close", 1);
    assert!(!owner.finished());
    assert_eq!(c.next(short()), Err(Error::Stopped));
    assert_eq!(c.wait_retired(short()), None);
    let (tx, rx) = std::sync::mpsc::channel();
    let joiner = thread::spawn(move || {
        tx.send(owner.join()).unwrap();
    });
    assert!(rx.recv_timeout(Duration::from_millis(10)).is_err());
    h.edit(|s| s.close_gate = false);
    let out = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(out.actual_owner_thread_joined);
    assert_eq!(out.end, Ok(()));
    joiner.join().unwrap();
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::OwnerEnded));
}
#[test]
fn no_generation_reuse_or_cross_owner_release() {
    let h = Harness::new();
    let mut owner = h.spawn();
    owner.shared.lock().next = Some(u64::MAX);
    let c = owner.acquire(Delivery::Latest).unwrap();
    assert_eq!(c.id, u64::MAX);
    release(&c);
    assert!(matches!(
        owner.acquire(Delivery::Latest),
        Err(Error::Generation)
    ));
    let other_h = Harness::new();
    let mut other = other_h.spawn();
    let mut other_c = other.acquire(Delivery::Latest).unwrap();
    c.request_close();
    owner.stop_control().request();
    other_h.push(12);
    assert_eq!(take(&mut other_c).timestamp_ns, 12);
    release(&other_c);
    assert_eq!(joined(&mut other).end, Ok(()));
    assert_eq!(joined(&mut owner).end, Ok(()));
}
#[test]
fn start_failure_drops_exact_device_without_publishing_a_frame() {
    let h = Harness::new();
    h.edit(|s| s.start_error = Some(super::super::Error::Native));
    let mut owner = h.spawn();
    let mut c = owner.acquire(Delivery::Latest).unwrap();
    h.push(15);
    assert_eq!(
        c.next(deadline()),
        Err(Error::Capture(super::super::Error::Native))
    );
    assert_eq!(
        joined(&mut owner).end,
        Err(Error::Capture(super::super::Error::Native))
    );
    let s = h.0.0.lock().unwrap();
    assert!(s.dropped);
    assert!(!s.calls.contains(&"next"));
}
#[test]
fn panic_keeps_device_cleanup_and_thread_join_separate() {
    let h = Harness::new();
    h.edit(|s| s.panic_next = true);
    let mut owner = h.spawn();
    let mut c = owner.acquire(Delivery::Latest).unwrap();
    assert_eq!(c.next(deadline()), Err(Error::Thread));
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::OwnerEnded));
    assert!(owner.completion.is_none());
    assert_eq!(joined(&mut owner).end, Err(Error::Thread));
    assert!(h.0.0.lock().unwrap().dropped);
}
#[test]
fn startup_failure_has_no_prepared_selection_and_is_joined() {
    let mut owner = Owner::spawn(|| Err::<Fake, _>(super::super::Error::Native)).unwrap();
    assert_eq!(
        owner.wait_prepared(deadline()),
        Err(Error::Capture(super::super::Error::Native))
    );
    assert_eq!(
        joined(&mut owner).end,
        Err(Error::Capture(super::super::Error::Native))
    );
}

#[test]
fn stop_during_startup_still_cleans_one_claim_without_starting_a_consumer() {
    let h = Harness::new();
    h.edit(|s| s.next_gate = true);
    let context = h.clone();
    let mut owner = Owner::spawn(move || {
        let mut s = context.0.0.lock().unwrap();
        s.calls.push("factory-wait");
        context.0.1.notify_all();
        while s.next_gate {
            s = context.0.1.wait(s).unwrap();
        }
        drop(s);
        Ok(Fake::new(context))
    })
    .unwrap();
    let _unblock = Unblock(h.clone());
    h.called("factory-wait", 1);
    assert!(matches!(
        owner.acquire(Delivery::Latest),
        Err(Error::Preparing)
    ));
    assert_eq!(owner.wait_prepared(short()), Ok(None));
    owner.request_close();
    h.edit(|s| s.next_gate = false);
    assert_eq!(joined(&mut owner).end, Ok(()));
    let s = h.0.0.lock().unwrap();
    assert_eq!(s.calls.iter().filter(|n| **n == "claim").count(), 1);
    assert!(!s.calls.contains(&"start"));
    assert!(s.dropped);
}

#[test]
fn owner_drop_joins_even_when_consumer_and_stop_control_outlive_it() {
    let h = Harness::new();
    h.edit(|s| s.close_gate = true);
    let owner = h.spawn();
    let _unblock = Unblock(h.clone());
    let c = owner.acquire(Delivery::Latest).unwrap();
    let stop = owner.stop_control();
    h.called("next", 1);
    let (tx, rx) = std::sync::mpsc::channel();
    let dropper = thread::spawn(move || {
        drop(owner);
        tx.send(()).unwrap();
    });
    h.called("close", 1);
    assert_eq!(c.wait_retired(short()), None);
    assert!(rx.recv_timeout(Duration::from_millis(10)).is_err());
    stop.request();
    h.edit(|s| s.close_gate = false);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    dropper.join().unwrap();
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::OwnerEnded));
    stop.request();
    assert!(h.0.0.lock().unwrap().dropped);
}

#[test]
fn preview_paces_acquisition_before_copy_and_keeps_source_timestamps() {
    let h = Harness::new();
    let mut owner = h.spawn();
    let mut c = owner.acquire(Delivery::Preview).unwrap();
    for ns in [17, 1000000007, 2000000019] {
        h.push(ns);
        assert_eq!(take(&mut c).timestamp_ns, ns);
    }
    release(&c);
    assert_eq!(joined(&mut owner).end, Ok(()));
    let s = h.0.0.lock().unwrap();
    assert_eq!(s.preview_attempts.len(), 3);
    for pair in s.preview_attempts.windows(2) {
        assert!(pair[1].duration_since(pair[0]) >= Duration::from_millis(200));
    }
}
#[test]
fn preview_consumer_restart_does_not_bypass_grant_pacing_or_reclaim_sdk() {
    let h = Harness::new();
    let mut owner = h.spawn();
    for ns in [11, 22, 33] {
        let mut c = owner.acquire(Delivery::Preview).unwrap();
        h.push(ns);
        assert_eq!(take(&mut c).timestamp_ns, ns);
        release(&c);
    }
    assert_eq!(joined(&mut owner).end, Ok(()));
    let s = h.0.0.lock().unwrap();
    assert_eq!(s.calls.iter().filter(|n| **n == "claim").count(), 1);
    assert_eq!(s.preview_attempts.len(), 3);
    for pair in s.preview_attempts.windows(2) {
        assert!(pair[1].duration_since(pair[0]) >= Duration::from_millis(200));
    }
}
#[test]
fn preview_release_during_pacing_prevents_another_sdk_acquisition() {
    let h = Harness::new();
    let mut owner = h.spawn();
    let mut c = owner.acquire(Delivery::Preview).unwrap();
    h.push(77);
    take(&mut c);
    c.request_close();
    h.push(88);
    assert_eq!(c.wait_retired(deadline()), Some(Retirement::Paused));
    assert!(!owner.finished());
    assert_eq!(joined(&mut owner).end, Ok(()));
    assert_eq!(h.0.0.lock().unwrap().preview_attempts.len(), 1);
}
