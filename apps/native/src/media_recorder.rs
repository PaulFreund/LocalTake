//! Room-owned capture sources and explicit source changes.
//! All producer stop signals precede any join;
//! only after the actual source joins may the shared writer owner finish.
use super::{
    audio_source, idle_audio::IdleAudio, idle_screen::IdleScreen, idle_video::IdleVideo,
    live_audio, live_camera, media_take, preview, source_choices::Selection,
    video_encoder::Settings, video_source,
};
use localtake_native_core::{
    PreparedTake, Quality, StartedTake, StoppedTake,
    originals::SourceState,
    recording::{self, Phase, Recorder, RecorderSnapshot, Scope, TakeStatus},
};
use std::{
    future::{Future, poll_fn},
    pin::Pin,
    sync::Arc,
    task::Poll,
};
use tokio::sync::watch;

#[path = "media_recorder/added_devices.rs"]
mod added_devices;
#[cfg(all(test, any(windows, target_os = "macos")))]
#[path = "media_recorder/device_test_room.rs"]
pub(crate) mod device_test_room;
#[cfg(all(test, windows))]
#[path = "media_recorder/android_device_tests.rs"]
mod android_device_tests;

#[cfg(test)]
#[path = "media_recorder/android_live_only_fixture.rs"]
pub(crate) mod android_live_only_fixture;
#[cfg(test)]
#[path = "media_recorder/android_screen_tests.rs"]
pub(crate) mod android_screen_tests;
#[cfg(test)]
#[path = "media_recorder/ios_camera_tests.rs"]
mod ios_camera_tests;
#[cfg(test)]
#[path = "media_recorder/macos_camera_tests.rs"]
mod macos_camera_tests;
#[cfg(test)]
#[path = "media_recorder/macos_screen_tests.rs"]
pub(crate) mod macos_screen_tests;

