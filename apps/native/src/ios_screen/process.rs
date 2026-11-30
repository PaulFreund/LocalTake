//! One process-wide pair of gates, independent of room/consent generations.
//! SDK retirement releases the raw gate; joint media ownership lasts to join.
use super::{Error, Permit, Result};
use std::sync::{Arc, OnceLock, atomic::AtomicBool};

struct Gates {
    sdk: Arc<AtomicBool>,
    media: Arc<AtomicBool>,
}
fn gates() -> &'static Gates {
    static GATES: OnceLock<Gates> = OnceLock::new();
    GATES.get_or_init(|| Gates {
        sdk: Arc::new(AtomicBool::new(false)),
        media: Arc::new(AtomicBool::new(false)),
    })
}
pub(super) fn sdk() -> Arc<AtomicBool> {
    gates().sdk.clone()
}
pub(super) fn media() -> Arc<AtomicBool> {
    gates().media.clone()
}
/// Raw native openers require the higher owner's borrowed permit. A raw SDK
/// permit or a fresh room-local AtomicBool cannot authorize another capture.
/// The higher owner must keep this permit through SDK completion AND join.
pub(super) fn check_media(permit: &Permit) -> Result<()> {
    if Arc::ptr_eq(&permit.0, &gates().media) {
        Ok(())
    } else {
        Err(Error::State)
    }
}
pub(super) fn check_sdk(permit: &Permit) -> Result<()> {
    if Arc::ptr_eq(&permit.0, &gates().sdk) {
        Ok(())
    } else {
        Err(Error::State)
    }
}

#[cfg(test)]
pub(super) mod fixture;
