//! An explicit Android camera choice belongs to one inventory and one room.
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
            #[cfg(any(windows, target_os = "macos", test))]
            device_id: None,
            source: Arc::new(|_, _, _| Err(video_source::Error::Unavailable)),
            live_source: Some(Arc::new(|_| Err(video_source::Error::Unavailable))),
            settings: quality_settings,
            label: String::new(),
        }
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
        let settings = if routes.portrait {
            portrait_quality_settings
        } else {
            quality_settings
        };
        let (a, b) = (self.admission.clone(), self.admission.clone());
        Spec::Video {
            #[cfg(any(windows, target_os = "macos", test))]
            device_id: None,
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
            settings,
            label: String::new(),
        }
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        self.allowed.store(false, Ordering::Release);
        self.admission.revoke();
    }
}

#[cfg(test)]
mod tests;
