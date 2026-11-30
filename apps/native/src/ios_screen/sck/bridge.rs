//! Main-owned bridge from the existing joint recorder owner to SCK's separate
//! callback/stop/remove/fence lifecycle. It never invents a start or stop ack.
use crate::ios_screen::{Backend, Callbacks, Error, Permit, Phase, Result, frames::ordered::Port};
use std::sync::Arc;
pub(in crate::ios_screen) trait Source {
    fn phase(&self) -> Phase;
    fn request_close(&self);
}
type Open<C> = Box<dyn FnOnce(&Permit, &Permit, Arc<Port>) -> Result<C>>;
pub(in crate::ios_screen) struct Bridge<C: Source> {
    port: Arc<Port>,
    open: Option<Open<C>>,
    source: Option<C>,
    callbacks: Option<Callbacks>,
    stopping: Option<Callbacks>,
    started: bool,
    ended: bool,
}
impl<C: Source> Bridge<C> {
    fn new(
        port: Arc<Port>,
        open: impl FnOnce(&Permit, &Permit, Arc<Port>) -> Result<C> + 'static,
    ) -> Self {
        Self {
            port,
            open: Some(Box::new(open)),
            source: None,
            callbacks: None,
            stopping: None,
            started: false,
            ended: false,
        }
    }
    fn advance(&mut self) {
        let Some(callbacks) = self.callbacks.clone() else {
            return;
        };
        callbacks.0.check();
        if let Some(source) = &self.source {
            let closing = callbacks.0.lock().closing;
            if closing {
                source.request_close();
            }
            let phase = source.phase();
            if !self.started {
                let start = match phase {
                    Phase::Running => Some(Ok(())),
                    Phase::Retained(error) => Some(Err(error)),
                    Phase::Ended(result) => Some(result.and(Err(Error::Interrupted))),
                    _ => None,
                };
                if let Some(result) = start {
                    self.started = true;
                    callbacks.started(result);
                }
            }
            match phase {
                Phase::Closing => callbacks.0.close(None),
                Phase::Retained(error) => {
                    callbacks.0.close(Some(error));
                    if let Some(stop) = self.stopping.take() {
                        stop.stopped(Err(error));
                    }
                }
                Phase::Ended(result) => {
                    callbacks.0.close(result.err());
                    // Actual source destruction precedes a successful stop ack.
                    self.source.take();
                    self.ended = true;
                }
                _ => {}
            }
        }
        if self.ended {
            if let Some(stop) = self.stopping.take() {
                stop.stopped(Ok(()));
            }
        }
    }
}
impl<C: Source> Backend for Bridge<C> {
    fn start(&mut self, _: Callbacks) -> Result<()> {
        Err(Error::State)
    }
    fn ordered_port(&self) -> Option<Arc<Port>> {
        Some(self.port.clone())
    }
    fn start_ordered(
        &mut self,
        callbacks: Callbacks,
        port: &Arc<Port>,
        sdk: &Permit,
        media: Option<&Permit>,
    ) -> Result<()> {
        if !Arc::ptr_eq(port, &self.port) || !port.is_bound() {
            return Err(Error::State);
        }
        let media = media.ok_or(Error::State)?;
        crate::ios_screen::process::check_sdk(sdk)?;
        crate::ios_screen::process::check_media(media)?;
        let open = self.open.take().ok_or(Error::State)?;
        self.source = Some(open(media, sdk, port.clone())?);
        self.callbacks = Some(callbacks);
        self.advance();
        Ok(())
    }
    fn pump(&mut self) -> Result<()> {
        self.advance();
        Ok(())
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn owns_ordered_drain(&self) -> bool {
        true
    }
    fn stop(&mut self, callbacks: Callbacks) {
        self.stopping = Some(callbacks);
        if let Some(source) = &self.source {
            source.request_close();
        }
        self.advance();
    }
}
#[cfg(target_os = "ios")]
impl Source for super::native::Capture {
    fn phase(&self) -> Phase {
        self.phase()
    }
    fn request_close(&self) {
        self.request_close();
    }
}
#[cfg(target_os = "ios")]
impl Bridge<super::native::Capture> {
    pub(in crate::ios_screen) fn for_take(
        media: &Permit,
        scope: crate::ios_screen::original::scope::Scope,
        prepared: localtake_native_core::PreparedTake,
        plan: crate::ios_screen::frames::Plan,
        storage: crate::ios_screen::frames::bgra::Storage,
    ) -> Result<Self> {
        crate::ios_screen::process::check_media(media)?;
        let port = Port::for_take(plan, storage, &scope, &prepared)?;
        Ok(Self::new(port, move |media, sdk, port| {
            super::native::Capture::present_existing(&scope, &prepared, media, sdk, port)
        }))
    }
}
#[cfg(test)]
mod tests;
