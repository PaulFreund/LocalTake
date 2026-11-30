//! ReplayKit's NSInteger values are distinct from the internal sample kinds.
//! SDK constants are checked against both real iOS SDKs by the ABI probe.
use super::{Callbacks, Result, borrowed};
impl Callbacks {
    pub(super) fn replaykit_sample(
        &self,
        kind: isize,
        failed: bool,
        video: impl for<'callback> FnOnce(borrowed::Video<'callback>) -> Result<()>,
    ) -> bool {
        let internal = match kind {
            1 => 0, // RPSampleBufferTypeVideo
            2 => 1, // RPSampleBufferTypeAudioApp
            3 => 2, // RPSampleBufferTypeAudioMic
            _ => -1,
        };
        self.borrowed(internal, failed, video)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ios_screen::{Backend, Consent, Error, Owner, Phase};
    use localtake_native_core::Lifecycle;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    struct Fake {
        callbacks: Arc<Mutex<Option<Callbacks>>>,
        pending: bool,
        stops: Arc<AtomicUsize>,
    }
    impl Backend for Fake {
        fn start(&mut self, cb: Callbacks) -> Result<()> {
            *self.callbacks.lock().unwrap() = Some(cb.clone());
            if !self.pending {
                cb.started(Ok(()));
            }
            Ok(())
        }
        fn check(&self) -> Result<()> {
            Ok(())
        }
        fn stop(&mut self, cb: Callbacks) {
            self.stops.fetch_add(1, Ordering::AcqRel);
            cb.stopped(Ok(()));
        }
    }
    fn owner(pending: bool) -> (Owner<Fake>, Callbacks, Arc<AtomicBool>, Arc<AtomicUsize>) {
        let callbacks = Arc::new(Mutex::new(None));
        let gate = Arc::new(AtomicBool::new(false));
        let stops = Arc::new(AtomicUsize::new(0));
        let owner = Owner::start(
            Consent::app_screen(Lifecycle::default()).unwrap(),
            gate.clone(),
            Fake {
                callbacks: callbacks.clone(),
                pending,
                stops: stops.clone(),
            },
            Arc::new(|| {}),
        )
        .unwrap();
        let cb = callbacks.lock().unwrap().clone().unwrap();
        (owner, cb, gate, stops)
    }
    #[test]
    fn actual_sdk_video_one_enters_borrowed_gate_and_audio_two_three_never_reads_a_sample() {
        let (mut owner, cb, gate, stops) = owner(true);
        assert!(!cb.replaykit_sample(1, false, |_| panic!("pending start read")));
        cb.started(Ok(()));
        let mut video = 0;
        assert!(cb.replaykit_sample(1, false, |_| {
            video += 1;
            Ok(())
        }));
        for kind in [2, 3] {
            assert!(!cb.replaykit_sample(kind, false, |_| panic!("audio pointer read")));
        }
        assert!(cb.replaykit_sample(1, false, |_| {
            video += 1;
            Ok(())
        }));
        assert_eq!(video, 2);
        assert_eq!(owner.poll(), Phase::Running);
        cb.0.close(None);
        assert_eq!(owner.poll(), Phase::Ended(Ok(())));
        assert!(!cb.replaykit_sample(1, false, |_| panic!("late video read")));
        assert_eq!(stops.load(Ordering::Acquire), 1);
        assert!(!gate.load(Ordering::Acquire));
    }
    #[test]
    fn zero_unknown_and_sdk_error_close_before_borrowing_and_still_require_real_owner_retirement() {
        for (kind, failed, error) in [
            (0, false, Error::Sample),
            (-1, false, Error::Sample),
            (4, false, Error::Sample),
            (isize::MAX, false, Error::Sample),
            (isize::MIN, false, Error::Sample),
            (1, true, Error::Platform),
            (2, true, Error::Platform),
        ] {
            let (mut owner, cb, gate, stops) = owner(false);
            assert!(!cb.replaykit_sample(kind, failed, |_| panic!("invalid SDK sample read")));
            assert!(gate.load(Ordering::Acquire));
            assert_eq!(stops.load(Ordering::Acquire), 0);
            assert_eq!(owner.poll(), Phase::Ended(Err(error)));
            assert!(!gate.load(Ordering::Acquire));
            assert_eq!(stops.load(Ordering::Acquire), 1);
        }
    }
}
