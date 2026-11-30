//! Consent checks wrap the existing SDK registration; retirement always runs.
use super::*;
use crate::video_source::admission::Admission as Consent;

pub(super) struct Registration<B> {
    inner: B,
    consent: Option<Consent>,
}
impl<B: super::Registration> Registration<B> {
    pub(super) fn new(inner: B, consent: Option<Consent>) -> Self {
        Self { inner, consent }
    }
    fn check_consent(&self) -> Result<()> {
        self.consent
            .as_ref()
            .map_or(Ok(()), |a| a.check().map_err(|_| Error::Changed))
    }
}
impl<B: super::Registration> super::Registration for Registration<B> {
    fn prepare(&mut self, id: &str, layout: Layout, callback: Callback) -> Result<()> {
        self.check_consent()?;
        let consent = self.consent.clone();
        let callback = callback.with_admission(Arc::new(move || {
            consent
                .as_ref()
                .map_or(Ok(()), |a| a.check().map_err(|_| Error::Changed))
        }));
        self.inner.prepare(id, layout, callback)?;
        self.check_consent()
    }
    fn check(&mut self) -> Result<()> {
        self.check_consent()?;
        self.inner.check()?;
        self.check_consent()
    }
    fn start(&mut self) -> Result<()> {
        self.check_consent()?;
        self.inner.start()?;
        self.check_consent()
    }
    fn stop(&mut self) -> Result<()> {
        self.inner.stop()
    }
    fn detach_and_drain(&mut self) -> Result<()> {
        self.inner.detach_and_drain()
    }
}

#[cfg(test)]
#[path = "scoped/tests.rs"]
mod tests;
