//! Windows multimedia scheduling for audio worker threads. Live audio uses
//! small endpoint buffers (30 ms output, ~10 ms capture periods); under UI,
//! video and network load a normal-priority thread can miss them. MMCSS
//! "Pro Audio" raises only the calling thread for as long as the guard lives.
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW},
    },
    core::w,
};

pub(crate) struct ProAudio(Option<HANDLE>);
impl ProAudio {
    /// Best effort: without the MMCSS service the thread keeps its priority.
    pub(crate) fn enter() -> Self {
        let mut index = 0u32;
        Self(unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut index) }.ok())
    }
    #[cfg(test)]
    fn active(&self) -> bool {
        self.0.is_some()
    }
}
impl Drop for ProAudio {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pro_audio_registers_and_reverts_on_the_calling_thread() {
        std::thread::spawn(|| {
            let guard = super::ProAudio::enter();
            // The MMCSS service runs on desktop Windows; reverting must not fail.
            assert!(guard.active());
            drop(guard);
            let again = super::ProAudio::enter();
            assert!(again.active());
        })
        .join()
        .unwrap();
    }
}
