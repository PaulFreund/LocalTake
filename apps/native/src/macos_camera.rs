//! An explicit Mac camera choice belongs to one inventory and one room.
//! Selecting/binding only constructs Rust factories; no camera opens here.
use super::{
    media_recorder::{Spec, quality_settings},
    video_source,
};
use localtake_native_core::Lifecycle;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) struct Routes {
    pub original: video_source::Factory,
    pub live: video_source::LiveFactory,
}
pub(crate) type Builder = Arc<dyn Fn(String, Admission) -> Routes + Send + Sync>;
pub(crate) use crate::video_source::admission::Admission;

// No Debug/Serialize: exact IDs and the authority stay in process memory.
pub(crate) struct Camera {
    id: String,
    admission: Admission,
    builder: Builder,
    used: bool,
}
impl Camera {
    pub(crate) fn new(
        id: String,
        lifecycle: Lifecycle,
        catalog: Arc<AtomicBool>,
        owner: Arc<AtomicBool>,
        builder: Builder,
    ) -> video_source::Result<Self> {
        if !video_source::macos::valid_id(&id) {
            return Err(video_source::Error::Input);
        }
        let admission = Admission::new(lifecycle, catalog, owner);
        admission.check()?;
        Ok(Self {
            id,
            admission,
            builder,
            used: false,
        })
    }
    pub(crate) fn id(&self) -> &str {
        &self.id
    }
    pub(crate) fn current(&self) -> bool {
        self.admission.check().is_ok()
    }
    pub(crate) fn ready(&self) -> bool {
        !self.used && self.current()
    }
    pub(crate) fn revoke(&self) {
        self.admission.revoke();
    }
    pub(crate) fn unbound_spec(&self) -> Spec {
        Spec::MacCamera {
            source: Arc::new(|_, _, _| Err(video_source::Error::Unavailable)),
            live_source: Some(Arc::new(|_| Err(video_source::Error::Unavailable))),
            settings: quality_settings,
            label: String::new(),
            #[cfg(test)]
            codec: None,
        }
    }
    /// Lobby check before a room: local preview only (never sent or recorded),
    /// does not use up the one room binding of this choice.
    pub(crate) fn preview_live(&self) -> video_source::LiveFactory {
        let admission = self.admission.for_preview();
        let routes = (self.builder)(self.id.clone(), admission.clone());
        Arc::new(move |origin| {
            admission.check()?;
            let source = (routes.live)(origin)?;
            admission.check()?;
            Ok(source)
        })
    }
    pub(crate) fn bind(&mut self) -> Room {
        let allowed = Arc::new(AtomicBool::new(self.ready()));
        self.used = true;
        let admission = self.admission.for_room(allowed.clone());
        Room {
            id: self.id.clone(),
            admission,
            allowed,
            builder: self.builder.clone(),
        }
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.revoke();
    }
}

pub(crate) struct Room {
    id: String,
    admission: Admission,
    allowed: Arc<AtomicBool>,
    builder: Builder,
}
impl Room {
    pub(crate) fn spec(&self) -> Spec {
        let routes = (self.builder)(self.id.clone(), self.admission.clone());
        let (a, b) = (self.admission.clone(), self.admission.clone());
        Spec::MacCamera {
            source: Arc::new(move |plan, settings, input| {
                a.check()?;
                let source = (routes.original)(plan, settings, input)?;
                a.check()?;
                Ok(source)
            }),
            live_source: Some(Arc::new(move |origin| {
                b.check()?;
                let source = (routes.live)(origin)?;
                b.check()?;
                Ok(source)
            })),
            settings: quality_settings,
            label: String::new(),
            #[cfg(test)]
            codec: None,
        }
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        self.allowed.store(false, Ordering::Release);
        self.admission.revoke();
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn native_builder() -> Builder {
    Arc::new(|id, admission| {
        let (live_id, live_admission) = (id.clone(), admission.clone());
        Routes {
            original: Arc::new(move |plan, settings, frames| {
                video_source::macos::spawn_scoped(
                    id.clone(),
                    plan,
                    settings,
                    frames,
                    admission.clone(),
                )
            }),
            live: Arc::new(move |origin| {
                video_source::macos::spawn_live_scoped(
                    live_id.clone(),
                    origin,
                    video_source::live_settings(),
                    live_admission.clone(),
                )
            }),
        }
    })
}
#[cfg(test)]
mod tests;
