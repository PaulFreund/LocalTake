//! Android ordered originals on the existing bounded codec/store workers.
//! A source completion requires the exact consumer's real retirement proof.
use super::super::android_screen_frame::{
    owner,
    stream::{
        Profile,
        original::{Consent, Info, OriginalCopy, Originals},
    },
};
use super::*;
use std::sync::Weak;
mod mux;
pub(super) use mux::Mux;
pub(crate) const MARKER: &str = "android-rendered-srgb-fence-completion-nv12-v1";
pub(crate) const UUID: [u8; 16] = [
    0xf0, 0xe0, 0x3c, 0x3d, 0x9a, 0xbd, 0x4e, 0x73, 0x8f, 0x37, 0x15, 0x50, 0x71, 0, 0, 3,
];
const MAX_TIME: u64 = 9_007_199_254_740_991;
#[derive(Clone, Copy)]
pub(super) struct Config {
    settings: Settings,
    revision: u64,
}
impl Config {
    pub(super) fn from_track(track: &Track, settings: Settings) -> Option<Self> {
        let revision = track
            .settings
            .get("nativeAndroidScreenConsentRevision")?
            .as_u64()?;
        (track.kind == localtake_native_core::originals::Kind::Screen
            && track.settings.get("nativeAndroidScreenInput")?.as_str()? == MARKER
            && (1..=MAX_TIME).contains(&revision))
        .then_some(Self { settings, revision })
    }
}
#[derive(Clone)]
struct Guard {
    config: Config,
    token: Uuid,
    origin: Instant,
    key: Option<Weak<()>>,
    previous: Option<Info>,
    image: Weak<OriginalCopy>,
    end: Option<u64>,
}
impl Guard {
    fn new(config: Config, plan: &PreparedTake, key: Option<Weak<()>>) -> Self {
        Self {
            config,
            token: plan.token(),
            origin: plan.origin(),
            key,
            previous: None,
            image: Weak::new(),
            end: None,
        }
    }
    fn accept(&mut self, image: &Arc<OriginalCopy>, at: u64, duration: u32) -> Result<()> {
        let info = image.info();
        let held = at > info.timing().at_us();
        if image.settings() != self.config.settings
            || image.revision() != self.config.revision
            || image.plan().token() != self.token
            || image.plan().origin() != self.origin
            || at < info.timing().at_us()
            || at > MAX_TIME
            || !(1..=500_000).contains(&duration)
            || at
                .checked_add(u64::from(duration))
                .is_none_or(|end| end > MAX_TIME)
            || self.end.is_some_and(|end| end != at)
            || self
                .key
                .as_ref()
                .is_some_and(|key| !key.ptr_eq(&info.key()))
            || self
                .previous
                .as_ref()
                .map_or(held || info.sequence() != 1, |old| {
                    if held {
                        old.sequence() != info.sequence()
                            || !self.image.ptr_eq(&Arc::downgrade(image))
                    } else {
                        !info.follows(old)
                    }
                })
        {
            #[cfg(test)]
            eprintln!(
                "android original guard reject: at={at} duration={duration} held={held} image_at={} sequence={} previous={:?} end={:?} geometry={} revision={} token={} origin={} key={}",
                info.timing().at_us(),
                info.sequence(),
                self.previous.as_ref().map(|p| p.sequence()),
                self.end,
                image.settings() == self.config.settings,
                image.revision() == self.config.revision,
                image.plan().token() == self.token,
                image.plan().origin() == self.origin,
                self.key.as_ref().is_none_or(|key| key.ptr_eq(&info.key()))
            );
            return Err(Error::Input);
        }
        self.key = Some(info.key());
        self.previous = Some(info.clone());
        self.image = Arc::downgrade(image);
        self.end = Some(at + u64::from(duration));
        Ok(())
    }
}
pub(super) struct Picture {
    pub(super) image: Arc<OriginalCopy>,
    pub(super) held: bool,
}
pub(crate) struct Source {
    input: Input,
    guard: Guard,
    start: Option<StartedTake>,
    done: bool,
}
impl Input {
    pub(crate) fn validate_android_screen_binding(
        &self,
        plan: &PreparedTake,
        settings: Settings,
        revision: u64,
    ) -> Result<()> {
        let config = self.mailbox.android_screen.ok_or(Error::Input)?;
        let q = self.mailbox.queue.lock().unwrap();
        if config.settings != settings
            || config.revision != revision
            || self.mailbox.token != plan.token()
            || self.mailbox.origin != plan.origin()
            || q.admission != Admission::Prepared
            || q.closing
            || q.fault.is_some()
            || q.android_screen_bound
            || q.original_mute.is_some()
        {
            return Err(Error::Input);
        }
        Ok(())
    }
    /// Validate the take/config before claiming a consumer. The SDK owner is
    /// retained separately; this operation opens no second MediaProjection.
    pub(crate) fn android_screen_originals(
        &self,
        owner: &owner::Owner,
        profile: Profile,
        plan: PreparedTake,
        consent: Consent,
    ) -> Result<(Originals, Source)> {
        let config = self.mailbox.android_screen.ok_or(Error::Input)?;
        self.validate_android_screen_binding(&plan, profile.settings(), consent.revision())?;
        let originals =
            Originals::acquire(owner, profile, plan.clone(), consent).map_err(|_| Error::Input)?;
        let mut q = self.mailbox.queue.lock().unwrap();
        if q.admission != Admission::Prepared
            || q.closing
            || q.fault.is_some()
            || q.android_screen_bound
        {
            return Err(Error::State);
        }
        q.android_screen_bound = true;
        q.android_screen_open = true;
        let source = Source {
            input: self.clone(),
            guard: Guard::new(config, &plan, Some(originals.key())),
            start: None,
            done: false,
        };
        Ok((originals, source))
    }
}
impl Source {
    pub(crate) fn start(&mut self, originals: &mut Originals, start: StartedTake) -> Result<()> {
        if self.start.is_some()
            || self.done
            || start.prepared().token() != self.guard.token
            || start.prepared().origin() != self.guard.origin
            || originals.plan().token() != self.guard.token
            || originals.plan().origin() != self.guard.origin
            || originals.revision() != self.guard.config.revision
            || self
                .guard
                .key
                .as_ref()
                .is_none_or(|key| !originals.key().ptr_eq(key))
        {
            return Err(Error::Input);
        }
        originals.arm(start.clone()).map_err(|_| Error::Input)?;
        if let Err(e) = self.input.start(start.clone()) {
            self.input.fail(e);
            originals.request_close();
            return Err(e);
        }
        self.start = Some(start);
        Ok(())
    }
    pub(crate) fn fail(&self, error: Error) {
        self.input.fail(error);
    }
    pub(crate) fn present(
        &mut self,
        image: Arc<OriginalCopy>,
        at: u64,
        duration: u32,
    ) -> Result<()> {
        let r = self.push(image, at, duration);
        if let Err(e) = r {
            self.input.fail(e);
        }
        r
    }
    fn push(&mut self, image: Arc<OriginalCopy>, at: u64, duration: u32) -> Result<()> {
        let start = self.start.as_ref().ok_or(Error::State)?;
        if self.done || at < (start.local_start_ms() * 1000.).round() as u64 {
            return Err(Error::Input);
        }
        let mut guard = self.guard.clone();
        guard.accept(&image, at, duration)?;
        let mut q = self.input.mailbox.queue.lock().unwrap();
        if q.admission != Admission::Started
            || q.closing
            || q.fault.is_some()
            || !q.android_screen_open
        {
            return Err(Error::State);
        }
        let bytes = image.bytes().len();
        if bytes != self.input.mailbox.frame_bytes {
            return Err(Error::Input);
        }
        if q.frames == MAX_FRAMES
            || q.bytes
                .checked_add(bytes)
                .is_none_or(|n| n > MAX_QUEUED_BYTES)
        {
            q.fault.get_or_insert(Error::Capacity);
            self.input.mailbox.wake.notify_one();
            self.input.mailbox.available.notify_waiters();
            return Err(Error::Capacity);
        }
        let held = at > image.info().timing().at_us();
        q.frames += 1;
        q.bytes += bytes;
        q.messages.push_back(Message::Frame(Frame {
            at_us: at,
            duration_us: duration,
            bytes: Vec::new(),
            #[cfg(windows)]
            screen: None,
            #[cfg(any(target_os = "macos", target_os = "ios", test))]
            camera: None,
            #[cfg(any(target_os = "macos", test))]
            mac_screen: None,
            android_screen: Some(Picture { image, held }),
        }));
        self.guard = guard;
        self.input.mailbox.wake.notify_one();
        Ok(())
    }
    pub(crate) fn finish(mut self, originals: &Originals, stop: StoppedTake) -> Result<()> {
        let r = (|| {
            let start = self.start.as_ref().ok_or(Error::State)?;
            let end = (stop.local_stop_ms() * 1000.).round();
            if self.done
                || stop.started().prepared().token() != self.guard.token
                || stop.started().local_start_ms() != start.local_start_ms()
                || stop.started().server_start_ms() != start.server_start_ms()
                || !end.is_finite()
                || !(0. ..=MAX_TIME as f64).contains(&end)
                || self.guard.end != Some(end as u64)
                || originals.plan().token() != self.guard.token
                || originals.plan().origin() != self.guard.origin
                || originals.revision() != self.guard.config.revision
                || self
                    .guard
                    .key
                    .as_ref()
                    .is_none_or(|key| !originals.key().ptr_eq(key))
                || !originals.retired_cleanly()
                || !originals.started_as(start)
            {
                #[cfg(test)]
                eprintln!(
                    "android original finish reject: done={} end={end} actual_end={:?} token={} start_local={} start_server={} original_token={} origin={} revision={} key={} retired={} started={}",
                    self.done,
                    self.guard.end,
                    stop.started().prepared().token() == self.guard.token,
                    stop.started().local_start_ms() == start.local_start_ms(),
                    stop.started().server_start_ms() == start.server_start_ms(),
                    originals.plan().token() == self.guard.token,
                    originals.plan().origin() == self.guard.origin,
                    originals.revision() == self.guard.config.revision,
                    self.guard
                        .key
                        .as_ref()
                        .is_some_and(|key| originals.key().ptr_eq(key)),
                    originals.retired_cleanly(),
                    originals.started_as(start)
                );
                return Err(Error::Input);
            }
            self.input.mailbox.queue.lock().unwrap().android_screen_open = false;
            self.input.stop(stop)?;
            self.done = true;
            Ok(())
        })();
        if let Err(e) = r {
            self.input.fail(e);
        }
        r
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        if !self.done {
            self.input.fail(Error::Interrupted);
        }
        self.input.mailbox.queue.lock().unwrap().android_screen_open = false;
        self.input.mailbox.wake.notify_one();
    }
}
pub(crate) fn metadata(
    plan: &PreparedTake,
    spec: &Spec,
    revision: u64,
) -> Result<(Recording, Track)> {
    spec.settings.frame_bytes()?;
    if !(1..=MAX_TIME).contains(&revision)
        || spec.settings.rate_num != 30
        || spec.settings.rate_den != 1
        || spec.label.trim().is_empty()
        || spec.label.encode_utf16().count() > 120
    {
        return Err(Error::Input);
    }
    let (recording, mut track) = super::metadata(plan, spec);
    track.kind = localtake_native_core::originals::Kind::Screen;
    for (k, v) in [
        ("nativeAndroidScreenInput", MARKER),
        (
            "nativeAndroidScreenTime",
            "acquire-fence-CLOCK_MONOTONIC-buffer-completion-fixed-anchor-ns-bounds-v1",
        ),
        (
            "nativeAndroidScreenImageTime",
            "producer-specific-ns-uncorrelated",
        ),
        (
            "nativeAndroidScreenColor",
            "delivered-sRGB-opaque-BGRA-to-BT709-limited-centered-NV12-upstream-HDR-conversion-unknown",
        ),
        (
            "nativeAndroidScreenSps",
            "actual-progressive-Baseline-BT709-limited-centered-no-rewrite",
        ),
        (
            "nativeAndroidScreenPresentation",
            "explicit-measured-or-held-max500ms-lookahead100ms-contiguous-exact-stop",
        ),
        (
            "nativeAndroidScreenProvenance",
            "sei-user-data-f0e03c3d-9abd-4e73-8f37-155071000003-v1-big-endian-integers",
        ),
        (
            "nativeAndroidScreenLoss",
            "ordered-consumer-terminal-pressure-no-arrival-fallback",
        ),
    ] {
        track.settings.insert(k.into(), v.into());
    }
    track
        .settings
        .insert("nativeAndroidScreenConsentRevision".into(), revision.into());
    track
        .settings
        .insert("frameRateIsCeiling".into(), true.into());
    Ok((recording, track))
}
impl Worker {
    #[cfg(target_os = "android")]
    pub(crate) fn spawn_android_screen_track(
        archive: Arc<Archive>,
        plan: PreparedTake,
        spec: Spec,
        binding: Binding,
        revision: u64,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_android_screen_with(
            archive,
            plan,
            spec,
            binding,
            revision,
            codec::Factory::current()?,
        )
    }
    #[cfg(test)]
    pub(crate) fn spawn_test_android_screen_track(
        archive: Arc<Archive>,
        plan: PreparedTake,
        spec: Spec,
        binding: Binding,
        revision: u64,
        codec: codec::Synthetic,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_android_screen_with(
            archive,
            plan,
            spec,
            binding,
            revision,
            codec::Factory::TestAndroidScreen(codec),
        )
    }
    fn spawn_android_screen_with(
        archive: Arc<Archive>,
        plan: PreparedTake,
        spec: Spec,
        binding: Binding,
        revision: u64,
        factory: codec::Factory,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        if binding.track.settings != metadata(&plan, &spec, revision)?.1.settings {
            return Err(Error::Input);
        }
        Self::validate_binding(
            &plan,
            &spec,
            &binding,
            localtake_native_core::originals::Kind::Screen,
        )?;
        Self::spawn_inner_with(archive, plan, spec, Some(binding), false, factory)
    }
}
#[cfg(test)]
pub(crate) fn fixture_input(plan: &PreparedTake, settings: Settings, revision: u64) -> Input {
    let mut mailbox = Mailbox::new(plan, settings.frame_bytes().unwrap());
    mailbox.android_screen = Some(Config { settings, revision });
    mailbox.queue.get_mut().unwrap().admission = Admission::Prepared;
    Input {
        mailbox: Arc::new(mailbox),
    }
}
#[cfg(test)]
pub(crate) fn fixture_counters(input: &Input) -> (usize, usize, Option<Error>) {
    let q = input.mailbox.queue.lock().unwrap();
    (q.frames, q.bytes, q.fault)
}
