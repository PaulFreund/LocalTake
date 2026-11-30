//! Build an unused disposable filter/codec on its worker before capture starts.
//! No PCM priming, source publication, archive access or work on the room task.
use super::{Mailbox, Resampler, opus_encoder};
use std::sync::atomic::Ordering;

pub(super) struct Resources {
    pub revision: u64,
    pub filter: Resampler,
    pub encoder: opus_encoder::Encoder,
}
fn cancelled(mailbox: &Mailbox, revision: u64) -> bool {
    mailbox.closed.load(Ordering::Acquire) || mailbox.audio.capture_revision() != Some(revision)
}
pub(super) fn prepare(
    mailbox: &Mailbox,
    revision: u64,
) -> Result<Option<Resources>, opusic_c::ErrorCode> {
    if cancelled(mailbox, revision) {
        return Ok(None);
    }
    #[cfg(all(target_os = "android", debug_assertions))]
    let filter_start = std::time::Instant::now();
    let filter = Resampler::new(mailbox.settings.sample_rate, 0);
    #[cfg(all(target_os = "android", debug_assertions))]
    let filter_ns = filter_start.elapsed().as_nanos();
    // Native constructors finish on this owner; cancellation is checked between
    // phases and after the codec call. Closing still waits for the actual join.
    if cancelled(mailbox, revision) {
        return Ok(None);
    }
    #[cfg(all(target_os = "android", debug_assertions))]
    let opus_start = std::time::Instant::now();
    let encoder = opus_encoder::Encoder::new()?;
    #[cfg(all(target_os = "android", debug_assertions))]
    let opus_ns = opus_start.elapsed().as_nanos();
    if cancelled(mailbox, revision) {
        return Ok(None);
    }
    #[cfg(all(target_os = "android", debug_assertions))]
    super::super::android_platform::audio_diagnostic(&format!(
        "live prepared filter_ns={filter_ns} opus_ns={opus_ns}"
    ));
    Ok(Some(Resources {
        revision,
        filter,
        encoder,
    }))
}
