//! An explicit Mac camera choice belongs to one inventory and one room.
//! Selecting/binding only constructs Rust factories; no camera opens here.
use super::{
    media_recorder::{DeviceEndpoint, Spec, quality_settings},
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
    room_openings: Option<Arc<AtomicBool>>,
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
            room_openings: None,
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
            device_id: None,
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
        let current = self.ready();
        let allowed = Arc::new(AtomicBool::new(current));
        self.used = true;
        let admission = self.admission.for_room(allowed.clone());
        Room {
            id: self.id.clone(),
            admission,
            allowed,
            openings: Arc::new(AtomicBool::new(current)),
            builder: self.builder.clone(),
        }
    }
    pub(crate) fn bind_for_room(&mut self) -> Arc<Room> {
        let room = self.bind();
        self.room_openings = Some(room.openings.clone());
        Arc::new(room)
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        match &self.room_openings {
            // Superseded factories cannot open again. The active source's
            // admission stays with the recorder until its actual retirement.
            Some(openings) => openings.store(false, Ordering::Release),
            None => self.revoke(),
        }
    }
}

pub(crate) struct Room {
    id: String,
    admission: Admission,
    allowed: Arc<AtomicBool>,
    openings: Arc<AtomicBool>,
    builder: Builder,
}
impl Room {
    pub(crate) fn revoke(&self) {
        self.openings.store(false, Ordering::Release);
        self.allowed.store(false, Ordering::Release);
        self.admission.revoke();
    }
    pub(crate) fn scoped_spec(self: &Arc<Self>) -> Spec {
        self.spec_with_endpoint(Some(DeviceEndpoint::scoped(&self.id, self.clone())))
    }
    #[cfg(test)]
    pub(crate) fn spec(&self) -> Spec {
        self.spec_with_endpoint(None)
    }
    fn spec_with_endpoint(&self, device_id: Option<DeviceEndpoint>) -> Spec {
        let routes = (self.builder)(self.id.clone(), self.admission.clone());
        let opening = self.admission.for_room(self.openings.clone());
        let live_opening = opening.clone();
        Spec::MacCamera {
            device_id,
            source: Arc::new(move |plan, settings, input| {
                opening.check()?;
                let source = (routes.original)(plan, settings, input)?;
                opening.check()?;
                Ok(source)
            }),
            live_source: Some(Arc::new(move |origin| {
                live_opening.check()?;
                let source = (routes.live)(origin)?;
                live_opening.check()?;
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
        self.revoke();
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
