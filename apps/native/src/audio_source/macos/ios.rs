//! iOS registration policy for the shared Apple input queue. AVAudioSession's
//! main-thread owner selects and confirms the port; the queue uses that access
//! and exact format, with no queue device UID setter or fallback route.
use super::{Error, Result, events, ffi, input, queue::Callback};
use crate::ios_audio::session::Access;
use std::{ffi::c_void, mem::size_of, ptr, sync::Arc};

#[cfg(target_os = "ios")]
mod native;
#[cfg(target_os = "ios")]
pub(crate) use native::{run, spawn, spawn_live};
#[cfg(test)]
mod tests;

struct Api {
    get: unsafe extern "C" fn(*mut ffi::Queue, u32, *mut c_void, *mut u32) -> i32,
}
struct Binding {
    access: Access,
    stream: ffi::StreamFormat,
}
impl Binding {
    fn new(access: Access) -> Result<Self> {
        access.check()?;
        let settings = access.settings();
        settings.validate()?;
        let frame = u32::from(settings.channels) * 4;
        let stream = ffi::StreamFormat {
            sample_rate: f64::from(settings.sample_rate),
            format: u32::from_be_bytes(*b"lpcm"),
            flags: 9, // Native little-endian, packed, interleaved Float32.
            bytes_per_packet: frame,
            frames_per_packet: 1,
            bytes_per_frame: frame,
            channels: u32::from(settings.channels),
            bits: 32,
            reserved: 0,
        };
        input::Layout::from_stream(stream)?;
        Ok(Self { access, stream })
    }
    fn check(&self, api: &Api, queue: *mut ffi::Queue, running: bool) -> Result<()> {
        self.access.check()?;
        if queue.is_null() {
            return Err(Error::Unavailable);
        }
        let mut actual = ffi::StreamFormat::default();
        fixed(api, queue, ffi::STREAM_DESCRIPTION, &mut actual)?;
        if actual != self.stream {
            return Err(Error::Unavailable);
        }
        if running {
            let mut value = 0u32;
            fixed(api, queue, ffi::IS_RUNNING, &mut value)?;
            if value == 0 {
                return Err(Error::Unavailable);
            }
        }
        self.access.check()
    }
}
fn fixed<T>(api: &Api, queue: *mut ffi::Queue, property: u32, value: &mut T) -> Result<()> {
    // Only initialized ASBD/UInt32 storage, whose bit patterns are all valid.
    let mut bytes = size_of::<T>() as u32;
    let status = unsafe { (api.get)(queue, property, ptr::from_mut(value).cast(), &mut bytes) };
    if status != 0 {
        return Err(Error::Platform("iOS-AudioQueue-Formatprüfung", status));
    }
    if bytes as usize != size_of::<T>() {
        return Err(Error::Input);
    }
    Ok(())
}

#[derive(Clone)]
struct InputCallback<'a> {
    access: Access,
    data: Arc<Callback>,
    events: events::Token<'a>,
}
impl InputCallback<'_> {
    /// # Safety
    /// While admitted, pointers must cover the SDK callback's valid extents.
    /// The enqueue closure may borrow them only until this invocation returns.
    unsafe fn receive(
        &self,
        queue: *mut ffi::Queue,
        buffer: *mut ffi::QueueBuffer,
        stamp: *const ffi::Timestamp,
        count: u32,
        descriptions: *const ffi::PacketDescription,
        enqueue: impl FnOnce() -> Result<()>,
    ) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if !self.data.admit(self.events, queue) {
                return Ok(());
            }
            self.access.check()?;
            unsafe {
                self.data
                    .complete(buffer, stamp, count, descriptions.cast(), || {
                        self.access.check()?;
                        enqueue()
                    });
            }
            Ok(())
        }))
        .unwrap_or(Err(Error::Thread));
        if let Err(error) = result {
            self.data.fail(error);
        }
    }
}
