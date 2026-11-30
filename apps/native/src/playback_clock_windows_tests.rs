use super::*;
use ::windows::{
    Win32::Media::Audio::IAudioClock_Impl,
    core::{Error, implement},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
struct State {
    thread: std::thread::ThreadId,
    mode: u8,
    frequency_calls: AtomicUsize,
    position_calls: AtomicUsize,
    qpc_frequency: u64,
}
#[implement(IAudioClock)]
struct Fake(Arc<State>);
impl IAudioClock_Impl for Fake_Impl {
    fn GetFrequency(&self) -> ::windows::core::Result<u64> {
        self.0.frequency_calls.fetch_add(1, Ordering::SeqCst);
        Ok(384_000)
    }
    fn GetCharacteristics(&self) -> ::windows::core::Result<u32> {
        Ok(0)
    }
    fn GetPosition(&self, ticks: *mut u64, qpc: *mut u64) -> ::windows::core::Result<()> {
        assert_eq!(std::thread::current().id(), self.0.thread);
        self.0.position_calls.fetch_add(1, Ordering::SeqCst);
        let mut current = 0;
        unsafe { QueryPerformanceCounter(&mut current) }?;
        let stamp =
            (u128::from(current as u64) * 10_000_000 / u128::from(self.0.qpc_frequency)) as u64;
        unsafe {
            *ticks = 384_001;
            *qpc = stamp - 100_000;
        }
        match self.0.mode {
            0 => Ok(()),
            1 => Err(Error::from_hresult(HRESULT(1))),
            _ => Err(Error::from_hresult(HRESULT(0x80004005u32 as i32))),
        }
    }
}
#[test]
fn actual_com_device_clock_preserves_status_owner_and_original_qpc_age() {
    let mut frequency = 0;
    unsafe { QueryPerformanceFrequency(&mut frequency) }.unwrap();
    for mode in 0..3 {
        let state = Arc::new(State {
            thread: std::thread::current().id(),
            mode,
            frequency_calls: AtomicUsize::new(0),
            position_calls: AtomicUsize::new(0),
            qpc_frequency: frequency as u64,
        });
        let clock = Clock::from_clock(Fake(state.clone()).into()).unwrap();
        let position = clock.read();
        assert_eq!(position.is_some(), mode == 0);
        assert_eq!(state.frequency_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            state.position_calls.load(Ordering::SeqCst),
            1,
            "no retry loop for S_FALSE/error"
        );
        if let Some(p) = position {
            assert_eq!(p.frame(), Some((48_000, 0.125)));
            assert!(
                p.observed.elapsed() >= Duration::from_millis(9),
                "a cached QPC stamp must not be refreshed to call completion"
            );
            assert!(clock.read().is_some());
            assert_eq!(state.frequency_calls.load(Ordering::SeqCst), 1);
        }
    }
}
#[test]
fn qpc_correlation_rejects_future_stale_slow_and_overflowing_measurements() {
    let before = Instant::now();
    let after = before + Duration::from_millis(1);
    let p = correlated(
        44_100, 44_100, 950_000, 1_000_000, 10_000_000, before, after,
    )
    .unwrap();
    assert_eq!(p.observed, before - Duration::from_millis(4));
    assert_eq!(p.uncertainty, Duration::from_millis(1));
    assert!(correlated(1, 1, 1_000_001, 1_000_000, 10_000_000, before, after).is_none());
    assert!(correlated(1, 1, 1, 2_000_000, 10_000_000, before, after).is_none());
    assert!(
        correlated(
            1,
            1,
            950_000,
            1_000_000,
            10_000_000,
            before,
            before + Duration::from_millis(11)
        )
        .is_none()
    );
    assert!(correlated(1, 1, 1, u64::MAX, 1, before, after).is_none());
    assert!(correlated(1, 0, 950_000, 1_000_000, 10_000_000, before, after).is_none());
    assert!(correlated(1, 1, 1, 1, 0, before, after).is_none());
    assert!(correlated(1, 1, 1, 1, 1, after, before).is_none());
}
