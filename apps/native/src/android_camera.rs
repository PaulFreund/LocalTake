//! An explicit Android camera choice belongs to one inventory and one room.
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

#[cfg(target_os = "android")]
mod native;
mod ui;
#[cfg(target_os = "android")]
pub(crate) use ui::{bind, lifecycle, permission_changed};

pub(crate) struct Routes {
    pub original: video_source::Factory,
    pub live: video_source::LiveFactory,
    /// The upright picture is portrait (sensor at 90/270 degrees, i.e. a phone
    /// held normally). Cameras list landscape raw sizes only, so a landscape
    /// request for such a sensor could never open (TASK-0260, 27.11.).
    pub portrait: bool,
}
/// The room quality with exchanged axes for an upright portrait camera.
pub(crate) fn portrait_quality_settings(
    quality: localtake_native_core::Quality,
) -> super::video_encoder::Settings {
    let s = quality_settings(quality);
    super::video_encoder::Settings {
        width: s.height,
        height: s.width,
        ..s
    }
}
pub(crate) type Builder = Arc<dyn Fn(String, Admission) -> Routes + Send + Sync>;
pub(crate) use super::video_source::admission::Admission;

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
        super::android_cameras::decode_id(&id).map_err(|_| video_source::Error::Input)?;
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
        Spec::Video {
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            device_id: None,
            source: Arc::new(|_, _, _| Err(video_source::Error::Unavailable)),
            live_source: Some(Arc::new(|_| Err(video_source::Error::Unavailable))),
            settings: quality_settings,
            label: String::new(),
        }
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
            // The recorder still owns the active camera while it prepares
            // the next writer and requests the native close and join.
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
        self.spec_with_endpoint(Some(DeviceEndpoint::exclusive_camera(&self.id, self.clone())))
    }
    #[cfg(test)]
    pub(crate) fn spec(&self) -> Spec {
        self.spec_with_endpoint(None)
    }
    fn spec_with_endpoint(&self, device_id: Option<DeviceEndpoint>) -> Spec {
        let routes = (self.builder)(self.id.clone(), self.admission.clone());
        let settings = if routes.portrait {
            portrait_quality_settings
        } else {
            quality_settings
        };
        let opening = self.admission.for_room(self.openings.clone());
        let live_opening = opening.clone();
        Spec::Video {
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
            settings,
            label: String::new(),
        }
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        self.revoke();
    }
}

#[cfg(test)]
mod tests;