#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
#[derive(Clone)]
pub(crate) struct DeviceEndpoint {
    id: Arc<str>,
    single_camera_owner: bool,
    // Keep the scoped grant through preparation and the actual source join.
    #[cfg(any(target_os = "macos", target_os = "android", target_os = "ios", test))]
    _room_owner: Option<Arc<dyn Send + Sync>>,
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
impl From<&str> for DeviceEndpoint {
    fn from(id: &str) -> Self {
        Self {
            id: id.into(),
            single_camera_owner: false,
            #[cfg(any(target_os = "macos", target_os = "android", target_os = "ios", test))]
            _room_owner: None,
        }
    }
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
impl From<String> for DeviceEndpoint {
    fn from(id: String) -> Self {
        Self::from(id.as_str())
    }
}
#[cfg(any(target_os = "macos", target_os = "android", target_os = "ios", test))]
impl DeviceEndpoint {
    pub(crate) fn scoped(id: &str, room: Arc<dyn Send + Sync>) -> Self {
        Self {
            id: id.into(),
            single_camera_owner: false,
            _room_owner: Some(room),
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub(crate) fn exclusive_camera(id: &str, room: Arc<dyn Send + Sync>) -> Self {
        Self {
            single_camera_owner: true,
            ..Self::scoped(id, room)
        }
    }
}

#[derive(Clone)]
pub(crate) enum Spec {
    /// One explicitly consented Android projection; separate from live/preview.
    #[cfg(any(target_os = "android", test))]
    AndroidScreen {
        source: super::android_screen_frame::room::Channel,
        label: String,
        #[cfg(test)]
        codec: Option<super::video_worker::codec::Synthetic>,
    },
    #[cfg(windows)]
    Screen {
        source: super::screen_source::Screen,
        label: String,
    },
    Video {
        #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
        device_id: Option<DeviceEndpoint>,
        source: video_source::Factory,
        live_source: Option<video_source::LiveFactory>,
        settings: fn(Quality) -> Settings,
        label: String,
    },
    /// Private room-owned iOS original and separately consented idle feed.
    #[cfg(any(target_os = "ios", test))]
    IosCamera {
        device_id: Option<DeviceEndpoint>,
        source: video_source::Factory,
        live_source: Option<video_source::LiveFactory>,
        settings: fn(Quality) -> Settings,
        orientation: video_source::ios::orientation::Orientation,
        label: String,
        #[cfg(test)]
        codec: Option<super::video_worker::codec::Synthetic>,
    },
    /// Mac originals retain acquisition provenance; preview/live has its own consent.
    #[cfg(any(target_os = "macos", test))]
    MacCamera {
        device_id: Option<DeviceEndpoint>,
        source: video_source::Factory,
        live_source: Option<video_source::LiveFactory>,
        settings: fn(Quality) -> Settings,
        label: String,
        #[cfg(test)]
        codec: Option<super::video_worker::codec::Synthetic>,
    },
    /// Private, explicitly armed Main-pump route; no normal UI activation.
    #[cfg(any(target_os = "macos", test))]
    MacScreen {
        source: super::macos_screen::room::Channel,
        settings: fn(Quality) -> Settings,
        label: String,
        #[cfg(test)]
        codec: Option<super::video_encoder::macos::screen::session_fixture::Factory>,
    },
    Audio {
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
        device_id: Option<DeviceEndpoint>,
        source: audio_source::Factory,
        live_source: Option<audio_source::LiveFactory>,
        label: String,
    },
}
impl Spec {
    #[cfg(target_os = "ios")]
    pub(crate) fn ios_camera(
        camera: &video_source::ios::Camera,
        room: Arc<std::sync::atomic::AtomicBool>,
        label: String,
    ) -> Self {
        Self::IosCamera {
            device_id: None,
            source: camera.room_original_factory(room.clone()),
            live_source: Some(camera.room_factory(room)),
            settings: camera.orientation().quality_settings(),
            orientation: camera.orientation(),
            label,
            #[cfg(test)]
            codec: None,
        }
    }
    fn source_ready(&self) -> bool {
        #[cfg(any(target_os = "android", test))]
        if let Self::AndroidScreen { source, .. } = self {
            return source.ready();
        }
        #[cfg(any(target_os = "macos", test))]
        if let Self::MacScreen { source, .. } = self {
            return source.ready();
        }
        true
    }
    fn request_room_close(&self) {
        #[cfg(any(target_os = "macos", test))]
        if let Self::MacScreen { source, .. } = self {
            source.request_close();
        }
        #[cfg(any(target_os = "android", test))]
        if let Self::AndroidScreen { source, .. } = self {
            source.request_close();
        }
    }
    #[cfg(any(target_os = "macos", target_os = "android", test))]
    async fn close_room(&self) {
        #[cfg(any(target_os = "macos", test))]
        if let Self::MacScreen { source, .. } = self {
            let _ = source.close_room().await;
        }
        #[cfg(any(target_os = "android", test))]
        if let Self::AndroidScreen { source, .. } = self {
            let _ = source.close_room().await;
        }
    }
    async fn close_unopened(&self) -> Result<(), CloseError> {
        #[cfg(any(target_os = "android", test))]
        if let Self::AndroidScreen { source, .. } = self {
            return source
                .close_room()
                .await
                .map_err(|e| CloseError::Other(e.to_string()));
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    #[allow(dead_code)] // Private entry; normal Camera factories remain gated.
    pub(crate) fn macos_camera(id: String, label: String) -> Self {
        Self::MacCamera {
            device_id: None,
            live_source: None,
            source: Arc::new(move |plan, settings, input| {
                video_source::macos::spawn(id.clone(), plan, settings, input)
            }),
            settings: quality_settings,
            label,
            #[cfg(test)]
            codec: None,
        }
    }
    /// A Windows screen share (the only screen a running room may add).
    fn is_screen(&self) -> bool {
        #[cfg(windows)]
        if matches!(self, Self::Screen { .. }) {
            return true;
        }
        false
    }
    /// Chosen for the room's single live camera/microphone slot. Only the
    /// generic device specs carry this choice (as their live factory).
    fn live_choice(&self) -> bool {
        match self {
            Self::Video { live_source, .. } => live_source.is_some(),
            #[cfg(any(target_os = "ios", test))]
            Self::IosCamera { live_source, .. } => live_source.is_some(),
            #[cfg(any(target_os = "macos", test))]
            Self::MacCamera { live_source, .. } => live_source.is_some(),
            Self::Audio { live_source, .. } => live_source.is_some(),
            _ => true,
        }
    }
    fn is_device(&self) -> bool {
        match self {
            #[cfg(not(target_os = "ios"))]
            Self::Audio { .. } | Self::Video { .. } => true,
            #[cfg(target_os = "ios")]
            Self::Audio { device_id, .. } => device_id.is_some(),
            #[cfg(any(target_os = "ios", test))]
            Self::IosCamera { device_id, .. } => device_id.is_some(),
            #[cfg(any(target_os = "macos", test))]
            Self::MacCamera { .. } => true,
            _ => false,
        }
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn single_camera_owner(&self) -> bool {
        self.device_id().is_some_and(|device| device.single_camera_owner)
    }
    fn same_device_slot(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.label() == other.label()
    }
    pub(crate) fn same_live_microphone(&self, other: &Self) -> bool {
        let (
            Self::Audio { live_source: Some(left), .. },
            Self::Audio { live_source: Some(right), .. },
        ) = (self, other) else {
            return false;
        };
        // The layout can wrap a live factory again to bind original mute.
        // The selected endpoint allocation survives that wrap and changes on retry.
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
        match (self.device_id(), other.device_id()) {
            (Some(left), Some(right)) => return Arc::ptr_eq(&left.id, &right.id),
            (Some(_), None) | (None, Some(_)) => return false,
            (None, None) => {}
        }
        Arc::ptr_eq(left, right)
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
    fn device_id(&self) -> Option<&DeviceEndpoint> {
        match self {
            Self::Audio { device_id, .. } => device_id.as_ref(),
            #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
            Self::Video { device_id, .. } => device_id.as_ref(),
            #[cfg(any(target_os = "ios", test))]
            Self::IosCamera { device_id, .. } => device_id.as_ref(),
            #[cfg(any(target_os = "macos", test))]
            Self::MacCamera { device_id, .. } => device_id.as_ref(),
            _ => None,
        }
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn same_endpoint(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self
                .device_id()
                .zip(other.device_id())
                .is_some_and(|(a, b)| a.id == b.id)
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn same_device_choice(&self, other: &Self) -> bool {
        self.same_device_slot(other)
            && self.device_id().map(|device| &device.id)
                == other.device_id().map(|device| &device.id)
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    fn same_device_request(&self, other: &Self) -> bool {
        self.same_device_slot(other)
            && match (self.device_id(), other.device_id()) {
                (Some(a), Some(b)) => Arc::ptr_eq(&a.id, &b.id),
                (None, None) => true,
                _ => false,
            }
    }
    #[cfg(any(windows, target_os = "android"))]
    pub(crate) fn retry_device(&mut self) {
        // A fresh allocation distinguishes confirmation from cloned snapshots
        // of the request that already failed.
        match self {
            Self::Audio { device_id: Some(id), .. } | Self::Video { device_id: Some(id), .. } => {
                id.id = Arc::from(id.id.as_ref());
            }
            _ => {}
        }
    }
    fn video(&self) -> Option<(&video_source::Factory, fn(Quality) -> Settings)> {
        match self {
            Self::Video {
                source, settings, ..
            } => Some((source, *settings)),
            #[cfg(any(target_os = "ios", test))]
            Self::IosCamera {
                source, settings, ..
            } => Some((source, *settings)),
            #[cfg(any(target_os = "macos", test))]
            Self::MacCamera {
                source, settings, ..
            } => Some((source, *settings)),
            _ => None,
        }
    }
    /// Bind only the durable original input. Live/preview taps retain their
    /// separately consented raw source and never inherit this mask.
    pub(crate) fn with_original_mute(self, mute: Arc<std::sync::atomic::AtomicBool>) -> Self {
        match self {
            #[cfg(any(target_os = "ios", test))]
            Self::IosCamera {
                device_id,
                source,
                live_source,
                settings,
                orientation,
                label,
                #[cfg(test)]
                codec,
            } => Self::IosCamera {
                device_id,
                source: Arc::new(move |plan, settings, frames| {
                    frames.bind_original_mute(mute.clone())?;
                    source(plan, settings, frames)
                }),
                live_source,
                settings,
                orientation,
                label,
                #[cfg(test)]
                codec,
            },
            #[cfg(any(target_os = "macos", test))]
            Self::MacCamera {
                device_id,
                source,
                live_source,
                settings,
                label,
                #[cfg(test)]
                codec,
            } => Self::MacCamera {
                device_id,
                source: Arc::new(move |plan, settings, frames| {
                    frames.bind_original_mute(mute.clone())?;
                    source(plan, settings, frames)
                }),
                live_source,
                settings,
                label,
                #[cfg(test)]
                codec,
            },
            // This helper masks camera/microphone originals only. Screen has
            // separate consent and cannot inherit their replacement pixels.
            #[cfg(windows)]
            screen @ Self::Screen { .. } => screen,
            #[cfg(any(target_os = "macos", test))]
            screen @ Self::MacScreen { .. } => screen,
            #[cfg(any(target_os = "android", test))]
            screen @ Self::AndroidScreen { .. } => screen,
            Self::Video {
                #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                device_id,
                source,
                live_source,
                settings,
                label,
            } => Self::Video {
                #[cfg(any(windows, target_os = "macos", target_os = "android", test))]
                device_id,
                source: Arc::new(move |plan, settings, frames| {
                    frames.bind_original_mute(mute.clone())?;
                    source(plan, settings, frames)
                }),
                live_source,
                settings,
                label,
            },
            Self::Audio {
                #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
                device_id,
                source,
                live_source,
                label,
            } => {
                let live_source = live_source.map(|factory| {
                    let mute = mute.clone();
                    let factory: audio_source::LiveFactory = Arc::new(move |origin| {
                        let (source, state) = factory(origin)?;
                        Ok((source.with_original_mute(mute.clone()), state))
                    });
                    factory
                });
                Self::Audio {
                    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
                    device_id,
                    source: Arc::new(move |plan| {
                        let (source, state) = source(plan)?;
                        Ok((source.with_original_mute(mute.clone()), state))
                    }),
                    live_source,
                    label,
                }
            }
        }
    }
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Video { label, .. } | Self::Audio { label, .. } => label,
            #[cfg(any(target_os = "ios", test))]
            Self::IosCamera { label, .. } => label,
            #[cfg(any(target_os = "macos", test))]
            Self::MacCamera { label, .. } => label,
            #[cfg(any(target_os = "macos", test))]
            Self::MacScreen { label, .. } => label,
            #[cfg(any(target_os = "android", test))]
            Self::AndroidScreen { label, .. } => label,
            #[cfg(windows)]
            Self::Screen { label, .. } => label,
        }
    }
}
pub(crate) fn factory(selection: Selection, preview: Option<preview::Hub>) -> recording::Factory {
    Arc::new(move |scope| {
        let preview = preview.clone();
        let resumable = scope.archive.is_some();
        let selected = selected(&scope, selection.clone());
        let recorder = Recorder::spawn(scope, move |scope, io| async move {
            run_selected(scope, io, selected, preview).await;
        });
        if resumable {
            recorder.with_take_resume()
        } else {
            recorder
        }
    })
}
pub(crate) fn selected(
    scope: &Scope,
    selection: Selection,
) -> (Vec<Spec>, Option<super::source_choices::Consent>) {
    let frozen = super::source_choices::freeze(selection);
    let (specs, mut consent) = frozen.map(|(s, c)| (s, Some(c))).unwrap_or_default();
    if let Some(consent) = &mut consent {
        consent.bind_live(scope.camera.clone());
        consent.bind_audio(scope.audio.clone());
        consent.bind_screen(scope.screen.clone());
        #[cfg(any(target_os = "ios", test))]
        consent.bind_ios_screen_scope(scope.origin);
        #[cfg(any(target_os = "android", test))]
        consent.bind_android_scope(scope.origin);
        #[cfg(any(target_os = "macos", test))]
        consent.bind_macos_scope(scope.origin);
    }
    (specs, consent)
}
#[allow(unused_mut)] // Io mutates only in the gated Mac initial-selection path.
pub(crate) async fn run_selected(
    scope: Scope,
    mut io: recording::Io,
    (specs, consent): (Vec<Spec>, Option<super::source_choices::Consent>),
    preview: Option<preview::Hub>,
) {
    #[cfg(any(target_os = "ios", test))]
    let close_updates = io.updates.clone();
    let sources = consent
        .as_ref()
        .map(super::source_choices::Consent::source_updates);
    #[cfg(any(target_os = "macos", test))]
    let specs = match &consent {
        Some(consent) => consent.initial_macos_sources(specs, &mut io).await,
        None => Some(specs),
    };
    #[cfg(not(any(target_os = "macos", test)))]
    let specs = Some(specs);
    #[cfg(any(target_os = "android", test))]
    let specs = match (&consent, specs) {
        (Some(consent), Some(specs)) => consent.initial_android_sources(specs, &mut io).await,
        (_, specs) => specs,
    };
    if let Some(specs) = specs {
        run_with_sources(scope, io, specs, preview, sources).await;
    }
    #[cfg(any(target_os = "ios", test))]
    if let Some(consent) = &consent {
        if let Err(error) = consent.close_ios_screen().await {
            close_updates
                .send_modify(|s| s.reason = super::ios_screen::normal::message(error).into());
        }
        consent.close_ios_playback().await;
    }
    #[cfg(any(target_os = "macos", test))]
    if let Some(consent) = &consent {
        consent.close_macos_sources().await;
    }
    #[cfg(any(target_os = "android", test))]
    if let Some(consent) = &consent {
        consent.close_android_sources().await;
    }
}
pub(crate) fn quality_settings(quality: Quality) -> Settings {
    let (width, height, bitrate) = match quality {
        Quality::P720 => (1280, 720, 8_000_000),
        Quality::P1080 => (1920, 1080, 20_000_000),
        Quality::P2160 => (3840, 2160, 50_000_000),
    };
    Settings {
        width,
        height,
        rate_num: 30,
        rate_den: 1,
        bitrate,
    }
}
fn current(plan: &PreparedTake, phase: Phase) -> RecorderSnapshot {
    RecorderSnapshot {
        phase,
        source_ready: true,
        recording_id: Some(plan.recording_id()),
        token: Some(plan.token()),
        ..Default::default()
    }
}
enum Provider {
    #[cfg(any(target_os = "android", test))]
    AndroidScreen(
        super::android_screen_frame::room::Source,
        watch::Receiver<super::android_screen_frame::room::State>,
    ),
    #[cfg(any(target_os = "macos", test))]
    MacScreen(
        super::macos_screen::room::Source,
        watch::Receiver<super::macos_screen::stream::Progress>,
    ),
    #[cfg(windows)]
    Screen(
        super::screen_source::Source,
        watch::Receiver<super::screen_source::State>,
    ),
    Video(video_source::Source, watch::Receiver<video_source::State>),
    Audio(audio_source::Source, watch::Receiver<audio_source::State>),
    SharedAudio(super::idle_audio::capture::Original, Option<Box<IdleAudio>>),
}
enum CloseError {
    Audio(audio_source::Error),
    Other(String),
}
impl CloseError {
    fn audio_blocker(&self) -> Option<audio_source::Error> {
        match self {
            Self::Audio(error) if error.blocks_reuse() => Some(*error),
            _ => None,
        }
    }
    fn message(self) -> String {
        match self {
            Self::Audio(error) => error.to_string(),
            Self::Other(error) => error,
        }
    }
}
impl Provider {
    fn prepared(&self) -> bool {
        match self {
            #[cfg(any(target_os = "android", test))]
            Self::AndroidScreen(_, s) => {
                *s.borrow() == super::android_screen_frame::room::State::Prepared
            }
            #[cfg(any(target_os = "macos", test))]
            Self::MacScreen(_, s) => *s.borrow() == super::macos_screen::stream::Progress::Prepared,
            #[cfg(windows)]
            Self::Screen(_, s) => *s.borrow() == super::screen_source::State::Prepared,
            Self::Video(_, s) => *s.borrow() == video_source::State::Prepared,
            Self::Audio(_, s) => matches!(*s.borrow(), audio_source::State::Prepared(_)),
            Self::SharedAudio(s, _) => s.state() == audio_source::State::Running,
        }
    }
    async fn changed(&mut self) -> bool {
        match self {
            #[cfg(any(target_os = "android", test))]
            Self::AndroidScreen(_, s) => s.changed().await.is_ok(),
            #[cfg(any(target_os = "macos", test))]
            Self::MacScreen(_, s) => s.changed().await.is_ok(),
            #[cfg(windows)]
            Self::Screen(_, s) => s.changed().await.is_ok(),
            Self::Video(_, s) => s.changed().await.is_ok(),
            Self::Audio(_, s) => s.changed().await.is_ok(),
            Self::SharedAudio(s, _) => s.changed().await,
        }
    }
    fn ended(&self) -> Option<String> {
        match self {
            #[cfg(any(target_os = "android", test))]
            Self::AndroidScreen(_, s) => match *s.borrow() {
                super::android_screen_frame::room::State::Ended(r) => Some(
                    r.err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "Android-Screen-Quelle vorzeitig beendet.".into()),
                ),
                _ => None,
            },
            #[cfg(any(target_os = "macos", test))]
            Self::MacScreen(_, s) => match *s.borrow() {
                super::macos_screen::stream::Progress::Ended(r) => Some(
                    r.err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "Screen-Quelle vorzeitig beendet.".into()),
                ),
                _ => None,
            },
            #[cfg(windows)]
            Self::Screen(_, s) => match *s.borrow() {
                super::screen_source::State::Ended(r) => Some(
                    r.err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "Screen-Quelle vorzeitig beendet.".into()),
                ),
                _ => None,
            },
            Self::Video(_, s) => match *s.borrow() {
                video_source::State::Ended(r) => Some(
                    r.err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "Videoquelle vorzeitig beendet.".into()),
                ),
                _ => None,
            },
            Self::Audio(_, s) => Self::audio_ended(*s.borrow()),
            Self::SharedAudio(s, _) => Self::audio_ended(s.state()),
        }
    }
    fn audio_ended(state: audio_source::State) -> Option<String> {
        match state {
            audio_source::State::Ended(result) => Some(
                result.err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "Audioquelle vorzeitig beendet.".into()),
            ),
            _ => None,
        }
    }
    fn audio_release_error(&self) -> Option<audio_source::Error> {
        let state = match self {
            Self::Audio(_, updates) => *updates.borrow(),
            Self::SharedAudio(source, _) => source.state(),
            _ => return None,
        };
        match state {
            audio_source::State::Ended(Err(error)) if error.blocks_reuse() => Some(error),
            _ => None,
        }
    }
    fn request_close(&self) {
        match self {
            #[cfg(any(target_os = "android", test))]
            Self::AndroidScreen(s, _) => s.request_close(),
            #[cfg(any(target_os = "macos", test))]
            Self::MacScreen(s, _) => s.request_close(),
            #[cfg(windows)]
            Self::Screen(s, _) => s.request_close(),
            Self::Video(s, _) => s.request_close(),
            Self::Audio(s, _) => s.request_close(),
            Self::SharedAudio(s, owner) => {
                s.request_close();
                if let Some(owner) = owner {
                    owner.request_close();
                }
            }
        }
    }
    fn start(&self, start: StartedTake, input: media_take::Input) -> Result<(), String> {
        match (self, input) {
            #[cfg(any(target_os = "android", test))]
            (Self::AndroidScreen(s, _), media_take::Input::AndroidScreen(_)) => {
                s.start(start).map_err(|e| e.to_string())
            }
            #[cfg(any(target_os = "macos", test))]
            (Self::MacScreen(s, _), media_take::Input::MacScreen(_)) => {
                s.start(start).map_err(|e| e.to_string())
            }
            #[cfg(windows)]
            (Self::Screen(s, _), media_take::Input::Video(_)) => {
                s.start(start).map_err(|e| e.to_string())
            }
            (Self::Video(s, _), media_take::Input::Video(_)) => {
                s.start(start).map_err(|e| e.to_string())
            }
            (Self::Audio(s, _), media_take::Input::Audio(i)) => {
                s.start(start, i).map_err(|e| e.to_string())
            }
            (Self::SharedAudio(s, _), media_take::Input::Audio(i)) => {
                s.start(start, i).map_err(|e| e.to_string())
            }
            _ => Err("Quellen-/Writerformat stimmt nicht überein.".into()),
        }
    }
    async fn close(&mut self) -> Result<(), CloseError> {
        match self {
            #[cfg(any(target_os = "android", test))]
            Self::AndroidScreen(s, _) => s
                .close()
                .await
                .map_err(|e| CloseError::Other(e.to_string())),
            #[cfg(any(target_os = "macos", test))]
            Self::MacScreen(s, _) => s
                .close()
                .await
                .map_err(|e| CloseError::Other(e.to_string())),
            #[cfg(windows)]
            Self::Screen(s, _) => s
                .close()
                .await
                .map_err(|e| CloseError::Other(e.to_string()))?
                .end
                .map_err(|e| CloseError::Other(e.to_string())),
            Self::Video(s, _) => s
                .close()
                .await
                .map_err(|e| CloseError::Other(e.to_string())),
            Self::Audio(s, _) => s.close().await.map_err(CloseError::Audio),
            Self::SharedAudio(s, owner) => {
                let result = s.close().await;
                if let Some(owner) = owner {
                    owner.close().await;
                    if let Some(error) = owner.reuse_error() {
                        return Err(CloseError::Audio(error));
                    }
                }
                result.map_err(CloseError::Audio)
            }
        }
    }
    fn finish(&self, stop: Option<StoppedTake>) -> Result<(), String> {
        if let (Self::SharedAudio(s, owner), Some(stop)) = (self, &stop) {
            if let Some(owner) = owner {
                owner.request_live_close();
            }
            return s.stop(stop).map_err(|e| e.to_string());
        }
        #[cfg(any(target_os = "android", test))]
        if let Self::AndroidScreen(s, _) = self {
            if let Some(stop) = stop {
                if let Err(e) = s.finish(stop) {
                    s.request_close();
                    return Err(e.to_string());
                }
                return Ok(());
            }
        }
        #[cfg(any(target_os = "macos", test))]
        if let Self::MacScreen(s, _) = self {
            if let Some(stop) = stop {
                if let Err(e) = s.finish(stop) {
                    s.request_close();
                    return Err(e.to_string());
                }
                return Ok(());
            }
        }
        #[cfg(windows)]
        if let Self::Screen(s, _) = self {
            if let Some(stop) = stop {
                if let Err(e) = s.finish(stop) {
                    s.request_close();
                    return Err(e.to_string());
                }
                return Ok(());
            }
        }
        #[cfg(not(windows))]
        let _ = stop;
        self.request_close();
        Ok(())
    }
}
struct Slot {
    spec: Spec,
    provider: Option<Provider>,
    writer: Option<media_take::Updates>,
    sends_live: bool,
    retired: bool,
    removal_requested: bool,
    removal_pending: bool,
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    replacement: Option<added_devices::Replacement>,
    error: Option<String>,
}
type Preparation = Pin<Box<dyn Future<Output = media_take::Result<media_take::Take>> + Send>>;
enum RemovalSlot {
    Track(usize),
    Unprepared(usize),
}
struct RemovedSource {
    slot: RemovalSlot,
    cutoff: Option<StoppedTake>,
    result: Result<(), CloseError>,
    room_audio: bool,
}
type Removal = Pin<Box<dyn Future<Output = RemovedSource> + Send>>;
enum RetiringLive {
    Camera(live_camera::Worker),
    Audio(live_audio::Worker),
}
impl RetiringLive {
    fn request_close(&self) {
        match self {
            Self::Camera(worker) => worker.request_close(),
            Self::Audio(worker) => worker.request_close(),
        }
    }
    async fn close(&mut self) {
        match self {
            Self::Camera(worker) => worker.close().await,
            Self::Audio(worker) => worker.close().await,
        }
    }
}
struct Finish {
    stop: Option<StoppedTake>,
    reason: String,
    available: bool,
}
#[derive(Default)]
struct Take {
    preview: Option<preview::Hub>,
    live: Option<live_camera::Worker>,
    live_audio: Option<live_audio::Worker>,
    retiring_live: Vec<RetiringLive>,
    live_screen: Option<live_camera::Worker>,
    screen_handle: Option<localtake_native_core::live::Screen>,
    plan: Option<PreparedTake>,
    slots: Vec<Slot>,
    unprepared: Vec<Slot>,
    removals: Vec<Removal>,
    additions: added_devices::Additions,
    pending: Option<Preparation>,
    worker: Option<media_take::Take>,
    quality: Option<Quality>,
    acknowledged: bool,
    recording: bool,
    closing: Option<Finish>,
    audio_release_error: Option<audio_source::Error>,
    storage_budget: Option<StorageBudget>,
}
struct StorageBudget {
    directory: std::path::PathBuf,
    checked: std::time::Instant,
    bytes: u64,
    text: String,
}
impl StorageBudget {
    fn new(directory: &std::path::Path) -> Option<Self> {
        let free = available_bytes(directory)?;
        Some(Self {
            directory: directory.to_owned(),
            checked: std::time::Instant::now(),
            bytes: 0,
            text: format!("{:.1} GB am Aufnahmeort frei.", free as f64 / 1e9),
        })
    }
    fn refresh(&mut self, sources: &[localtake_native_core::originals::SourceStatus]) {
        let seconds = self.checked.elapsed().as_secs_f64();
        if seconds < 10. {
            return;
        }
        let bytes = sources.iter().map(|source| source.bytes).sum::<u64>();
        let rate = bytes.saturating_sub(self.bytes) as f64 / seconds;
        self.bytes = bytes;
        self.checked = std::time::Instant::now();
        if let Some(free) = available_bytes(&self.directory) {
            self.text = if rate > 0. {
                format!(
                    "{:.1} GB frei · etwa {:.0} Min. bei aktueller Schreibrate.",
                    free as f64 / 1e9,
                    free as f64 / rate / 60.
                )
            } else {
                format!("{:.1} GB am Aufnahmeort frei.", free as f64 / 1e9)
            };
        } else {
            self.text.clear();
        }
    }
}

#[cfg(windows)]
fn available_bytes(path: &std::path::Path) -> Option<u64> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0;
    (unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    } != 0)
        .then_some(available)
}
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
fn available_bytes(path: &std::path::Path) -> Option<u64> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stats = MaybeUninit::<libc::statvfs>::uninit();
    if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return None;
    }
    let stats = unsafe { stats.assume_init() };
    (stats.f_bavail as u64).checked_mul(stats.f_frsize as u64)
}
#[cfg(not(any(windows, target_os = "macos", target_os = "ios", target_os = "android")))]
fn available_bytes(_: &std::path::Path) -> Option<u64> {
    None
}
impl Take {
    fn begin(
        &mut self,
        plan: PreparedTake,
        quality: Quality,
        specs: &[Spec],
        mut shared_audio: Option<(usize, super::idle_audio::capture::Original)>,
    ) -> Result<(), String> {
        if specs.iter().all(|spec| matches!(spec, Spec::Audio { .. })) {
            if let Some(error) = self.audio_release_error {
                return Err(error.to_string());
            }
        }
        self.plan = Some(plan.clone());
        self.quality = Some(quality);
        #[cfg(any(target_os = "android", test))]
        for spec in specs {
            if let Spec::AndroidScreen { source, .. } = spec {
                source
                    .validate(&plan, source.settings(quality).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            }
        }
        #[cfg(any(target_os = "macos", test))]
        for spec in specs {
            if let Spec::MacScreen {
                source, settings, ..
            } = spec
            {
                source
                    .validate(&plan, settings(quality))
                    .map_err(|e| e.to_string())?;
            }
        }
        #[cfg(windows)]
        for spec in specs {
            if let Spec::Screen { source, .. } = spec {
                source.settings(quality).map_err(|e| e.to_string())?;
            }
        }
        self.slots = specs
            .iter()
            .cloned()
            .map(|spec| Slot {
                spec,
                provider: None,
                writer: None,
                sends_live: false,
                retired: false,
                removal_requested: false,
                removal_pending: false,
                #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
                replacement: None,
                error: None,
            })
            .collect();
        for index in 0..self.slots.len() {
            let slot = &mut self.slots[index];
            if shared_audio.as_ref().is_some_and(|(slot, _)| *slot == index) {
                let (_, original) = shared_audio.take().unwrap();
                slot.provider = Some(Provider::SharedAudio(original, None));
                continue;
            }
            if let Spec::Audio { source, .. } = &slot.spec {
                let opened = match self.audio_release_error {
                    Some(error) => Err(error),
                    None => source(plan.clone()),
                };
                match opened {
                    Ok((source, updates)) => slot.provider = Some(Provider::Audio(source, updates)),
                    Err(error) => {
                        if error.blocks_reuse() {
                            self.audio_release_error.get_or_insert(error);
                        }
                        self.retire(index, error.to_string());
                    }
                }
            }
        }
        self.require_surviving_source()
    }
    fn advance(&mut self, scope: &Scope) -> Result<(), String> {
        if self.pending.is_some() || self.worker.is_some() || self.plan.is_none() {
            return Ok(());
        }
        let Some(archive) = &scope.archive else {
            return Ok(());
        };
        self.require_surviving_source()?;
        self.exclude_unprepared();
        let Some(tracks) = self.tracks()? else {
            return Ok(());
        };
        self.storage_budget = StorageBudget::new(archive.root_path());
        self.pending = Some(Box::pin(media_take::Take::prepare(
            archive.clone(),
            self.plan.as_ref().unwrap().clone(),
            scope.participant_name.clone(),
            tracks,
        )));
        Ok(())
    }
    fn exclude_unprepared(&mut self) {
        if !self.slots.iter().any(|slot| slot.retired) {
            return;
        }
        // Once the writer binds, these slots must match its track indices.
        let (failed, viable): (Vec<_>, Vec<_>) = std::mem::take(&mut self.slots)
            .into_iter()
            .partition(|slot| slot.retired);
        self.slots = viable;
        for mut slot in failed {
            if let Some(provider) = slot.provider.take() {
                slot.removal_pending = true;
                self.removals.push(Self::close_provider(
                    RemovalSlot::Unprepared(self.unprepared.len()),
                    provider,
                    None,
                ));
            }
            self.unprepared.push(slot);
        }
    }
    fn tracks(&self) -> Result<Option<Vec<media_take::TrackSpec>>, String> {
        let mut tracks = Vec::new();
        for slot in &self.slots {
            tracks.push(match (&slot.spec, &slot.provider) {
                #[cfg(any(target_os = "android", test))]
                (
                    Spec::AndroidScreen {
                        source,
                        label,
                        #[cfg(test)]
                        codec,
                    },
                    _,
                ) => media_take::TrackSpec::AndroidScreen {
                    label: label.clone(),
                    settings: source
                        .settings(self.quality.unwrap())
                        .map_err(|e| e.to_string())?,
                    revision: source.revision(),
                    #[cfg(test)]
                    codec: codec.clone(),
                },
                #[cfg(any(target_os = "ios", test))]
                (
                    Spec::IosCamera {
                        label,
                        settings,
                        orientation,
                        #[cfg(test)]
                        codec,
                        ..
                    },
                    _,
                ) => media_take::TrackSpec::IosCamera {
                    label: label.clone(),
                    settings: settings(self.quality.unwrap()),
                    orientation: *orientation,
                    #[cfg(test)]
                    codec: codec.clone(),
                },
                #[cfg(any(target_os = "macos", test))]
                (
                    Spec::MacScreen {
                        source,
                        settings,
                        label,
                        #[cfg(test)]
                        codec,
                    },
                    _,
                ) => media_take::TrackSpec::MacScreen {
                    label: label.clone(),
                    settings: settings(self.quality.unwrap()),
                    revision: source.revision(),
                    #[cfg(test)]
                    codec: codec.clone(),
                },
                #[cfg(any(target_os = "macos", test))]
                (
                    Spec::MacCamera {
                        label,
                        settings,
                        #[cfg(test)]
                        codec,
                        ..
                    },
                    _,
                ) => media_take::TrackSpec::MacCamera {
                    label: label.clone(),
                    settings: settings(self.quality.unwrap()),
                    #[cfg(test)]
                    codec: codec.clone(),
                },
                #[cfg(windows)]
                (Spec::Screen { source, label }, _) => media_take::TrackSpec::Screen {
                    label: label.clone(),
                    settings: source
                        .settings(self.quality.unwrap())
                        .map_err(|e| e.to_string())?,
                },
                (
                    Spec::Video {
                        label, settings, ..
                    },
                    _,
                ) => media_take::TrackSpec::Video {
                    label: label.clone(),
                    settings: settings(self.quality.unwrap()),
                },
                (Spec::Audio { label, .. }, Some(Provider::Audio(_, s))) => {
                    let audio_source::State::Prepared(format) = *s.borrow() else {
                        return Ok(None);
                    };
                    media_take::TrackSpec::Audio {
                        label: label.clone(),
                        settings: format.settings(),
                    }
                }
                (Spec::Audio { label, .. }, Some(Provider::SharedAudio(source, _))) => {
                    media_take::TrackSpec::Audio {
                        label: label.clone(),
                        settings: source.format().settings(),
                    }
                }
                _ => return Ok(None),
            });
        }
        Ok(Some(tracks))
    }
    fn attach(
        &mut self,
        worker: media_take::Take,
        camera: &localtake_native_core::live::Camera,
        audio: &localtake_native_core::live_audio::Audio,
    ) -> Result<(), String> {
        let inputs = worker.inputs();
        let watches = worker.updates();
        if self.slots.len() != inputs.len() || inputs.len() != watches.len() {
            return Err("Quellen und Aufnahmespuren stimmen nicht überein.".into());
        }
        self.worker = Some(worker);
        for index in 0..self.slots.len() {
            let worker = self.worker.as_mut().unwrap();
            if self.slots[index].retired {
                if let Some(reason) = &self.slots[index].error {
                    worker.source_failed(index, reason.clone());
                }
            } else if let Some(reason) = worker.source_failure(index).map(str::to_owned) {
                self.retire(index, reason);
            }
        }
        // The room has one live camera and one live microphone slot. Use the
        // chosen source (Paul, 25.11.), else the first, as before.
        let pick = |is: &dyn Fn(&Spec) -> bool| {
            self.slots
                .iter()
                .position(|s| !s.retired && is(&s.spec) && s.spec.live_choice())
                .or_else(|| self.slots.iter().position(|s| !s.retired && is(&s.spec)))
        };
        let live_video = pick(&|s: &Spec| s.video().is_some());
        let shared_audio = self
            .slots
            .iter()
            .any(|slot| !slot.retired && matches!(slot.provider, Some(Provider::SharedAudio(..))));
        let live_audio = if shared_audio {
            None
        } else {
            pick(&|s: &Spec| matches!(s, Spec::Audio { .. }))
        };
        for (index, (input, updates)) in inputs.into_iter().zip(watches).enumerate() {
            if self.slots[index].retired {
                continue;
            }
            self.slots[index].writer = Some(updates);
            if let Err(error) = self.attach_source(
                index,
                input,
                (live_video == Some(index)).then_some(camera),
                (live_audio == Some(index)).then_some(audio),
            ) {
                self.retire(index, error);
            }
        }
        self.require_surviving_source()
    }
    fn attach_source(
        &mut self,
        index: usize,
        input: media_take::Input,
        camera: Option<&localtake_native_core::live::Camera>,
        audio: Option<&localtake_native_core::live_audio::Audio>,
    ) -> Result<(), String> {
        let slot = &mut self.slots[index];
        if matches!(slot.provider, Some(Provider::SharedAudio(..))) {
            slot.sends_live = true;
            return Ok(());
        }
        #[cfg(any(target_os = "android", test))]
        if let Spec::AndroidScreen { source, .. } = &slot.spec {
            let media_take::Input::AndroidScreen(input) = input else {
                return Err("Android-Screen-Writerformat stimmt nicht überein.".into());
            };
            let mut live = None;
            // The bounded mailbox may wait without a codec. This permits
            // an explicit first Live opt-in after Prepare/Start as well;
            // no image/encoder is admitted while Video is disabled.
            if let Some(screen) = self.screen_handle.as_ref() {
                let settings = source
                    .settings(self.quality.unwrap())
                    .map_err(|e| e.to_string())?;
                let origin = self.plan.as_ref().unwrap().origin();
                #[cfg(test)]
                let opened = match source.live_codec() {
                    Some(codec) => live_camera::Worker::spawn_screen_test(
                        screen.clone(),
                        settings,
                        origin,
                        codec,
                    ),
                    None => live_camera::Worker::spawn_screen(screen.clone(), settings, origin),
                };
                #[cfg(not(test))]
                let opened = live_camera::Worker::spawn_screen(screen.clone(), settings, origin);
                match opened {
                    Ok((worker, input)) => {
                        self.live_screen = Some(worker);
                        live = Some(input);
                    }
                    Err(reason) => {
                        if let Some(revision) = screen.capture_revision() {
                            screen.failed(revision, &reason);
                        }
                    }
                }
            }
            let (source, updates) = source
                .open_tapped(
                    self.plan.as_ref().unwrap().clone(),
                    self.quality.unwrap(),
                    input,
                    live,
                )
                .map_err(|e| e.to_string())?;
            slot.provider = Some(Provider::AndroidScreen(source, updates));
            return Ok(());
        }
        #[cfg(any(target_os = "macos", test))]
        if let Spec::MacScreen {
            source, settings, ..
        } = &slot.spec
        {
            let media_take::Input::MacScreen(input) = input else {
                return Err("Mac-Screen-Writerformat stimmt nicht überein.".into());
            };
            let (source, updates) = source
                .open(
                    self.plan.as_ref().unwrap().clone(),
                    settings(self.quality.unwrap()),
                    input,
                    self.screen_handle.clone().unwrap_or_default(),
                )
                .map_err(|e| e.to_string())?;
            slot.provider = Some(Provider::MacScreen(source, updates));
            return Ok(());
        }
        #[cfg(windows)]
        if let Spec::Screen { source, .. } = &slot.spec {
            let media_take::Input::Video(input) = input else {
                return Err("Screen-Writerformat stimmt nicht überein.".into());
            };
            let mut live = None;
            if let Some(screen) = self.screen_handle.as_ref().filter(|s| s.state().allowed) {
                match live_camera::Worker::spawn_screen(
                    screen.clone(),
                    source
                        .settings(self.quality.unwrap())
                        .map_err(|e| e.to_string())?,
                    self.plan.as_ref().unwrap().origin(),
                ) {
                    Ok((worker, input)) => {
                        self.live_screen = Some(worker);
                        live = Some(input);
                    }
                    Err(reason) => {
                        if let Some(rev) = screen.capture_revision() {
                            screen.failed(rev, &reason);
                        }
                    }
                }
            }
            let (source, updates) = source
                .open_tapped(
                    self.plan.as_ref().unwrap().clone(),
                    self.quality.unwrap(),
                    input,
                    live,
                )
                .map_err(|e| e.to_string())?;
            slot.provider = Some(Provider::Screen(source, updates));
            return Ok(());
        }
        if let Some(Provider::Audio(source, state)) = &slot.provider {
            if let Some(audio) = audio.filter(|audio| audio.state().allowed) {
                let audio_source::State::Prepared(format) = *state.borrow() else {
                    return Err("Mikrofonformat vor Livebindung nicht vorbereitet.".into());
                };
                match live_audio::Worker::spawn(audio.clone(), format.settings()) {
                    Ok((worker, observer)) => {
                        self.live_audio = Some(worker);
                        slot.sends_live = true;
                        source
                            .observe(Arc::new(observer))
                            .map_err(|e| e.to_string())?;
                    }
                    Err(reason) => {
                        if let Some(rev) = audio.capture_revision() {
                            audio.failed(rev, &reason);
                        }
                    }
                }
            }
            return Ok(());
        }
        let (Some((source, settings)), media_take::Input::Video(input)) =
            (slot.spec.video(), input)
        else {
            return Err("Quellen-/Writerformat stimmt nicht überein.".into());
        };
        let settings = settings(self.quality.unwrap());
        let (source, updates) = source(self.plan.as_ref().unwrap().clone(), settings, input)
            .map_err(|e| e.to_string())?;
        let attached = if let Some(camera) = camera {
            let preview = self
                .preview
                .as_ref()
                .map(|p| p.source(slot.spec.label().into()) as Arc<dyn video_source::Observer>);
            let mut live = None;
            if camera.state().allowed {
                match live_camera::Worker::spawn(camera.clone(), settings) {
                    Ok((worker, input)) => {
                        self.live = Some(worker);
                        slot.sends_live = true;
                        live = Some(input);
                    }
                    Err(reason) => {
                        if let Some(revision) = camera.capture_revision() {
                            camera.failed(revision, &reason);
                        }
                    }
                }
            }
            if preview.is_some() || live.is_some() {
                source
                    .observe(Arc::new(live_camera::Views { preview, live }))
                    .map_err(|e| e.to_string())
            } else {
                Ok(())
            }
        } else {
            // Recorded-only cameras still show in the own source
            // list (display only; the original is unaffected).
            let _ = source.observe(Arc::new(preview::side::Sink::new(slot.spec.label().into())));
            Ok(())
        };
        slot.provider = Some(Provider::Video(source, updates));
        attached
    }
    fn require_surviving_source(&self) -> Result<(), String> {
        if self.slots.iter().any(|slot| !slot.retired) {
            Ok(())
        } else {
            let reason = self.reason();
            Err(if reason.is_empty() {
                "Keine aktive Aufnahmequelle mehr.".into()
            } else {
                reason
            })
        }
    }
    fn prepared(&self) -> bool {
        let mut active = self.slots.iter().filter(|slot| !slot.retired);
        self.worker.is_some()
            && active.clone().next().is_some()
            && active.all(|slot| {
                slot.provider.as_ref().is_some_and(Provider::prepared)
                    && slot
                        .writer
                        .as_ref()
                        .is_some_and(media_take::Updates::prepared)
            })
    }
    fn check_sources_before_start(&mut self, start: &StartedTake) -> Result<(), String> {
        if self.plan.as_ref().map(PreparedTake::token) != Some(start.prepared().token()) {
            return Err(media_take::Error::State.to_string());
        }
        // A Start command can arrive before a queued provider or writer
        // update. Retire those sources before arming any inputs.
        for index in 0..self.slots.len() {
            let slot = &self.slots[index];
            if slot.retired {
                continue;
            }
            let ended = slot
                .provider
                .as_ref()
                .and_then(Provider::ended)
                .or_else(|| slot.writer.as_ref().and_then(media_take::Updates::ended));
            if let Some(reason) = ended {
                self.retire(index, reason);
            }
        }
        self.require_surviving_source()
    }
    fn start(&mut self, start: StartedTake) -> Result<(), String> {
        self.check_sources_before_start(&start)?;
        let worker = self.worker.as_mut().ok_or("Aufnahmewriter fehlt.")?;
        worker.start(start.clone()).map_err(|e| e.to_string())?;
        self.start_sources(start)
    }
    async fn start_recording(&mut self, start: StartedTake) -> Result<(), String> {
        if !start.prepared().resumed() {
            return self.start(start);
        }
        self.check_sources_before_start(&start)?;
        let worker = self.worker.as_mut().ok_or("Aufnahmewriter fehlt.")?;
        worker
            .resume(start.clone())
            .await
            .map_err(|e| e.to_string())?;
        self.start_sources(start)
    }
    fn start_sources(&mut self, start: StartedTake) -> Result<(), String> {
        let inputs = self
            .worker
            .as_ref()
            .ok_or("Aufnahmewriter fehlt.")?
            .inputs();
        for (index, input) in inputs.into_iter().enumerate() {
            let slot = &self.slots[index];
            if slot.retired {
                continue;
            }
            if let Some(reason) = self
                .worker
                .as_ref()
                .unwrap()
                .source_failure(index)
                .map(str::to_owned)
            {
                self.retire(index, reason);
                continue;
            }
            let result = slot
                .provider
                .as_ref()
                .ok_or_else(|| "Aufnahmequelle fehlt.".into())
                .and_then(|provider| provider.start(start.clone(), input));
            if let Err(error) = result {
                self.retire(index, error);
            }
        }
        self.require_surviving_source()
    }
    fn retire(&mut self, index: usize, reason: String) {
        let slot = &mut self.slots[index];
        if slot.retired {
            return;
        }
        slot.retired = true;
        slot.error = Some(reason.clone());
        if let Some(source) = &slot.provider {
            if let Some(error) = source.audio_release_error() {
                self.audio_release_error.get_or_insert(error);
            }
            source.request_close();
        }
        if let Some(worker) = &mut self.worker {
            worker.source_failed(index, reason);
        }
        // Keep the actual source owner. A stuck failed driver must not prevent
        // the actor from signalling healthy sources when Stop/Shutdown arrives.
        slot.writer = None;
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        if slot.spec.is_device() && !slot.removal_requested {
            self.reject_device(index);
            if self.recording {
                self.request_device_close(index, std::time::Instant::now());
            }
        }
    }
    fn enter_recording(&mut self) {
        self.recording = true;
        if cfg!(any(windows, target_os = "macos", target_os = "android", target_os = "ios")) {
            let at = std::time::Instant::now();
            for index in 0..self.slots.len() {
                let slot = &self.slots[index];
                if slot.retired && slot.spec.is_device() && !slot.removal_requested {
                    self.request_device_close(index, at);
                }
            }
        }
    }
    fn remove_absent_devices(&mut self, desired: &[Spec]) -> bool {
        if !cfg!(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))
            || !self.recording
            || self.closing.is_some()
        {
            return false;
        }
        // Omission revokes the slot. A newer choice also revokes a replacement
        // that is still starting, while the established source stays open.
        let at = std::time::Instant::now();
        let mut changed = false;
        for index in 0..self.slots.len() {
            let slot = &self.slots[index];
            let selected = desired.iter().find(|spec| slot.spec.same_device_slot(spec));
            let revoked = selected.is_none();
            #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
            let revoked = revoked
                || slot.replacement.is_some()
                    && selected.is_some_and(|spec| !slot.spec.same_device_choice(spec));
            if slot.spec.is_device() && !slot.retired && revoked {
                changed |= self.request_device_close(index, at);
            }
        }
        changed
    }
    fn request_device_close(&mut self, index: usize, at: std::time::Instant) -> bool {
        let slot = &mut self.slots[index];
        let cutoff = if slot.retired {
            None
        } else {
            let Some(cutoff) = self
                .worker
                .as_ref()
                .and_then(|worker| worker.source_cutoff(index, at).ok())
            else {
                return false;
            };
            Some(cutoff)
        };
        let Some(provider) = slot.provider.take() else {
            return false;
        };
        if matches!(provider, Provider::SharedAudio(..)) {
            slot.sends_live = false;
        }
        slot.removal_requested = true;
        slot.removal_pending = true;
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        slot.replacement.take();
        let removal = Self::close_provider(RemovalSlot::Track(index), provider, cutoff);
        if slot.sends_live {
            slot.sends_live = false;
            let live = match slot.spec {
                Spec::Audio { .. } => self.live_audio.take().map(RetiringLive::Audio),
                Spec::Video { .. } => self.live.take().map(RetiringLive::Camera),
                #[cfg(any(target_os = "ios", test))]
                Spec::IosCamera { .. } => self.live.take().map(RetiringLive::Camera),
                #[cfg(any(target_os = "macos", test))]
                Spec::MacCamera { .. } => self.live.take().map(RetiringLive::Camera),
                _ => None,
            };
            if let Some(live) = live {
                live.request_close();
                self.retiring_live.push(live);
            }
        }
        self.removals.push(removal);
        true
    }
    fn close_provider(
        slot: RemovalSlot,
        mut provider: Provider,
        cutoff: Option<StoppedTake>,
    ) -> Removal {
        let room_audio = matches!(provider, Provider::SharedAudio(_, None));
        let stop_result = match (&provider, &cutoff) {
            (Provider::SharedAudio(source, owner), Some(cutoff)) => {
                if let Some(owner) = owner {
                    owner.request_live_close();
                }
                source.stop(cutoff)
            }
            _ => {
                provider.request_close();
                Ok(())
            }
        };
        Box::pin(async move {
            let closed = provider.close().await;
            let result = match closed {
                Err(error) if error.audio_blocker().is_some() => Err(error),
                closed => stop_result.map_err(CloseError::Audio).and(closed),
            };
            RemovedSource {
                slot,
                cutoff,
                result,
                room_audio,
            }
        })
    }
    fn complete_removal(&mut self, removed: RemovedSource) {
        if let Err(error) = &removed.result
            && let Some(blocker) = error.audio_blocker()
        {
            self.audio_release_error.get_or_insert(blocker);
        }
        let index = match removed.slot {
            RemovalSlot::Track(index) => index,
            RemovalSlot::Unprepared(index) => {
                let slot = &mut self.unprepared[index];
                slot.removal_pending = false;
                if let Err(error) = removed.result
                    && let Some(reason) = &mut slot.error
                {
                    let message = error.message();
                    if !reason.contains(&message) {
                        reason.push(' ');
                        reason.push_str(&message);
                    }
                }
                return;
            }
        };
        self.slots[index].removal_pending = false;
        if let Err(error) = removed.result {
            self.retire(index, error.message());
        } else if let Some(cutoff) = removed.cutoff
            && let Some(worker) = &mut self.worker
            && let Err(error) = worker.stop_source(index, cutoff)
        {
            self.retire(index, error.to_string());
        }
    }
    fn reason(&self) -> String {
        let reasons = self.slots
            .iter()
            .chain(&self.unprepared)
            .filter_map(|s| s.error.as_ref().map(|e| format!("{}: {e}", s.spec.label())))
            .chain(self.additions.reason());
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        let reasons = reasons.chain(self.slots.iter().filter_map(|slot| {
            slot.replacement
                .as_ref()
                .map(|_| format!("{}: Ersatzgerät läuft an …", slot.spec.label()))
        }));
        reasons.collect::<Vec<_>>().join(" ")
    }
    fn recording_snapshot(&mut self) -> RecorderSnapshot {
        let plan = self.plan.as_ref().unwrap();
        let mut snapshot = current(plan, Phase::Recording);
        let mut active = self.slots.iter().filter(|s| !s.removal_requested);
        let has_active = active.clone().next().is_some();
        snapshot.source_ready = has_active && active.clone().all(|s| !s.retired);
        snapshot.reason = self.reason();
        snapshot.camera_gap_since = self.additions.camera_gap_since();
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        {
            snapshot.previous_camera_id = self.additions.previous_camera_id();
        }
        if !has_active {
            snapshot.reason = format!("Keine aktive Aufnahmequelle mehr. {}", snapshot.reason);
        } else if active.all(|s| s.retired) {
            snapshot.reason = format!(
                "Alle Quellen beendet. Gemeinsame Aufnahme stoppen. {}",
                snapshot.reason
            );
        }
        let sources = self
            .worker
            .as_ref()
            .map(|w| w.statuses())
            .unwrap_or_default();
        if let Some(budget) = &mut self.storage_budget {
            budget.refresh(&sources);
            if !budget.text.is_empty() {
                if !snapshot.reason.is_empty() {
                    snapshot.reason.push(' ');
                }
                snapshot.reason.push_str(&budget.text);
            }
        }
        snapshot.status = Some(TakeStatus {
            recording_id: plan.recording_id(),
            state: SourceState::Recording,
            sources,
        });
        snapshot
    }
    fn take_live_microphone(
        &mut self,
        stop: &StoppedTake,
        desired: &[Spec],
    ) -> Option<Box<IdleAudio>> {
        if self.closing.is_some() || self.audio_release_error.is_some() {
            return None;
        }
        let worker = self.worker.as_ref()?;
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if slot.retired || slot.removal_requested || !slot.sends_live {
                continue;
            }
            if let Some(Provider::SharedAudio(_, owner)) = &mut slot.provider
                && owner
                    .as_ref()
                    .is_some_and(|owner| owner.can_keep_live(desired))
                && worker.group_stop_for_source(index, stop).is_ok()
            {
                return owner.take();
            }
        }
        None
    }
    async fn finish(
        &mut self,
        updates: &watch::Sender<RecorderSnapshot>,
        stop: Option<StoppedTake>,
        reason: String,
        available: bool,
    ) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let end = self.closing.get_or_insert(Finish {
            stop,
            reason,
            available,
        });
        let (stop, mut reason, mut available) =
            (end.stop.clone(), end.reason.clone(), end.available);
        self.additions.cancel();
        #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
        if let Some(camera_issue) = self.finish_camera_gap(stop.as_ref()) {
            if !reason.is_empty() {
                reason.push(' ');
            }
            reason.push_str(camera_issue);
        }
        let mut finalizing = current(&plan, Phase::Finalizing);
        finalizing.source_ready = false;
        finalizing.status = Some(TakeStatus {
            recording_id: plan.recording_id(),
            state: SourceState::Finalizing,
            sources: vec![],
        });
        updates.send_replace(finalizing);
        let mut stop_errors = Vec::new();
        for (index, slot) in self.slots.iter().enumerate() {
            if let Some(s) = &slot.provider {
                if slot.retired {
                    s.request_close();
                } else {
                    let result = if let (Provider::SharedAudio(..), Some(stop)) = (s, &stop) {
                        self.worker
                            .as_ref()
                            .ok_or(media_take::Error::State)
                            .and_then(|worker| worker.group_stop_for_source(index, stop))
                            .map_err(|error| error.to_string())
                            .and_then(|stop| s.finish(Some(stop)))
                    } else {
                        s.finish(stop.clone())
                    };
                    if let Err(error) = result {
                        stop_errors.push((index, error));
                    }
                }
            }
            if slot.provider.is_none() {
                slot.spec.request_room_close();
            }
        }
        for (index, error) in stop_errors {
            self.retire(index, error);
        }
        if let Some(live) = &self.live {
            live.request_close();
        }
        if let Some(live) = &self.live_screen {
            live.request_close();
        }
        if let Some(live) = &self.live_audio {
            live.request_close();
        }
        self.finish_addition().await;
        for index in 0..self.slots.len() {
            if self.slots[index].removal_requested {
                continue;
            }
            let result = match &mut self.slots[index].provider {
                Some(s) => s.close().await,
                None => self.slots[index].spec.close_unopened().await,
            };
            if let Err(error) = result {
                if let Some(error) = error.audio_blocker() {
                    self.audio_release_error.get_or_insert(error);
                }
                self.retire(index, error.message());
            }
        }
        while !self.removals.is_empty() {
            let (index, result) = removed_source(&mut self.removals).await;
            drop(self.removals.swap_remove(index));
            self.complete_removal(result);
        }
        // Pending preparation remains owned while awaited; cancellation/Drop
        // still joins the native writers and never detaches a preparation task.
        if let Some(pending) = self.pending.take() {
            match pending.await {
                Ok(worker) => self.worker = Some(worker),
                Err(e) => {
                    available = false;
                    if !reason.is_empty() {
                        reason.push(' ');
                    }
                    reason.push_str(&e.to_string());
                }
            }
        }
        if !self.unprepared.is_empty() || self.slots.iter().any(|s| s.retired) {
            available = false;
        }
        let detail = self.reason();
        if !detail.is_empty() && !reason.contains(&detail) {
            if !reason.is_empty() {
                reason.push(' ');
            }
            reason.push_str(&detail);
        }
        if self
            .slots
            .iter()
            .chain(&self.unprepared)
            .any(|slot| matches!(slot.spec, Spec::Audio { .. }))
        {
            if let Some(error) = self.audio_release_error {
                let message = error.to_string();
                if !reason.contains(&message) {
                    if !reason.is_empty() {
                        reason.push(' ');
                    }
                    reason.push_str(&message);
                }
            }
        }
        let mut sources = vec![];
        let report = if let Some(worker) = &mut self.worker {
            Self::record_unprepared(worker, &self.unprepared);
            match worker.close(stop).await {
                Ok(r) => {
                    sources = worker.statuses();
                    Some(r)
                }
                Err(e) => {
                    available = false;
                    if !reason.is_empty() {
                        reason.push(' ');
                    }
                    reason.push_str(&e.to_string());
                    None
                }
            }
        } else {
            None
        };
        // Live owns no original file. Persist originals after capture joins,
        // then retain this room owner until the live encoder really exits.
        if let Some(live) = &mut self.live {
            live.close().await;
        }
        self.live.take();
        if let Some(live) = &mut self.live_screen {
            live.close().await;
        }
        if let Some(live) = &mut self.live_audio {
            live.close().await;
        }
        self.live_audio.take();
        self.live_screen.take();
        for live in &mut self.retiring_live {
            live.close().await;
        }
        self.retiring_live.clear();
        let complete = report.as_ref().is_some_and(|r| r.complete);
        let state = if complete {
            SourceState::Saved
        } else if report.as_ref().is_some_and(|r| !r.segments.is_empty()) {
            SourceState::Partial
        } else {
            SourceState::Failed
        };
        if !complete && reason.is_empty() {
            reason = "Aufnahme unvollständig. Gesicherten Teilbestand prüfen.".into();
        }
        // Sources first, preparation future second, writers last, also on Drop.
        let mut active = self.slots.iter().filter(|s| !s.removal_requested);
        available &= active.clone().next().is_some() && active.all(|s| s.spec.source_ready());
        self.slots.clear();
        self.unprepared.clear();
        self.additions = added_devices::Additions::default();
        self.worker.take();
        self.plan.take();
        self.quality = None;
        self.acknowledged = false;
        self.recording = false;
        self.closing = None;
        updates.send_replace(RecorderSnapshot {
            phase: Phase::Finished,
            source_ready: available,
            recording_id: Some(plan.recording_id()),
            token: Some(plan.token()),
            reason,
            status: Some(TakeStatus {
                recording_id: plan.recording_id(),
                state,
                sources,
            }),
            ..Default::default()
        });
    }
    fn record_unprepared(worker: &mut media_take::Take, slots: &[Slot]) {
        for slot in slots {
            if let Some(reason) = &slot.error {
                worker.record_issue(format!("{}: {reason}", slot.spec.label()));
            }
        }
    }
}
impl Drop for Take {
    fn drop(&mut self) {
        self.additions.cancel();
        for slot in &self.slots {
            if let Some(source) = &slot.provider {
                source.request_close();
            }
            if slot.provider.is_none() {
                slot.spec.request_room_close();
            }
        }
        if let Some(live) = &self.live {
            live.request_close();
        }
        if let Some(live) = &self.live_screen {
            live.request_close();
        }
        if let Some(live) = &self.live_audio {
            live.request_close();
        }
        self.slots.clear();
        self.removals.clear();
        self.additions = added_devices::Additions::default();
        self.pending.take();
        if let Some(worker) = &mut self.worker {
            Self::record_unprepared(worker, &self.unprepared);
            worker.request_close(self.closing.as_ref().and_then(|e| e.stop.clone()));
        }
        self.worker.take();
        self.live.take();
        self.live_audio.take();
        self.live_screen.take();
    }
}
async fn removed_source(removals: &mut [Removal]) -> (usize, RemovedSource) {
    poll_fn(|cx| {
        for (index, removal) in removals.iter_mut().enumerate() {
            if let Poll::Ready(result) = removal.as_mut().poll(cx) {
                return Poll::Ready((index, result));
            }
        }
        Poll::Pending
    })
    .await
}
async fn changed(slots: &mut [Slot]) -> (usize, bool, bool) {
    type Event<'a> = Pin<Box<dyn Future<Output = (usize, bool, bool)> + Send + 'a>>;
    let mut events: Vec<Event<'_>> = Vec::new();
    for (index, slot) in slots.iter_mut().enumerate().filter(|(_, s)| !s.retired) {
        if let Some(s) = &mut slot.provider {
            events.push(Box::pin(async move { (index, true, s.changed().await) }));
        }
        if let Some(s) = &mut slot.writer {
            events.push(Box::pin(async move { (index, false, s.changed().await) }));
        }
    }
    poll_fn(move |cx| {
        for event in &mut events {
            if let Poll::Ready(r) = event.as_mut().poll(cx) {
                return Poll::Ready(r);
            }
        }
        Poll::Pending
    })
    .await
}
#[allow(dead_code)] // Fixed-source fixtures; the application subscribes to choices.
pub(crate) async fn run(
    scope: Scope,
    io: recording::Io,
    specs: Vec<Spec>,
    preview: Option<preview::Hub>,
) {
    run_with_sources(scope, io, specs, preview, None).await;
}
fn same_layout(a: &[Spec], b: &[Spec]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| std::mem::discriminant(a) == std::mem::discriminant(b))
}
#[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
fn same_fixed_sources(a: &[Spec], b: &[Spec]) -> bool {
    fn fixed(specs: &[Spec]) -> impl Iterator<Item = std::mem::Discriminant<Spec>> + '_ {
        specs
            .iter()
            .filter(|spec| spec.device_id().is_none())
            .map(std::mem::discriminant)
    }
    fixed(a).eq(fixed(b))
}
fn compatible_layout(original: &[Spec], desired: &[Spec]) -> bool {
    if desired.len() > media_take::MAX_TRACKS {
        return false;
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios", test))]
    if same_fixed_sources(original, desired) {
        return true;
    }
    same_layout(original, desired)
}
struct SourcePlan {
    layout: Vec<Spec>,
    applied: Arc<Vec<Spec>>,
    desired: Arc<Vec<Spec>>,
    changes: Option<watch::Receiver<Arc<Vec<Spec>>>>,
}
#[cfg(any(target_os = "macos", target_os = "android", test))]
impl Drop for SourcePlan {
    fn drop(&mut self) {
        // Disconnect/cancellation also releases an armed pick for which writer
        // preparation never reached Source::open. SDK release stays on Main.
        let latest = self.changes.as_ref().map(|s| s.borrow().clone());
        for spec in self
            .layout
            .iter()
            .chain(self.applied.iter())
            .chain(self.desired.iter())
            .chain(latest.iter().flat_map(|s| s.iter()))
        {
            spec.request_room_close();
        }
    }
}
impl SourcePlan {
    async fn close(&self) {
        #[cfg(any(target_os = "macos", target_os = "android", test))]
        {
            let latest = self.changes.as_ref().map(|s| s.borrow().clone());
            let specs: Vec<_> = self
                .layout
                .iter()
                .chain(self.applied.iter())
                .chain(self.desired.iter())
                .chain(latest.iter().flat_map(|s| s.iter()))
                .collect();
            for source in &specs {
                source.request_room_close();
            }
            for source in specs {
                source.close_room().await;
            }
        }
    }
    fn new(layout: Vec<Spec>, changes: Option<watch::Receiver<Arc<Vec<Spec>>>>) -> Option<Self> {
        let applied = changes
            .as_ref()
            .map(|s| s.borrow().clone())
            .unwrap_or_else(|| Arc::new(layout.clone()));
        compatible_layout(&layout, &applied).then(|| Self {
            layout,
            desired: applied.clone(),
            applied,
            changes,
        })
    }
    fn pin(&mut self) -> Option<Arc<Vec<Spec>>> {
        if let Some(s) = &self.changes {
            self.desired = s.borrow().clone();
        }
        // Windows can restage the whole layout. Selected devices can change while
        // the rest of the room's selection remains pinned.
        let restaged = cfg!(windows) && self.desired.len() <= media_take::MAX_TRACKS;
        (restaged || compatible_layout(&self.layout, &self.desired)).then(|| self.desired.clone())
    }
    fn current(&self) -> bool {
        self.changes
            .as_ref()
            .is_none_or(|s| Arc::ptr_eq(&s.borrow(), &self.applied))
    }
    fn current_audio(&self) -> bool {
        self.changes
            .as_ref()
            .is_none_or(|s| IdleAudio::same_selection(&self.applied, &s.borrow()))
    }
    async fn changed(&mut self) {
        let Some(changes) = &mut self.changes else {
            return std::future::pending().await;
        };
        let open = changes.changed().await.is_ok();
        self.desired = changes.borrow().clone();
        if !open {
            self.changes = None;
        }
    }
    async fn reconcile_idle(
        &mut self,
        audio: &mut IdleAudio,
        video: &mut IdleVideo,
        screen: &mut IdleScreen,
        preview: Option<preview::Hub>,
        updates: &watch::Sender<RecorderSnapshot>,
        eligible: impl Fn() -> bool,
    ) -> bool {
        let Some(desired) = self.pin() else {
            return false;
        };
        if Arc::ptr_eq(&desired, &self.applied) && audio.matches_selection(&desired) {
            return true;
        }
        // Retire changed inputs before joining them. A camera-only update
        // keeps the selected microphone and its live encoder open.
        let mut audio_closed = !audio.matches_selection(&desired);
        if audio_closed {
            audio.request_close();
        }
        video.request_close();
        screen.request_close();
        tokio::join!(
            async {
                if audio_closed {
                    audio.close().await;
                }
            },
            video.close(),
            screen.close()
        );
        if !eligible() {
            return false;
        }
        let Some(mut latest) = self.pin() else {
            return false;
        };
        if !audio_closed && !audio.matches_selection(&latest) {
            // The microphone choice can change while the video owner joins.
            audio.close().await;
            audio_closed = true;
            if !eligible() {
                return false;
            }
            let Some(desired) = self.pin() else {
                return false;
            };
            latest = desired;
        }
        self.applied = latest;
        if audio_closed {
            audio.reconfigure(&self.applied);
        }
        *video = IdleVideo::new(&self.applied, preview);
        *screen = IdleScreen::new(&self.applied);
        // Explicit replacement/reconfirmation permits another preparation
        // after source failure. Preserve the old take/status/reason and files;
        // actual format/storage readiness is checked again by that preparation.
        updates.send_modify(|snapshot| {
            let blocked = audio.reuse_error().filter(|_| {
                self.applied
                    .iter()
                    .any(|spec| matches!(spec, Spec::Audio { .. }))
            });
            snapshot.source_ready = blocked.is_none()
                && !self.applied.is_empty()
                && self.applied.iter().all(Spec::source_ready);
            if let Some(error) = blocked {
                let reason = error.to_string();
                if !snapshot.reason.contains(&reason) {
                    if !snapshot.reason.is_empty() {
                        snapshot.reason.push(' ');
                    }
                    snapshot.reason.push_str(&reason);
                }
            }
        });
        true
    }
}
pub(crate) async fn run_with_sources(
    scope: Scope,
    mut io: recording::Io,
    specs: Vec<Spec>,
    preview: Option<preview::Hub>,
    sources: Option<watch::Receiver<Arc<Vec<Spec>>>>,
) {
    if specs.is_empty() || specs.len() > media_take::MAX_TRACKS {
        io.updates.send_replace(RecorderSnapshot {
            reason: "Keine freigegebene Kamera oder kein freigegebenes Mikrofon für diesen Raum."
                .into(),
            ..Default::default()
        });
        let _ = io.shutdown.wait_for(|s| *s).await;
        return;
    }
    let Some(mut sources) = SourcePlan::new(specs, sources) else {
        return;
    };
    io.updates.send_replace(RecorderSnapshot {
        phase: Phase::Idle,
        source_ready: sources.applied.iter().all(Spec::source_ready),
        ..Default::default()
    });
    let mut take = Take::default();
    take.preview = preview.clone();
    take.screen_handle = Some(scope.screen.clone());
    let mut preview_changes = preview.as_ref().map(preview::Hub::input_updates);
    let mut idle_audio = IdleAudio::new(&sources.applied);
    let mut idle_video = IdleVideo::new(&sources.applied, preview.clone());
    let mut idle_screen = IdleScreen::new(&sources.applied);
    let mut screen_changes = scope.screen.updates();
    let mut audio_changes = scope.audio.updates();
    let mut camera_changes = scope.camera.updates();
    // Specs the live-only screen of a running take was built from.
    let mut take_screen_specs: Option<Arc<Vec<Spec>>> = None;
    loop {
        if let Some(error) = take.audio_release_error {
            idle_audio.block_reuse(error);
        }
        let idle = take.plan.is_none();
        // Paul 01.12.: a screen chosen while a take without a screen runs goes
        // live at once (as in the browser). The take keeps its pinned tracks;
        // the next preparation pins the screen as an original.
        let take_screen_live = cfg!(windows)
            && !idle
            && !sources.applied.iter().any(Spec::is_screen)
            && match sources.pin() {
                Some(desired) if desired.iter().any(Spec::is_screen) => {
                    if take_screen_specs
                        .as_ref()
                        .is_none_or(|built| !Arc::ptr_eq(built, &desired))
                    {
                        idle_screen.request_close();
                        idle_screen.close().await;
                        idle_screen = IdleScreen::new(&desired);
                        take_screen_specs = Some(desired);
                    }
                    true
                }
                _ => false,
            };
        if !take_screen_live && take_screen_specs.take().is_some() {
            idle_screen.request_close();
            idle_screen.close().await;
            idle_screen = IdleScreen::new(&sources.applied);
        }
        if idle
            && !sources
                .reconcile_idle(
                    &mut idle_audio,
                    &mut idle_video,
                    &mut idle_screen,
                    preview.clone(),
                    &io.updates,
                    || !*io.shutdown.borrow() && !io.commands.is_closed(),
                )
                .await
        {
            break;
        }
        tokio::join!(
            idle_screen.reconcile(scope.origin, &scope.screen, || (take_screen_live
                || idle && sources.current())
                && !*io.shutdown.borrow()
                && !io.commands.is_closed()),
            idle_audio.reconcile(scope.origin, &scope.audio, || idle
                && !*io.shutdown.borrow()
                && !io.commands.is_closed()
                && sources.current_audio()),
            idle_video.reconcile(scope.origin, &scope.camera, || idle
                && !*io.shutdown.borrow()
                && !io.commands.is_closed()
                && sources.current()),
        );
        if let Err(e) = take.advance(&scope) {
            take.finish(&io.updates, None, e, false).await;
        }
        let camera_status_at = take.additions.camera_gap_since().map(|since| {
            since + std::time::Duration::from_secs(since.elapsed().as_secs() + 1)
        });
        tokio::select! {biased;
            _=async{let _=io.shutdown.wait_for(|s|*s).await;}=>{
                idle_audio.request_close();
                idle_video.request_close();
                idle_screen.request_close();
                take.finish(&io.updates,None,"Raum wird geschlossen.".into(),false).await;
                tokio::join!(idle_audio.close(),idle_video.close(),idle_screen.close());
                sources.close().await;
                return;
            }
            command=io.commands.recv()=>match command {
                Some(recording::Input::Prepare{plan,quality})=>{
                    if take.plan.is_some() || plan.room_id()!=scope.room_id || plan.participant_id()!=scope.participant_id || plan.origin()!=scope.origin {break;}
                    // Original capability is separate from live consent. A
                    // rejected preparation must not stop the live-only owner.
                    if scope.archive.is_none() {
                        io.updates.send_modify(|s|s.reason="Originalablage nicht verfügbar.".into());
                        continue;
                    }
                    // Pin the next take at command admission, before any join.
                    // Replacements during preparation belong to a later take.
                    let Some(prepared_sources)=sources.pin() else {break;};
                    if prepared_sources.is_empty() {
                        let mut rejected=current(&plan,Phase::Finished);
                        rejected.source_ready=false;
                        rejected.reason="Keine Aufnahmequellen ausgewählt.".into();
                        rejected.status=Some(TakeStatus{recording_id:plan.recording_id(),state:SourceState::Failed,sources:vec![]});
                        io.updates.send_replace(rejected);
                        continue;
                    }
                    let before_prepare=io.updates.borrow().clone();
                    io.updates.send_replace(current(&plan,Phase::Preparing));
                    let shared_audio = if idle_audio.reuse_error().or(take.audio_release_error).is_none() {
                        idle_audio.reserve_original(&prepared_sources, &plan, &scope.audio)
                    } else {
                        None
                    };
                    let keep_audio = shared_audio.is_some();
                    if !keep_audio { idle_audio.request_close(); }
                    idle_video.request_close();
                    idle_screen.request_close();
                    tokio::join!(
                        idle_screen.reconcile(scope.origin,&scope.screen,||false),
                        async {
                            if !keep_audio { idle_audio.reconcile(scope.origin,&scope.audio,||false).await; }
                        },
                        idle_video.reconcile(scope.origin,&scope.camera,||false),
                    );
                    if *io.shutdown.borrow() || io.commands.is_closed() { break; }
                    if let Some(error)=idle_audio.reuse_error().or(take.audio_release_error) {
                        take.audio_release_error.get_or_insert(error);
                        if prepared_sources.iter().all(|spec| matches!(spec, Spec::Audio { .. })) {
                            let mut rejected=current(&plan,Phase::Finished);
                            rejected.source_ready=false;
                            rejected.reason=error.to_string();
                            rejected.status=Some(TakeStatus{recording_id:plan.recording_id(),state:SourceState::Failed,sources:vec![]});
                            if before_prepare.recording_id==Some(plan.recording_id()) {
                                rejected.status=before_prepare.status;
                                if before_prepare.reason.contains(&rejected.reason) {
                                    rejected.reason=before_prepare.reason;
                                } else if !before_prepare.reason.is_empty() {
                                    rejected.reason=format!("{} {}",before_prepare.reason,rejected.reason);
                                }
                            }
                            io.updates.send_replace(rejected);
                            continue;
                        }
                    }
                    sources.applied=prepared_sources;
                    if !keep_audio { idle_audio.reconfigure(&sources.applied); }
                    idle_video=IdleVideo::new(&sources.applied,preview.clone());
                    idle_screen=IdleScreen::new(&sources.applied);
                    match take.begin(plan,quality,&sources.applied,shared_audio) {
                        Ok(()) => io.updates.send_modify(|snapshot| snapshot.reason = take.reason()),
                        Err(e) => take.finish(&io.updates,None,e,false).await,
                    }
                }
                Some(recording::Input::Start(start))=>{
                    if !take.acknowledged || take.plan.as_ref().map(PreparedTake::token)!=Some(start.prepared().token()){break;}
                    let result=take.start_recording(start).await;
                    if let Err(e)=result {take.finish(&io.updates,None,e,false).await;continue;}
                    take.enter_recording();
                    take.remove_absent_devices(&sources.desired);
                    take.queue_addition(&sources.desired, &scope);
                    io.updates.send_replace(take.recording_snapshot());
                }
                Some(recording::Input::Stop(stop))=>{
                    let revision = scope.audio.capture_revision();
                    let microphone = revision.and_then(|_| {
                        sources.pin().and_then(|desired| take.take_live_microphone(&stop, &desired))
                    });
                    take.finish(&io.updates,Some(stop),String::new(),true).await;
                    if let (Some(mut microphone), Some(revision)) = (microphone, revision) {
                        idle_audio.close().await;
                        let blocker = idle_audio.reuse_error().or(take.audio_release_error);
                        if blocker.is_none() && !*io.shutdown.borrow() && !io.commands.is_closed()
                            && scope.audio.capture_revision() == Some(revision)
                            && sources.pin().is_some_and(|desired| microphone.can_keep_live(&desired))
                        {
                            microphone.keep_live_at(revision);
                            idle_audio = *microphone;
                        } else {
                            microphone.close().await;
                            if let Some(error) = microphone.reuse_error() {
                                idle_audio.block_reuse(error);
                            }
                        }
                    }
                }
                Some(recording::Input::Clock(sample))=>{
                    if take.recording && take.closing.is_none() {
                        if let Some(worker)=&take.worker { let _=worker.observe_clock(sample); }
                    }
                }
                Some(recording::Input::Interrupt(reason))=>take.finish(&io.updates,None,reason,true).await,
                None=>break,
            },
            _=audio_changes.changed()=>{},
            _=camera_changes.changed()=>{},
            _=screen_changes.changed()=>{},
            _=idle_screen.changed()=>idle_screen.advance().await,
            _=sources.changed()=>{
                let removed = take.remove_absent_devices(&sources.desired);
                let added = take.queue_addition(&sources.desired, &scope);
                if removed || added {
                    io.updates.send_replace(take.recording_snapshot());
                }
            },
            _=async {match &mut preview_changes {Some(changes)=>{let _=changes.changed().await;},None=>std::future::pending().await}}=>{},
            open=idle_audio.changed()=>idle_audio.advance(&scope.audio,open).await,
            open=idle_video.changed()=>idle_video.advance(&scope.camera,open).await,
            ready=async{match &mut take.pending{Some(p)=>p.as_mut().await,None=>std::future::pending().await}}=>{
                take.pending.take();
                let result=ready.map_err(|e|e.to_string()).and_then(|w|take.attach(w,&scope.camera,&scope.audio));
                if let Err(e)=result{take.finish(&io.updates,None,e,false).await;}
            }
            (index, mut removed)=removed_source(&mut take.removals)=>{
                drop(take.removals.swap_remove(index));
                if removed.room_audio {
                    // Keep the removal pending until its former room owner has
                    // joined, while allowing healthy sources to receive Stop.
                    let mut owner = std::mem::replace(&mut idle_audio, IdleAudio::new(&sources.applied));
                    owner.request_close();
                    removed.room_audio = false;
                    take.removals.push(Box::pin(async move {
                        owner.close().await;
                        if let Some(error) = owner.reuse_error() {
                            removed.result = Err(CloseError::Audio(error));
                        }
                        removed
                    }));
                    continue;
                }
                take.complete_removal(removed);
                if take.recording {
                    take.queue_addition(&sources.desired, &scope);
                    io.updates.send_replace(take.recording_snapshot());
                } else {
                    io.updates.send_modify(|snapshot| snapshot.reason = take.reason());
                }
            }
            outcome=take.additions.changed()=>{
                take.complete_addition(outcome, Some(&scope));
                take.queue_addition(&sources.desired, &scope);
                io.updates.send_replace(take.recording_snapshot());
            }
            _=async{
                match camera_status_at {
                    Some(at) => tokio::time::sleep_until(at.into()).await,
                    None => std::future::pending().await,
                }
            }=>{
                io.updates.send_replace(take.recording_snapshot());
            }
            (index,source,live)=changed(&mut take.slots)=>{
                let failed=if !live {Some("Quellen-/Writerkanal vorzeitig beendet.".into())}
                    else if source{take.slots[index].provider.as_ref().and_then(Provider::ended)}
                    else{take.slots[index].writer.as_ref().and_then(media_take::Updates::ended)};
                if take.slots[index].removal_requested {
                    if failed.is_some(){take.slots[index].writer=None;}
                    io.updates.send_replace(take.recording_snapshot());
                }else if let Some(reason)=failed {
                    take.retire(index,reason.clone());
                    if take.recording {
                        io.updates.send_replace(take.recording_snapshot());
                    } else if take.slots.iter().all(|slot| slot.retired) {
                        take.finish(&io.updates,None,reason,false).await;
                    } else {
                        io.updates.send_modify(|snapshot| snapshot.reason = take.reason());
                    }
                }else if take.recording{
                    take.advance_replacement(index, &sources.desired, &scope);
                    io.updates.send_replace(take.recording_snapshot());
                }
            }
        }
        if !take.acknowledged && take.prepared() {
            take.acknowledged = true;
            let mut snapshot = current(take.plan.as_ref().unwrap(), Phase::Prepared);
            snapshot.reason = take.reason();
            if let Some(budget) = &take.storage_budget {
                if !snapshot.reason.is_empty() {
                    snapshot.reason.push(' ');
                }
                snapshot.reason.push_str(&budget.text);
            }
            io.updates.send_replace(snapshot);
        }
    }
    idle_audio.request_close();
    idle_video.request_close();
    idle_screen.request_close();
    take.finish(&io.updates, None, "Recorderauftrag beendet.".into(), false)
        .await;
    tokio::join!(idle_audio.close(), idle_video.close(), idle_screen.close());
    sources.close().await;
}

#[cfg(all(windows, test))]
#[path = "../../../tests/windows-screen-live/producer_tests.rs"]
mod screen_live_tests;
#[cfg(all(windows, test))]
#[path = "../../../tests/windows-screen-source/recorder_tests.rs"]
mod screen_tests;
#[cfg(all(windows, test))]
#[path = "../../../tests/windows-session-close/recorder.rs"]
pub(crate) mod session_close_probe;
#[cfg(test)]
#[path = "media_recorder_tests.rs"]
mod tests;
