//! A single ordered consumer. No polling timer, presentation cadence, extra
//! frame queue or clock conversion. A consumer is born/dropped on this thread.
use crate::ios_screen::{
    Error, Result, Wake,
    frames::ordered::{Frame, Port},
};
use std::{
    sync::{Arc, mpsc::Receiver},
    thread::JoinHandle,
};

pub(in crate::ios_screen) trait Consumer {
    fn frame(&mut self, frame: &Frame) -> Result<()>;
    /// A failed input may flush a partial prefix, never declare a full original.
    fn finish(&mut self, input: Result<()>) -> Result<()>;
}
pub(super) struct Worker {
    port: Arc<Port>,
    thread: Option<JoinHandle<Result<()>>>,
    joined: Option<Result<()>>,
}
impl Worker {
    pub(super) fn spawn<C: Consumer + 'static>(
        port: Arc<Port>,
        wake: Wake,
        create: impl FnOnce() -> Result<C> + Send + 'static,
    ) -> Result<Self> {
        let receive = port.attach_reader()?;
        let input = port.clone();
        let thread = std::thread::Builder::new()
            .name("iOS-Screen-Original".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(&input, receive, &wake, create)
                }))
                .unwrap_or(Err(Error::Thread));
                if let Err(error) = result {
                    input.abort(error);
                }
                // On construction/panic/consumer failure no unconsumed owned
                // frame may strand SDK retirement. Failure remains explicit.
                while let Some(frame) = input.take() {
                    drop(frame);
                }
                wake();
                result
            })
            .map_err(|_| {
                port.abort(Error::Thread);
                while let Some(frame) = port.take() {
                    drop(frame);
                }
                Error::Thread
            })?;
        Ok(Self {
            port,
            thread: Some(thread),
            joined: None,
        })
    }
    /// Main never joins a running consumer. Even after is_finished, publish
    /// only the result returned by the actual join; repeated reads are stable.
    pub(super) fn poll_join(&mut self) -> Option<Result<()>> {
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
fn run<C: Consumer>(
    port: &Arc<Port>,
    receive: Receiver<()>,
    wake: &Wake,
    create: impl FnOnce() -> Result<C>,
) -> Result<()> {
    let mut consumer = create()?;
    // Declared after the consumer: on unwind, close input and wake Main BEFORE
    // its possibly slow destructor. Ordinary return disarms this panic guard.
    struct Unwind<'a> {
        port: &'a Port,
        wake: &'a Wake,
        armed: bool,
    }
    impl Drop for Unwind<'_> {
        fn drop(&mut self) {
            if self.armed {
                self.port.abort(Error::Thread);
                (self.wake)();
            }
        }
    }
    let mut unwind = Unwind {
        port,
        wake,
        armed: true,
    };
    let mut fault = None;
    loop {
        while let Some(frame) = port.take() {
            if fault.is_none()
                && let Err(error) = consumer.frame(&frame)
            {
                fault = Some(error);
                port.abort(error);
                wake();
            }
            // The borrowed frame cannot be retained by the consumer interface.
            drop(frame);
        }
        match port.completion() {
            Ok(false) => {
                if receive.recv().is_err() {
                    port.abort(Error::Thread);
                    fault.get_or_insert(Error::Thread);
                }
            }
            result => {
                if let Err(error) = result {
                    fault.get_or_insert(error);
                }
                let input = fault.map_or(Ok(()), Err);
                let finished = consumer.finish(input);
                if let Err(error) = finished {
                    port.abort(error);
                    wake();
                }
                unwind.armed = false;
                return input.and(finished);
            }
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.port.abort(Error::State);
            if self.poll_join().is_none() {
                // Exceptional loss of the Main owner: retain the bounded
                // handle instead of blocking Main or publishing a fake join.
                std::mem::forget(self.thread.take().unwrap());
            }
        }
    }
}
