use super::*;

pub(super) struct Pending<B: crate::ios_screen::Backend> {
    take: Option<Take<B>>,
    main: Option<Main<B>>,
    ready: Option<Ready>,
    scope: OriginalScope,
    cancel: Arc<AtomicBool>,
    reply: Option<oneshot::Sender<Result<Recorder>>>,
    wake: crate::ios_screen::Wake,
    open: Option<Open<B>>,
    close: Cell<bool>,
    error: Error,
}
impl<B: crate::ios_screen::Backend> Pending<B> {
    pub(super) fn new(
        take: Take<B>,
        ready: Ready,
        scope: OriginalScope,
        cancel: Arc<AtomicBool>,
        reply: oneshot::Sender<Result<Recorder>>,
        wake: crate::ios_screen::Wake,
        open: Open<B>,
    ) -> Self {
        Self {
            take: Some(take),
            main: None,
            ready: Some(ready),
            scope,
            cancel,
            reply: Some(reply),
            wake,
            open: Some(open),
            close: Cell::new(false),
            error: Error::State,
        }
    }
}
impl<B: crate::ios_screen::Backend + 'static> MainOwner for Pending<B> {
    fn request_close(&self) {
        self.close.set(true);
        self.scope.request_close();
        if let Some(main) = &self.main {
            main.request_close();
        }
    }
    fn poll(&mut self) -> Phase {
        if self.cancel.load(Ordering::Acquire) || self.reply.as_ref().is_some_and(|r| r.is_closed())
        {
            self.request_close();
        }
        if let Some(main) = &mut self.main {
            return main.poll();
        }
        if !self.close.get()
            && let Err(error) = self.scope.preparation_current()
        {
            self.error = error;
            self.request_close();
        }
        if !self.close.get() {
            match self.ready.as_mut().unwrap().try_recv() {
                Ok(Ok(())) => {
                    self.ready.take();
                    let take = self.take.take().unwrap();
                    match take.connect_main(
                        self.scope.clone(),
                        self.wake.clone(),
                        self.open.take().unwrap(),
                    ) {
                        Ok((main, recorder)) => {
                            self.main = Some(main);
                            // Failure returns/drops Recorder, which revokes admission.
                            let _ = self.reply.take().unwrap().send(Ok(recorder));
                            return self.main.as_mut().unwrap().poll();
                        }
                        Err((error, take)) => {
                            self.take = Some(take);
                            self.error = error;
                            self.request_close();
                        }
                    }
                }
                Ok(Err(_)) | Err(oneshot::error::TryRecvError::Closed) => {
                    self.error = Error::Platform;
                    self.request_close();
                }
                Err(oneshot::error::TryRecvError::Empty) => return Phase::Starting,
            }
        }
        self.ready.take();
        self.open.take();
        let take = self.take.as_mut().unwrap();
        let _ = take.request_close(None);
        if let Some(report) = take.poll() {
            let result = report.as_ref().map(|_| ()).map_err(|_| Error::Platform);
            if let Some(reply) = self.reply.take() {
                let _ = reply.send(Err(self.error));
            }
            return Phase::Ended(result);
        }
        Phase::Closing
    }
}
