//! Main-queue registration: one weak main-only owner, never a Send native handle.
use super::*;
use objc2::{MainThreadMarker, rc::autoreleasepool};
use std::rc::{Rc, Weak};

#[derive(Default)]
struct Registry {
    generation: u64,
    owner: Option<Weak<Owner<session::Native>>>,
}
thread_local! { static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default()); }
enum Use {
    Record,
    Duplex,
    Playback,
}

pub(crate) fn install(
    uid: String,
    lifecycle: Lifecycle,
) -> session::Result<(Rc<Owner<session::Native>>, Client)> {
    install_with(uid, lifecycle, Use::Record)
}
pub(crate) fn install_duplex(
    uid: String,
    lifecycle: Lifecycle,
) -> session::Result<(Rc<Owner<session::Native>>, Client)> {
    install_with(uid, lifecycle, Use::Duplex)
}
/// Private candidate for an explicitly granted receive-only room. Construction
/// performs no session activation and cannot supply an input Source.
pub(crate) fn install_playback(
    lifecycle: Lifecycle,
) -> session::Result<(Rc<Owner<session::Native>>, Client)> {
    install_with(String::new(), lifecycle, Use::Playback)
}
fn install_with(
    uid: String,
    lifecycle: Lifecycle,
    usage: Use,
) -> session::Result<(Rc<Owner<session::Native>>, Client)> {
    let _main = MainThreadMarker::new().ok_or(session::Error::Platform("Hauptthread"))?;
    let generation = REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        if registry.owner.as_ref().and_then(Weak::upgrade).is_some() {
            return Err(session::Error::Busy);
        }
        registry.generation = registry
            .generation
            .checked_add(1)
            .ok_or(session::Error::Busy)?;
        Ok(registry.generation)
    })?;
    let dispatch: Dispatch = Arc::new(move |wake| {
        dispatch2::DispatchQueue::main().exec_async(move || {
            autoreleasepool(|_| {
                let Some(_main) = MainThreadMarker::new() else {
                    wake.fail();
                    return;
                };
                let owner = REGISTRY.with(|registry| {
                    let registry = registry.borrow();
                    (registry.generation == generation)
                        .then(|| registry.owner.as_ref().and_then(Weak::upgrade))
                        .flatten()
                });
                if let Some(owner) = owner {
                    let _ = wake.deliver(&owner);
                } else {
                    wake.fail();
                }
            })
        });
        Ok(())
    });
    let sources = match usage {
        Use::Duplex => sources::native_duplex(uid, lifecycle.clone())?,
        Use::Record => sources::native(uid, lifecycle.clone())?,
        Use::Playback => sources::native_playback(lifecycle.clone())?,
    };
    let (owner, client) = Owner::new(
        sources,
        lifecycle,
        dispatch,
        Arc::new(audio_source::run_ios),
    )?;
    let owner = Rc::new(owner);
    REGISTRY.with(|registry| registry.borrow_mut().owner = Some(Rc::downgrade(&owner)));
    Ok((owner, client))
}
