//! Fixture controller around the same Views used by MediaRecorder. All phase
//! actions run after the Java lease was released, before this Source frame is
//! forwarded. It never waits for the optional codec on the Source thread.
use super::super::video_source::{Color, Error, Observer};
use super::super::{android_platform, live_camera, preview, video_encoder::Settings, video_source};
use slint::android::AndroidApp;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

#[derive(Default)]
struct RetiredPreview {
    frames: AtomicU64,
    closes: AtomicU64,
}
impl Observer for RetiredPreview {
    fn frame(&self, _: Settings, _: Color, _: u64, _: &[u8]) {
        self.frames.fetch_add(1, Ordering::Relaxed);
    }
    fn close(&self) {
        self.closes.fetch_add(1, Ordering::Relaxed);
    }
}
pub(super) struct Graph {
    views: live_camera::Views,
    camera: localtake_native_core::live::Camera,
    hub: preview::Hub,
    old_revision: u64,
    old_bound: Arc<dyn Observer>,
    retired_preview: Arc<RetiredPreview>,
    frames: AtomicU64,
    flags: AtomicU64,
    bad: AtomicBool,
    closed: AtomicBool,
    expect_live_failure: bool,
    expect_output_failure: bool,
    second_idr_observed: AtomicBool,
    live_joined_at: AtomicU64,
    preview_at_live_join: AtomicU64,
    preview_before_close: AtomicU64,
}
impl Graph {
    pub(super) fn new(
        app: AndroidApp,
        settings: Settings,
        hub: preview::Hub,
        expect_live_failure: bool,
        expect_output_failure: bool,
    ) -> video_source::Result<(Arc<Self>, live_camera::Worker)> {
        let camera = localtake_native_core::live::Camera::default();
        camera.set_enabled(true);
        let old_revision = camera.capture_revision().ok_or(Error::Input)?;
        let context = android_platform::Context::install(app);
        let (worker, input) =
            live_camera::Worker::spawn(camera.clone(), settings).map_err(|_| Error::Input)?;
        drop(context);
        if android_platform::activity().is_some() {
            return Err(Error::Input);
        }
        let retired_preview = Arc::new(RetiredPreview::default());
        let old_bound = input
            .clone()
            .views_at_revision(old_revision, Some(retired_preview.clone()));
        Ok((
            Arc::new(Self {
                views: live_camera::Views {
                    preview: Some(hub.source("Combined source".into())),
                    live: Some(input),
                },
                camera,
                hub,
                old_revision,
                old_bound,
                retired_preview,
                frames: AtomicU64::new(0),
                flags: AtomicU64::new(0),
                bad: AtomicBool::new(false),
                closed: AtomicBool::new(false),
                expect_live_failure,
                expect_output_failure,
                second_idr_observed: AtomicBool::new(false),
                live_joined_at: AtomicU64::new(0),
                preview_at_live_join: AtomicU64::new(0),
                preview_before_close: AtomicU64::new(0),
            }),
            worker,
        ))
    }
    fn require(&self, value: bool) {
        if !value {
            self.bad.store(true, Ordering::Relaxed);
        }
    }
    fn flag(&self, bit: u64) {
        self.flags.fetch_or(bit, Ordering::Relaxed);
    }
    fn final_live_status(&self) -> bool {
        let state = self.camera.state();
        if self.expect_live_failure {
            !state.active && !state.error.is_empty()
        } else {
            state.active && state.error.is_empty()
        }
    }
    pub(super) fn live_joined_while_source_running(&self) -> video_source::Result<()> {
        let frames = self.frames.load(Ordering::Relaxed);
        if !self.expect_live_failure
            || !(30..40).contains(&frames)
            || !self.final_live_status()
            || !super::good_preview(&self.hub)
            || self.bad.load(Ordering::Relaxed)
            || self.closed.load(Ordering::Relaxed)
        {
            return Err(Error::Input);
        }
        self.live_joined_at.store(frames, Ordering::Relaxed);
        self.preview_at_live_join.store(
            self.hub.snapshot().frame.ok_or(Error::Input)?.at_us,
            Ordering::Relaxed,
        );
        Ok(())
    }
    pub(super) fn before_close(&self) -> video_source::Result<()> {
        let preview_at = self.hub.snapshot().frame.ok_or(Error::Input)?.at_us;
        let preview_join = self.preview_at_live_join.load(Ordering::Relaxed);
        if self.frames.load(Ordering::Relaxed) != 40
            || self.flags.load(Ordering::Relaxed) != 127
            || self.bad.load(Ordering::Relaxed)
            || self.closed.load(Ordering::Relaxed)
            || !self.final_live_status()
            || (self.expect_live_failure && self.live_joined_at.load(Ordering::Relaxed) == 0)
            || (self.expect_output_failure && !self.second_idr_observed.load(Ordering::Relaxed))
            || (self.expect_live_failure && (preview_join == 0 || preview_at <= preview_join))
            || !super::good_preview(&self.hub)
        {
            eprintln!(
                "combined graph frames={} flags={} bad={} live={:?}",
                self.frames.load(Ordering::Relaxed),
                self.flags.load(Ordering::Relaxed),
                self.bad.load(Ordering::Relaxed),
                self.camera.state()
            );
            return Err(Error::Input);
        }
        self.preview_before_close
            .store(preview_at, Ordering::Relaxed);
        Ok(())
    }
    pub(super) fn after_close(
        &self,
        settings: Settings,
        at_us: u64,
    ) -> video_source::Result<String> {
        if !self.closed.load(Ordering::Relaxed)
            || self.camera.state().active
            || self.hub.snapshot().frame.is_some()
        {
            return Err(Error::Input);
        }
        let bytes = vec![0; settings.frame_bytes().map_err(|_| Error::Input)?];
        self.views.frame(
            settings,
            Color::Bt709Limited(video_source::Transfer::Bt709),
            at_us,
            &bytes,
        );
        if self.camera.state().active || self.hub.snapshot().frame.is_some() {
            return Err(Error::Input);
        }
        Ok(format!(
            concat!(
                "{{\"sameSourceViewsAsMediaRecorder\":true,\"liveWorkerJoined\":true,\"liveIdrEpochs\":{},",
                "\"optionalLiveFailureIsolated\":{},\"liveWorkerJoinedBeforeSourceClose\":{},\"sourceFramesAtLiveJoin\":{},",
                "\"liveOutputFailureInjected\":{},\"secondLiveIdrObservedBeforeFault\":{},",
                "\"previewAtLiveJoinUs\":{},\"previewBeforeCloseUs\":{},\"previewAdvancedAfterLiveJoin\":{},",
                "\"previewOffFrames\":3,\"previewReturned\":true,\"previewWhileLiveOffFrames\":3,",
                "\"staleRevisionRejectedBeforeCurrentFrame\":true,\"stalePreviewFrames\":{},\"stalePreviewCloses\":{},",
                "\"oldRevision\":{},\"newRevision\":{},\"sourceFrames\":40,\"flags\":127,\"retired\":true}}"
            ),
            if self.expect_live_failure && !self.expect_output_failure {
                1
            } else {
                2
            },
            self.expect_live_failure,
            self.live_joined_at.load(Ordering::Relaxed) > 0,
            self.live_joined_at.load(Ordering::Relaxed),
            self.expect_output_failure,
            self.second_idr_observed.load(Ordering::Relaxed),
            self.preview_at_live_join.load(Ordering::Relaxed),
            self.preview_before_close.load(Ordering::Relaxed),
            self.expect_live_failure
                && self.preview_before_close.load(Ordering::Relaxed)
                    > self.preview_at_live_join.load(Ordering::Relaxed),
            self.retired_preview.frames.load(Ordering::Relaxed),
            self.retired_preview.closes.load(Ordering::Relaxed),
            self.old_revision,
            self.camera.capture_revision().ok_or(Error::Input)?
        ))
    }
}
impl Observer for Graph {
    fn frame(&self, s: Settings, c: Color, t: u64, b: &[u8]) {
        if self.closed.load(Ordering::Relaxed) {
            self.views.frame(s, c, t, b);
            return;
        }
        let n = self.frames.fetch_add(1, Ordering::Relaxed) + 1;
        match n {
            12 => {
                self.require(
                    self.camera.state().active
                        && self.camera.state().error.is_empty()
                        && super::good_preview(&self.hub),
                );
                self.flag(1);
                self.hub.set_enabled(false);
            }
            15 => {
                self.require(self.hub.snapshot().frame.is_none() && self.camera.state().active);
                self.flag(2);
                self.hub.set_enabled(true);
            }
            18 => {
                self.require(super::good_preview(&self.hub) && self.camera.state().active);
                self.flag(4);
                self.camera.set_enabled(false);
                self.require(
                    !self.camera.state().active && self.camera.capture_revision().is_none(),
                );
                self.flag(8);
            }
            21 => {
                self.require(super::good_preview(&self.hub) && !self.camera.state().active);
                self.flag(32);
                self.camera.set_enabled(true);
                self.require(
                    self.camera
                        .capture_revision()
                        .is_some_and(|r| r != self.old_revision),
                );
                // No current-revision Source frame has reached the actual Views
                // yet. An old bound tap must neither paint nor activate it.
                self.old_bound.frame(s, c, t, b);
                self.require(
                    !self.camera.state().active
                        && self.retired_preview.frames.load(Ordering::Relaxed) == 0
                        && self.retired_preview.closes.load(Ordering::Relaxed) == 1,
                );
                self.flag(16);
            }
            26 if self.expect_output_failure => {
                // Java's fault cannot fire before released Source image27.
                // This witnesses the second epoch's accepted IDR before the
                // later output failure while its exact buffer lease is held.
                let active = self.camera.state().active
                    && self.camera.state().error.is_empty()
                    && super::good_preview(&self.hub);
                self.require(active);
                self.second_idr_observed.store(active, Ordering::Relaxed);
            }
            _ => {}
        }
        self.views.frame(s, c, t, b);
        if (12..15).contains(&n) {
            self.require(self.hub.snapshot().frame.is_none() && self.camera.state().active);
        }
        if (18..21).contains(&n) {
            self.require(super::good_preview(&self.hub) && !self.camera.state().active);
        }
        if n == 40 {
            self.require(self.final_live_status());
            self.flag(64);
        }
    }
    fn close(&self) {
        self.views.close();
        self.closed.store(true, Ordering::Relaxed);
    }
}
