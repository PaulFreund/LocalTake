//! A non-Send capability confined to one admitted synchronous SDK callback.
//! Original metadata/pixels are read lazily after claiming the one-copy budget.
use super::frames::{Meta, Pool, ordered::Port, pixels::Pixel};
use super::{Callbacks, Error, Result, Shared, original::CopyState};
use std::{marker::PhantomData, rc::Rc, sync::Arc};

pub(super) struct Video<'callback> {
    shared: &'callback Shared,
    _callback_only: PhantomData<Rc<()>>,
}
impl Callbacks {
    /// The higher-ranked closure cannot keep the capability beyond this call.
    /// The existing gate runs before construction or any SDK pointer access.
    pub(super) fn borrowed(
        &self,
        kind: isize,
        failed: bool,
        video: impl for<'callback> FnOnce(Video<'callback>) -> Result<()>,
    ) -> bool {
        self.sample(kind, failed, || {
            video(Video {
                shared: &self.0,
                _callback_only: PhantomData,
            })
        })
    }

    // Preserve the older injected SDK tests without exposing their unscoped
    // helper in production. Native media can copy only with a Video capability.
    #[cfg(test)]
    pub(super) fn copy_ordered<P: Pixel>(&self, meta: Meta, pixel: &P) -> Result<()> {
        let video = Video {
            shared: &self.0,
            _callback_only: PhantomData,
        };
        let port = video.begin_original()?;
        video.publish_original(port, meta, pixel)
    }
}
impl Video<'_> {
    /// Live remains lossy: normal close may suppress an already admitted copy.
    /// An original owner cannot accidentally publish through this latest pool.
    pub(super) fn copy_live<P: Pixel>(
        &self,
        pool: &Arc<Pool>,
        read: impl FnOnce() -> Result<(Meta, P)>,
    ) -> Result<bool> {
        if self.shared.ordered.is_some() {
            return Err(Error::State);
        }
        if !self.shared.active() {
            return Ok(false);
        }
        let (meta, pixel) = read()?;
        pool.submit(meta, &pixel, || self.shared.active())
    }

    /// A normal stop closes new admission, not the lifetime of this callback.
    /// No active/latest check is allowed here. Consent is checked before native
    /// reads and again by the port after actual pixel unlock before publication.
    pub(super) fn copy_original<P: Pixel>(
        &self,
        read: impl FnOnce() -> Result<(Meta, P)>,
    ) -> Result<()> {
        let port = self.begin_original()?;
        let (meta, pixel) = match self.shared.consent.check().and_then(|_| read()) {
            Ok(value) => value,
            Err(error) => {
                self.shared.close(Some(error));
                return Err(error);
            }
        };
        self.publish_original(port, meta, &pixel)
    }
    fn begin_original(&self) -> Result<&Arc<Port>> {
        let port = self.shared.ordered.as_ref().ok_or(Error::State)?;
        let mut life = self.shared.lock();
        if life.inflight != 1 {
            return Err(Error::State);
        }
        if life.original_copy != CopyState::Empty {
            drop(life);
            self.shared.close(Some(Error::Loss));
            return Err(Error::Loss);
        }
        life.original_copy = CopyState::Started;
        Ok(port)
    }
    fn publish_original<P: Pixel>(&self, port: &Arc<Port>, meta: Meta, pixel: &P) -> Result<()> {
        match port.submit_checked(meta, pixel, || self.shared.consent.check()) {
            Ok(true) => {
                self.shared.lock().original_copy = CopyState::Done;
                Ok(())
            }
            result => {
                let error = match result {
                    Err(error) => error,
                    _ => port.failure().unwrap_or(Error::Loss),
                };
                self.shared.close(Some(error));
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests;
