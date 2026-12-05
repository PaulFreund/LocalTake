//! Private typed original input on the existing video/encoded-store workers.
//! The producer must supply measured presentation intervals and retire its SDK
//! owner before source_done; this guard is not an SDK retirement certificate.
use super::*;
use crate::macos_screen::stream::{
    Info,
    original::{OriginalCopy, OriginalFrame},
};
mod mux;
pub(super) use mux::Mux;
use std::sync::Weak;
pub(crate) const MARKER: &str = "sck-bgra-srgb-to-bt709-limited-nv12-v1";
pub(crate) const UUID: [u8; 16] = [
    0xf0, 0xe0, 0x3c, 0x3d, 0x9a, 0xbd, 0x4e, 0x73, 0x8f, 0x37, 0x15, 0x50, 0x71, 0, 0, 2,
];

#[derive(Clone, Copy)]
pub(super) struct Config {
    pub(super) settings: Settings,
    pub(super) revision: u64,
}
impl Config {
    pub(super) fn from_track(t: &Track, settings: Settings) -> Option<Self> {
        if t.kind != localtake_native_core::originals::Kind::Screen
            || t.settings.get("nativeMacScreenInput")?.as_str()? != MARKER
        {
            return None;
        }
        let revision = t.settings.get("nativeMacScreenConsentRevision")?.as_u64()?;
        (revision > 0).then_some(Self { settings, revision })
    }
}
pub(super) struct Picture {
    pub(super) image: Arc<OriginalCopy>,
    pub(super) held: bool,
}
pub(crate) struct Source {
    input: Input,
    config: Config,
    previous: Option<Info>,
    previous_image: Weak<OriginalCopy>,
    end: Option<u64>,
    done: bool,
}
impl Input {
    /// Existing main-thread source servicing can notice asynchronous writer
    /// failure even on a static screen. No new poller or source thread.
    pub(crate) fn macos_screen_source_error(&self) -> Option<Error> {
        let Ok(q) = self.mailbox.queue.lock() else {
            return Some(Error::State);
        };
        q.fault.or_else(|| {
            (q.closing || q.admission == Admission::Closed).then_some(Error::Interrupted)
        })
    }
    pub(crate) fn bind_macos_screen_source(
        &self,
        plan: &PreparedTake,
        settings: Settings,
        revision: u64,
    ) -> Result<Source> {
        let config = self.mailbox.mac_screen.ok_or(Error::Input)?;
        let mut q = self.mailbox.queue.lock().unwrap();
        if config.settings != settings
            || config.revision != revision
            || revision == 0
            || self.mailbox.token != plan.token()
            || self.mailbox.origin != plan.origin()
            || q.admission != Admission::Prepared
            || q.closing
            || q.fault.is_some()
            || q.mac_screen_bound
            || q.original_mute.is_some()
        {
            return Err(Error::Input);
        }
        q.mac_screen_bound = true;
        q.mac_screen_open = true;
        Ok(Source {
            input: self.clone(),
            config,
            previous: None,
            previous_image: Weak::new(),
            end: None,
            done: false,
        })
    }
}
impl Source {
    /// Called on an original consumer thread, never directly in an SDK callback.
    pub(crate) fn frame(&mut self, frame: &OriginalFrame<'_>, duration: u32) -> Result<()> {
        let result = self.push(frame, duration);
        if let Err(error) = result {
            self.input.fail(error);
        }
        result
    }
    /// Consumes the same immutable qualified proof without another pixel copy.
    pub(crate) fn frame_copy(&mut self, image: OriginalCopy, duration: u32) -> Result<()> {
        let result = self.push_copy(image, duration);
        if let Err(error) = result {
            self.input.fail(error);
        }
        result
    }
    fn push(&mut self, frame: &OriginalFrame<'_>, duration: u32) -> Result<()> {
        if self.done
            || frame.settings() != self.config.settings
            || frame.consent_revision() != self.config.revision
            || !(1..=1_000_000).contains(&duration)
        {
            return Err(Error::Input);
        }
        let image = OriginalCopy::new(frame).map_err(|e| match e {
            crate::macos_screen::Error::Limit => Error::Capacity,
            _ => Error::Input,
        })?;
        self.push_copy(image, duration)
    }
    fn push_copy(&mut self, image: OriginalCopy, duration: u32) -> Result<()> {
        let at = image.info().presentation_us();
        self.push_presentation(Arc::new(image), at, duration, None)
    }
    /// A held presentation keeps the exact same immutable acquisition proof.
    /// It never creates another source ordinal or changes raw SDK timestamps.
    pub(crate) fn present(
        &mut self,
        image: Arc<OriginalCopy>,
        at: u64,
        duration: u32,
        drain_deadline: Option<Instant>,
    ) -> Result<()> {
        let result = self.push_presentation(image, at, duration, drain_deadline);
        if let Err(error) = result {
            self.input.fail(error);
        }
        result
    }
    fn push_presentation(
        &mut self,
        image: Arc<OriginalCopy>,
        at: u64,
        duration: u32,
        drain_deadline: Option<Instant>,
    ) -> Result<()> {
        if self.done
            || image.settings() != self.config.settings
            || image.revision() != self.config.revision
            || !(1..=1_000_000).contains(&duration)
        {
            return Err(Error::Input);
        }
        if image.take() != self.input.mailbox.token || image.origin() != self.input.mailbox.origin {
            return Err(Error::Input);
        }
        let info = image.info();
        let held = at > info.presentation_us();
        let same = self.previous_image.ptr_eq(&Arc::downgrade(&image));
        if at < info.presentation_us()
            || held && (duration > 500_000 || !same)
            || self
                .previous
                .as_ref()
                .map_or(held || info.sequence() != 1, |p| {
                    if held {
                        p.sequence() != info.sequence()
                    } else {
                        p.sequence().checked_add(1) != Some(info.sequence())
                            || info.follows(p).is_err()
                    }
                })
        {
            return Err(Error::Input);
        }
        let end = at
            .checked_add(u64::from(duration))
            .filter(|n| *n <= 9_007_199_254_740_991)
            .ok_or(Error::Input)?;
        if self.end.is_some_and(|previous| previous != at) {
            return Err(Error::Input);
        }
        let next = info.clone();
        let bytes = image.bytes().len();
        if bytes != self.input.mailbox.frame_bytes {
            return Err(Error::Input);
        }
        let accepting = |q: &Queue| {
            q.admission == Admission::Started
                && !q.closing
                && q.fault.is_none()
                && q.mac_screen_open
        };
        let full = |q: &Queue| {
            q.frames == MAX_FRAMES
                || q.bytes
                    .checked_add(bytes)
                    .is_none_or(|n| n > MAX_QUEUED_BYTES)
        };
        let mut q = self.input.mailbox.queue.lock().unwrap();
        if let Some(deadline) = drain_deadline {
            // Stop can release several validated intervals at once, including
            // UHD frames that each fill the writer queue. Only the original
            // drain may wait for the consumer, with one deadline for the batch.
            q = self
                .input
                .mailbox
                .wake
                .wait_timeout_while(q, deadline.saturating_duration_since(Instant::now()), |q| {
                    accepting(q) && full(q)
                })
                .unwrap()
                .0;
        }
        if !accepting(&q) {
            return Err(Error::State);
        }
        if full(&q) {
            q.fault.get_or_insert(Error::Capacity);
            self.input.mailbox.wake.notify_one();
            self.input.mailbox.available.notify_waiters();
            return Err(Error::Capacity);
        }
        q.frames += 1;
        q.bytes += bytes;
        self.previous_image = Arc::downgrade(&image);
        q.messages.push_back(Message::Frame(Frame {
            at_us: at,
            duration_us: duration,
            bytes: Vec::new(),
            #[cfg(windows)]
            screen: None,
            camera: None,
            mac_screen: Some(Picture { image, held }),
            #[cfg(test)]
            android_screen: None,
        }));
        self.previous = Some(next);
        self.end = Some(end);
        self.input.mailbox.wake.notify_one();
        Ok(())
    }
    pub(crate) fn source_done(mut self) {
        self.done = true;
        self.input.mailbox.queue.lock().unwrap().mac_screen_open = false;
        self.input.mailbox.wake.notify_one();
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        if !self.done {
            self.input.fail(Error::Interrupted);
        }
        self.input.mailbox.queue.lock().unwrap().mac_screen_open = false;
        self.input.mailbox.wake.notify_one();
    }
}
pub(crate) fn metadata(
    prepared: &PreparedTake,
    spec: &Spec,
    revision: u64,
) -> Result<(Recording, Track)> {
    spec.settings.frame_bytes()?;
    // Camera formats may rotate UHD; this screen plan remains3840x2160.
    if revision == 0 || spec.settings.height > 2160 || spec.settings.rate_den != 1 {
        return Err(Error::Input);
    }
    let (recording, mut track) = super::metadata(prepared, spec);
    track.kind = localtake_native_core::originals::Kind::Screen;
    for (key, value) in [
        ("nativeMacScreenInput", MARKER),
        (
            "nativeMacScreenTime",
            "raw-cmtime-duration-sdk-relation-local-ns-bounds-sei-v1",
        ),
        (
            "nativeMacScreenPresentation",
            "midpoint-floor-us-captured-or-held-contiguous-exact-stop-v2",
        ),
        (
            "nativeMacScreenLoss",
            "ordered-bytebounded-terminal-pressure-interruption-v2",
        ),
        (
            "nativeMacScreenProvenance",
            "sei-user-data-f0e03c3d-9abd-4e73-8f37-155071000002-v2",
        ),
        (
            "nativeMacScreenColor",
            "sRGB-opaque-BGRA-to-BT709-limited-centered-NV12-real-SPS",
        ),
    ] {
        track.settings.insert(key.into(), value.into());
    }
    track
        .settings
        .insert("nativeMacScreenConsentRevision".into(), revision.into());
    track
        .settings
        .insert("frameRateIsCeiling".into(), true.into());
    track.settings.insert(
        "nativeMacScreenHold".into(),
        "same-qualified-acquisition-max500ms-lookahead100ms-idr2s-v1".into(),
    );
    Ok((recording, track))
}
impl Worker {
    #[cfg(target_os = "macos")]
    pub(crate) fn spawn_macos_screen_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        revision: u64,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_macos_screen_with(
            archive,
            prepared,
            spec,
            binding,
            revision,
            codec::Factory::MacScreen,
        )
    }
    #[cfg(test)]
    pub(crate) fn spawn_test_macos_screen_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        revision: u64,
        factory: video_encoder::macos::screen::session_fixture::Factory,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_macos_screen_with(
            archive,
            prepared,
            spec,
            binding,
            revision,
            codec::Factory::TestMacScreen(factory),
        )
    }
    fn spawn_macos_screen_with(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        revision: u64,
        factory: codec::Factory,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        if binding.track.settings != metadata(&prepared, &spec, revision)?.1.settings {
            return Err(Error::Input);
        }
        Self::validate_binding(
            &prepared,
            &spec,
            &binding,
            localtake_native_core::originals::Kind::Screen,
        )?;
        Self::spawn_inner_with(archive, prepared, spec, Some(binding), false, factory)
    }
}
