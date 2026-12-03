use super::*;
use ::windows::{
    Win32::Media::Audio::{AUDCLNT_SHAREMODE, IAudioClient_Impl},
    core::{GUID, HRESULT, implement},
};
use std::sync::atomic::{AtomicUsize, Ordering};
struct State {
    thread: std::thread::ThreadId,
    mode: u8,
    calls: AtomicUsize,
}
#[implement(IAudioClient)]
struct Fake(Arc<State>);
fn unused<T>() -> ::windows::core::Result<T> {
    Err(::windows::core::Error::from_hresult(HRESULT(
        0x80004001u32 as i32,
    )))
}
impl IAudioClient_Impl for Fake_Impl {
    fn GetCurrentPadding(&self) -> ::windows::core::Result<u32> {
        assert_eq!(std::thread::current().id(), self.0.thread);
        self.0.calls.fetch_add(1, Ordering::SeqCst);
        match self.0.mode {
            0 => Ok(2),
            1 => Ok(4),
            _ => unused(),
        }
    }
    fn Initialize(
        &self,
        _: AUDCLNT_SHAREMODE,
        _: u32,
        _: i64,
        _: i64,
        _: *const WAVEFORMATEX,
        _: *const GUID,
    ) -> ::windows::core::Result<()> {
        unused()
    }
    fn GetBufferSize(&self) -> ::windows::core::Result<u32> {
        unused()
    }
    fn GetStreamLatency(&self) -> ::windows::core::Result<i64> {
        unused()
    }
    fn IsFormatSupported(
        &self,
        _: AUDCLNT_SHAREMODE,
        _: *const WAVEFORMATEX,
        _: *mut *mut WAVEFORMATEX,
    ) -> HRESULT {
        HRESULT(0x80004001u32 as i32)
    }
    fn GetMixFormat(&self) -> ::windows::core::Result<*mut WAVEFORMATEX> {
        unused()
    }
    fn GetDevicePeriod(&self, _: *mut i64, _: *mut i64) -> ::windows::core::Result<()> {
        unused()
    }
    fn Start(&self) -> ::windows::core::Result<()> {
        unused()
    }
    fn Stop(&self) -> ::windows::core::Result<()> {
        unused()
    }
    fn Reset(&self) -> ::windows::core::Result<()> {
        unused()
    }
    fn SetEventHandle(&self, _: HANDLE) -> ::windows::core::Result<()> {
        unused()
    }
    fn GetService(
        &self,
        _: *const GUID,
        _: *mut *mut core::ffi::c_void,
    ) -> ::windows::core::Result<()> {
        unused()
    }
}
#[test]
fn actual_com_padding_is_bracketed_in_client_frames_on_the_owner_thread() {
    for mode in 0..3 {
        let state = Arc::new(State {
            thread: std::thread::current().id(),
            mode,
            calls: AtomicUsize::new(0),
        });
        let client: IAudioClient = Fake(state.clone()).into();
        let before = Instant::now();
        let result = space(&client, 3, 3, 300);
        let after = Instant::now();
        assert_eq!(state.calls.load(Ordering::SeqCst), 1);
        assert_eq!(result.is_ok(), mode == 0);
        if let Ok((available, position)) = result {
            assert_eq!(available, 1);
            assert_eq!(position.submitted, 300);
            assert_eq!(position.queued, 2);
            assert!(position.observed >= before && position.observed <= after);
            assert!(position.uncertainty <= after.duration_since(before));
        }
    }
}
#[test]
fn live_output_is_only_topped_up_to_its_fill_target() {
    let state = Arc::new(State {
        thread: std::thread::current().id(),
        mode: 0,
        calls: AtomicUsize::new(0),
    });
    let client: IAudioClient = Fake(state).into();
    // Padding 2 of a 4800-frame (100 ms) buffer: only up to the target.
    assert_eq!(space(&client, 4800, 1440, 0).unwrap().0, 1438);
    assert_eq!(space(&client, 4800, 2, 0).unwrap().0, 0);
    assert_eq!(space(&client, 4800, 1, 0).unwrap().0, 0);
    // The device period is unknown here: the 30 ms floor applies.
    assert_eq!(fill_target(&client, 4800), RATE * TARGET_MS / 1000);
    assert_eq!(fill_target(&client, 960), 960);
}
