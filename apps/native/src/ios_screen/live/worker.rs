//! Codec objects are constructed and destroyed on this owner. A close request
//! revokes input/output immediately; completion still waits for the real join.
use super::{Driver, Factory, Output, period};
use crate::{
    ios_screen::{
        Error, Result,
        frames::{Frames, Stop},
    },
    video_encoder::{self, Settings},
};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread::JoinHandle,
    time::Instant,
};
pub(crate) struct Worker {
    stop: Stop,
    signal: Arc<(Mutex<bool>, Condvar)>,
    thread: Option<JoinHandle<Result<()>>>,
    joined: Option<Result<()>>,
}
impl Worker {
    pub(super) fn spawn<F: Factory + Send + 'static>(
        frames: Frames,
        settings: Settings,
        factory: F,
        sink: impl FnMut(Output<'_>) -> video_encoder::Result<()> + Send + 'static,
    ) -> Result<Self> {
        Self::spawn_at(frames, settings, factory, Instant::now(), || false, sink)
    }
    pub(in crate::ios_screen) fn spawn_at<F: Factory + Send + 'static>(
        frames: Frames,
        settings: Settings,
        factory: F,
        origin: Instant,
        mut take_keyframe_request: impl FnMut() -> bool + Send + 'static,
        mut sink: impl FnMut(Output<'_>) -> video_encoder::Result<()> + Send + 'static,
    ) -> Result<Self> {
        let wait = match period(settings) {
            Ok(wait) => wait,
            Err(error) => {
                frames.close();
                return Err(error);
            }
        };
        let stop = frames.stopper();
        let signal = Arc::new((Mutex::new(false), Condvar::new()));
        let owner = signal.clone();
        struct Retire(Stop);
        impl Drop for Retire {
            fn drop(&mut self) {
                self.0.close();
            }
        }
        let retire = Retire(stop.clone());
        let thread = std::thread::Builder::new()
            .name("iOS-Screen-Live".into())
            .spawn(move || {
                let _retire = retire;
                let mut driver = Driver::new(frames, settings, factory, origin)?;
                loop {
                    if *owner.0.lock().unwrap() {
                        return Ok(());
                    }
                    driver.tick_with_recovery(
                        Instant::now(),
                        &mut take_keyframe_request,
                        &mut |output| {
                            // Priming/encoding may block in the SDK. Recheck
                            // delivery age before external output.
                            if Instant::now()
                                .checked_duration_since(output.source.received)
                                .is_none_or(|age| age > super::MAX_AGE)
                            {
                                return Err(video_encoder::Error::Timing);
                            }
                            sink(output)
                        },
                    )?;
                    let guard = owner.0.lock().unwrap();
                    let (closed, _) = owner
                        .1
                        .wait_timeout_while(guard, wait, |closed| !*closed)
                        .unwrap();
                    if *closed {
                        return Ok(());
                    }
                }
            })
            .map_err(|_| {
                stop.close();
                Error::Thread
            })?;
        Ok(Self {
            stop,
            signal,
            thread: Some(thread),
            joined: None,
        })
    }
    #[cfg(target_os = "ios")]
    pub(crate) fn spawn_native(
        frames: Frames,
        settings: Settings,
        sink: impl FnMut(Output<'_>) -> video_encoder::Result<()> + Send + 'static,
    ) -> Result<Self> {
        Self::spawn(frames, settings, super::Native, sink)
    }
    pub(crate) fn request_close(&self) {
        self.stop.close();
        *self.signal.0.lock().unwrap() = true;
        self.signal.1.notify_all();
    }
    pub(crate) fn close(&mut self) -> Result<()> {
        self.request_close();
        if let Some(thread) = self.thread.take() {
            self.joined = Some(thread.join().unwrap_or(Err(Error::Thread)));
        }
        self.joined.unwrap_or(Ok(()))
    }
    /// Main may harvest a finished owner without blocking its SDK event loop.
    /// is_finished alone is never published as retirement; actual join follows.
    pub(crate) fn poll_join(&mut self) -> Option<Result<()>> {
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            self.joined = Some(
                self.thread
                    .take()
                    .unwrap()
                    .join()
                    .unwrap_or(Err(Error::Thread)),
            );
        }
        self.joined
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.close();
    }
}
