//! A lossy view of accepted originals. Completion facts fence activation;
//! their raw image clocks never become live presentation timestamps.
use super::*;
pub(super) struct Tap {
    input: live_camera::Input,
    origin: Instant,
    revision: Option<u64>,
    since: Instant,
}
impl Tap {
    pub(super) fn new(input: live_camera::Input, origin: Instant) -> Self {
        Self {
            input,
            origin,
            revision: None,
            since: Instant::now(),
        }
    }
    pub(super) fn before_read(&mut self, allowed: bool, failed: Option<u64>) {
        let next = allowed
            .then(|| self.input.screen_revision(self.origin))
            .flatten()
            .filter(|revision| Some(*revision) != failed);
        if next != self.revision {
            self.revision = next;
            self.since = Instant::now();
        }
    }
    pub(super) fn frame(&self, image: &stream::original::OriginalCopy) {
        if let Some(revision) = self.revision
            && image.plan().origin() == self.origin
            && image.info().timing().fact().bounds().0 >= self.since
        {
            self.input.frame_at_revision(
                image.settings(),
                image.info().timing().at_us(),
                image.bytes(),
                Some(revision),
            );
        }
    }
}
