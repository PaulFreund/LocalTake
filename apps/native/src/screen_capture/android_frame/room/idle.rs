//! Optional room Live before Prepare. It borrows one qualified latest consumer
//! from the existing SDK Owner. Original admission/writer/timeline stay separate.
use super::*;
use localtake_native_core::live::Screen;

#[derive(Default)]
pub(super) struct Idle {
    stream: Option<stream::Stream>,
    encoder: Option<live_camera::Worker>,
    input: Option<live_camera::Input>,
    revision: Option<u64>,
    failed: Option<u64>,
    since: Option<Instant>,
    next_read: Option<Instant>,
    retiring: bool,
}
impl Idle {
    pub(super) fn poll_interval(&self) -> Duration {
        if self.stream.is_some() || self.revision.is_some() {
            Duration::from_millis(20)
        } else {
            Duration::from_millis(250)
        }
    }
    fn retire_stream(&mut self) {
        if let Some(stream) = &self.stream {
            stream.request_close();
            self.retiring = true;
        }
    }
    fn failed(
        &mut self,
        screen: &Screen,
        revision: u64,
        shared: &Shared,
        reason: &dyn std::fmt::Display,
    ) {
        screen.failed(revision, &format!("Screen live vor der Aufnahme fehlgeschlagen: {reason} Live pausieren und fortsetzen. Die Originalfreigabe bleibt getrennt."));
        self.failed = Some(revision);
        *shared.failed_live.lock().unwrap() = Some(revision);
        self.retire_stream();
    }
    pub(super) fn tick(&mut self, owner: &owner::Owner, shared: &Shared) {
        let Some(screen) = shared.idle_screen.lock().unwrap().clone() else {
            return;
        };
        let revision = shared
            .live_allowed
            .load(Ordering::Acquire)
            .then(|| screen.capture_revision())
            .flatten();
        if revision != self.revision {
            self.revision = revision;
            // A pre-activation SDK completion can never seed a fresh Live epoch.
            self.since = Some(Instant::now());
            if let Some(revision) = revision.filter(|r| Some(*r) != self.failed) {
                screen.preparing(revision);
            }
        }
        if revision.is_none() || revision == self.failed || !screen.state().error.is_empty() {
            self.retire_stream();
        }
        if self.retiring {
            if self
                .stream
                .as_ref()
                .is_some_and(|s| s.retirement().is_some())
            {
                self.stream.take();
                self.retiring = false;
                self.next_read = None;
            } else {
                return;
            }
        }
        let Some(revision) = revision.filter(|r| Some(*r) != self.failed) else {
            return;
        };
        // The codec worker latches its failed epoch. Only an explicit fresh
        // room revision may retry; clear neither failure nor original state here.
        if !screen.state().error.is_empty() {
            self.failed = Some(revision);
            *shared.failed_live.lock().unwrap() = Some(revision);
            return;
        }
        let profile = Profile::new(shared.size.0, shared.size.1, Quality::P2160)
            .expect("Channel size validated");
        if self.encoder.is_none() {
            #[cfg(test)]
            let spawned = match shared.live_codec.lock().unwrap().clone() {
                Some(codec) => live_camera::Worker::spawn_screen_test(
                    screen.clone(),
                    profile.settings(),
                    shared.origin,
                    codec,
                ),
                None => live_camera::Worker::spawn_screen(
                    screen.clone(),
                    profile.settings(),
                    shared.origin,
                ),
            };
            #[cfg(not(test))]
            let spawned = live_camera::Worker::spawn_screen(
                screen.clone(),
                profile.settings(),
                shared.origin,
            );
            match spawned {
                Ok((worker, input)) => {
                    let c = shared.lock();
                    if c.closing || c.opened {
                        input.close();
                        drop(c);
                        drop(worker); // actual codec join on the producer, never Main
                        return;
                    }
                    *shared.idle_live.lock().unwrap() = Some(input.clone());
                    self.input = Some(input);
                    self.encoder = Some(worker);
                }
                Err(reason) => {
                    self.failed(&screen, revision, shared, &reason);
                    return;
                }
            }
        }
        if self.stream.is_none() {
            match stream::Stream::acquire(owner, profile, shared.origin, false) {
                Ok(stream) => self.stream = Some(stream),
                Err(reason) => {
                    self.failed(&screen, revision, shared, &reason);
                    return;
                }
            }
        }
        // Throttle full-size conversion as well as the small encoder queue.
        // The SDK latest slot remains bounded to one source image.
        if self.next_read.is_some_and(|at| Instant::now() < at) {
            return;
        }
        self.next_read = Some(Instant::now() + Duration::from_millis(67));
        match self.stream.as_mut().unwrap().next(Instant::now()) {
            Ok(Some(picture)) => {
                if shared.live_allowed.load(Ordering::Acquire)
                    && screen.capture_revision() == Some(revision)
                    && self
                        .since
                        .is_some_and(|at| picture.timing().fact().bounds().0 >= at)
                {
                    self.input.as_ref().unwrap().frame_at_revision(
                        picture.settings(),
                        picture.timing().at_us(),
                        picture.bytes(),
                        Some(revision),
                    );
                }
            }
            Ok(None) => {}
            Err(reason) => self.failed(&screen, revision, shared, &reason),
        }
    }
    pub(super) fn finish(&mut self, shared: &Shared) {
        // Retire publication before any native drain or destructor can block.
        shared.close_idle_live();
        if let Some(worker) = &self.encoder {
            worker.request_close();
        }
        self.retire_stream();
        if let Some(stream) = self.stream.take() {
            while stream
                .wait_retired(Instant::now() + Duration::from_millis(20))
                .is_none()
            {}
        }
        self.input.take();
        // Worker Drop retains and joins the actual codec thread. A subsequent
        // Original/live encoder cannot start before this destructor returns.
        self.encoder.take();
        // Prepare is not user consent for retry. Carry a failed idle epoch
        // across the actual codec join into the Take's separate lossy tap.
        if let Some(screen) = shared.idle_screen.lock().unwrap().as_ref()
            && !screen.state().error.is_empty()
        {
            *shared.failed_live.lock().unwrap() = screen.capture_revision();
        }
    }
}
