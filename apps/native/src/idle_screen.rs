//! Room-owned Screen live capture. The original recorder must await close before
//! acquiring this same Selected lease. No UI lookup, default display or camera.
use super::media_recorder::Spec;
use localtake_native_core::live::Screen;
use std::time::Instant;

#[cfg(windows)]
pub(crate) mod platform {
    use super::super::{
        live_camera, screen_capture as capture, screen_frame as frame, screen_source,
    };
    use super::*;
    use std::{
        sync::{Arc, Condvar, Mutex},
        thread::JoinHandle,
        time::Duration,
    };
    use tokio::sync::watch;

    #[derive(Default)]
    struct Control {
        stopped: bool,
        native: Option<capture::Stop>,
    }
    impl Control {
        fn stop(&mut self) {
            self.stopped = true;
            if let Some(native) = &self.native {
                native.request();
            }
        }
    }
    #[derive(Clone, Debug)]
    pub(crate) struct Completion {
        pub(crate) end: Result<(), String>,
        pub(crate) capture: Option<capture::Completion>,
        pub(crate) actual_source_thread_joined: bool,
    }
    type Proof = Arc<(Mutex<Option<Completion>>, Condvar)>;
    struct Owner {
        control: Arc<Mutex<Control>>,
        thread: Option<JoinHandle<Completion>>,
        joining: Option<tokio::task::JoinHandle<()>>,
        proof: Proof,
        updates: watch::Receiver<bool>,
        encoder: live_camera::Worker,
    }
    impl Owner {
        fn spawn(
            source: screen_source::Screen,
            screen: Screen,
            revision: u64,
            origin: Instant,
        ) -> Result<Self, String> {
            if !source.uses_guarded_sdr() {
                return Err("Live-Screen benötigt den geprüften SDR-Pfad.".into());
            }
            let settings = source
                .settings(localtake_native_core::Quality::P2160)
                .map_err(|e| e.to_string())?;
            let (encoder, input) =
                live_camera::Worker::spawn_screen(screen.clone(), settings, origin)?;
            let control = Arc::new(Mutex::new(Control::default()));
            let commands = control.clone();
            let (tx, updates) = watch::channel(false);
            let thread = std::thread::Builder::new()
                .name("localtake-screen-live-source".into())
                .spawn(move || {
                    struct Retire(live_camera::Input, watch::Sender<bool>, Screen, u64);
                    impl Drop for Retire {
                        fn drop(&mut self) {
                            self.0.close();
                            if std::thread::panicking() {
                                self.2
                                    .failed(self.3, "Live-Screen-Quellenthread vorzeitig beendet.");
                            }
                            self.1.send_replace(true);
                        }
                    }
                    let _retire = Retire(input.clone(), tx, screen.clone(), revision);
                    let mut out = Completion {
                        end: Ok(()),
                        capture: None,
                        actual_source_thread_joined: false,
                    };
                    if commands.lock().unwrap().stopped
                        || screen.capture_revision() != Some(revision)
                    {
                        return out;
                    }
                    let mut native =
                        match capture::Capture::start_format(&source.selected, source.format) {
                            Ok(n) => n,
                            Err(e) => {
                                out.end = Err(e.to_string());
                                screen.failed(revision, &e.to_string());
                                return out;
                            }
                        };
                    {
                        let mut c = commands.lock().unwrap();
                        c.native = Some(native.stop_control());
                        if c.stopped {
                            c.stop();
                        }
                    }
                    out.end = (|| -> Result<(), String> {
                        let before = Instant::now();
                        let qpc =
                            unsafe { windows::Win32::Media::MediaFoundation::MFGetSystemTime() };
                        let after = Instant::now();
                        let profile = frame::Profile::new(
                            settings.width,
                            settings.height,
                            localtake_native_core::Quality::P2160,
                        )
                        .map_err(|e| e.to_string())?;
                        let mut bridge = frame::Bridge::new(profile, origin, before, qpc, after)
                            .map_err(|e| e.to_string())?;
                        let first_deadline = Instant::now() + Duration::from_secs(3);
                        let mut seen = false;
                        loop {
                            if commands.lock().unwrap().stopped
                                || screen.capture_revision() != Some(revision)
                            {
                                return Ok(());
                            }
                            let generation = native.wake_control().generation();
                            match native.next_event(
                                generation,
                                Some(Instant::now() + Duration::from_millis(250)),
                            ) {
                                Ok(Some(raw)) => {
                                    let f = bridge
                                        .frame(&raw, Instant::now(), source.color)
                                        .map_err(|e| e.to_string())?;
                                    // Unlike originals this bounded, lossy live tap permits replacement.
                                    if screen.capture_revision() == Some(revision) {
                                        input.frame_at_revision(
                                            settings,
                                            f.local_us,
                                            &f.nv12,
                                            Some(revision),
                                        );
                                    }
                                    seen = true;
                                }
                                Ok(None) | Err(capture::Error::Timeout) => {
                                    if !seen && Instant::now() >= first_deadline {
                                        return Err(capture::Error::Timeout.to_string());
                                    }
                                }
                                Err(capture::Error::Stopped)
                                    if commands.lock().unwrap().stopped =>
                                {
                                    return Ok(());
                                }
                                Err(e) => return Err(e.to_string()),
                            }
                        }
                    })();
                    // Publication retires before potentially slow native/codec joins.
                    input.close();
                    match native.join() {
                        Ok(c) => {
                            if out.end.is_ok() {
                                out.end = c.end.map_err(|e| e.to_string());
                            }
                            out.capture = Some(c);
                        }
                        Err(e) => out.end = Err(e.to_string()),
                    }
                    commands.lock().unwrap().native.take();
                    if let Err(reason) = &out.end {
                        screen.failed(revision, reason);
                    }
                    out
                })
                .map_err(|_| {
                    "Live-Screen-Quellenthread konnte nicht gestartet werden.".to_owned()
                })?;
            Ok(Self {
                control,
                thread: Some(thread),
                joining: None,
                proof: Arc::new((Mutex::new(None), Condvar::new())),
                updates,
                encoder,
            })
        }
        fn request_close(&self) {
            self.encoder.request_close();
            self.control
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .stop();
        }
        async fn close(&mut self) {
            self.request_close();
            if self.joining.is_none() && self.thread.is_some() {
                let thread = self.thread.take().unwrap();
                let proof = self.proof.clone();
                self.joining = Some(tokio::task::spawn_blocking(move || {
                    let mut out = thread.join().unwrap_or_else(|_| Completion {
                        end: Err("Live-Screen-Quellenthread vorzeitig beendet.".into()),
                        capture: None,
                        actual_source_thread_joined: false,
                    });
                    out.actual_source_thread_joined = true;
                    *proof.0.lock().unwrap() = Some(out);
                    proof.1.notify_all();
                }));
            }
            if let Some(joining) = &mut self.joining {
                let _ = joining.await;
                self.joining.take();
            }
            self.encoder.close().await;
        }
    }
    impl Drop for Owner {
        fn drop(&mut self) {
            self.request_close();
            if let Some(thread) = self.thread.take() {
                let mut out = thread.join().unwrap_or_else(|_| Completion {
                    end: Err("Live-Screen-Quellenthread vorzeitig beendet.".into()),
                    capture: None,
                    actual_source_thread_joined: false,
                });
                out.actual_source_thread_joined = true;
                *self.proof.0.lock().unwrap() = Some(out);
                self.proof.1.notify_all();
            } else {
                let mut done = self.proof.0.lock().unwrap();
                while done.is_none() {
                    done = self.proof.1.wait(done).unwrap();
                }
            }
        }
    }
    pub(crate) struct IdleScreen {
        source: Option<screen_source::Screen>,
        attempted: Option<u64>,
        owner: Option<Owner>,
    }
    impl IdleScreen {
        pub(crate) fn new(specs: &[Spec]) -> Self {
            Self {
                source: specs.iter().find_map(|s| {
                    if let Spec::Screen { source, .. } = s {
                        Some(source.clone())
                    } else {
                        None
                    }
                }),
                attempted: None,
                owner: None,
            }
        }
        pub(crate) async fn reconcile(
            &mut self,
            origin: Instant,
            screen: &Screen,
            idle: impl Fn() -> bool,
        ) {
            let requested = screen.capture_revision();
            if self.owner.is_some()
                && (!idle() || requested != self.attempted || !screen.state().error.is_empty())
            {
                self.close().await;
            }
            if !idle() || requested.is_none() {
                self.attempted = None;
                return;
            }
            if requested == self.attempted {
                return;
            }
            self.attempted = requested;
            let revision = requested.unwrap();
            let Some(source) = &self.source else {
                screen.failed(revision, "Keine freigegebene Screen-Quelle.");
                return;
            };
            if !screen.preparing(revision) {
                return;
            }
            match Owner::spawn(source.clone(), screen.clone(), revision, origin) {
                Ok(owner) => self.owner = Some(owner),
                Err(reason) => screen.failed(revision, &reason),
            }
        }
        pub(crate) async fn changed(&mut self) {
            match &mut self.owner {
                Some(owner) => {
                    let _ = owner.updates.changed().await;
                }
                None => std::future::pending().await,
            }
        }
        pub(crate) async fn advance(&mut self) {
            self.close().await;
        }
        pub(crate) fn request_close(&self) {
            if let Some(owner) = &self.owner {
                owner.request_close();
            }
        }
        pub(crate) async fn close(&mut self) {
            if let Some(owner) = &mut self.owner {
                owner.close().await;
            }
            self.owner.take();
        }
        #[cfg(test)]
        pub(crate) fn proof(&self) -> Proof {
            self.owner.as_ref().unwrap().proof.clone()
        }
        #[cfg(test)]
        pub(crate) fn packet_proof(&self) -> Vec<(u64, bool, usize)> {
            self.owner.as_ref().unwrap().encoder.packet_proof()
        }
    }
    impl Drop for IdleScreen {
        fn drop(&mut self) {
            self.request_close();
        }
    }
}
#[cfg(windows)]
pub(crate) use platform::IdleScreen;

#[cfg(not(windows))]
pub(crate) struct IdleScreen;
#[cfg(not(windows))]
impl IdleScreen {
    pub(crate) fn new(_: &[Spec]) -> Self {
        Self
    }
    pub(crate) async fn reconcile(&mut self, _: Instant, _: &Screen, _: impl Fn() -> bool) {}
    pub(crate) async fn changed(&mut self) {
        std::future::pending().await
    }
    pub(crate) async fn advance(&mut self) {}
    pub(crate) fn request_close(&self) {}
    pub(crate) async fn close(&mut self) {}
}
