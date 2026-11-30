//! Opt-in synthetic storage profiling, absent unless `originals-profiling` is
//! enabled. Fixed metadata counters on one owning thread; no paths or media.
use serde::Serialize;
use std::{cell::RefCell, marker::PhantomData, rc::Rc, time::Instant};

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[repr(usize)]
pub enum Phase {
    AudioVerify,
    SealPrepare,
    StagingSync,
    StagingHash,
    StagingVerify,
    SequencePublish,
    MediaPublish,
    MediaVerify,
    ReceiptPrepare,
    ReceiptPublish,
    ReceiptVerify,
}
pub const PHASES: [Phase; 11] = [
    Phase::AudioVerify,
    Phase::SealPrepare,
    Phase::StagingSync,
    Phase::StagingHash,
    Phase::StagingVerify,
    Phase::SequencePublish,
    Phase::MediaPublish,
    Phase::MediaVerify,
    Phase::ReceiptPrepare,
    Phase::ReceiptPublish,
    Phase::ReceiptVerify,
];
#[derive(Clone, Copy, Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cost {
    pub calls: u64,
    pub total_us: u64,
    pub max_us: u64,
}
#[derive(Clone, Copy, Default, Debug, Serialize)]
pub struct Snapshot {
    pub phases: [Cost; 11],
}
thread_local! { static ACTIVE: RefCell<Option<Snapshot>> = const { RefCell::new(None) }; }
/// A profile cannot be moved to another thread or replace an active profile.
/// Dropping it disables collection even if the measured operation unwinds.
pub struct Profile {
    active: bool,
    _owner_thread: PhantomData<Rc<()>>,
}
impl Profile {
    pub fn begin() -> Option<Self> {
        ACTIVE.with(|active| {
            let mut active = active.borrow_mut();
            if active.is_some() {
                return None;
            }
            *active = Some(Snapshot::default());
            Some(Self {
                active: true,
                _owner_thread: PhantomData,
            })
        })
    }
    pub fn finish(mut self) -> Snapshot {
        self.active = false;
        ACTIVE.with(|active| active.borrow_mut().take().expect("own profile"))
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        if self.active {
            ACTIVE.with(|active| {
                active.borrow_mut().take();
            });
        }
    }
}
pub(crate) fn measure<T>(phase: Phase, operation: impl FnOnce() -> T) -> T {
    if !ACTIVE.with(|active| active.borrow().is_some()) {
        return operation();
    }
    let start = Instant::now();
    let result = operation();
    let elapsed = start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    ACTIVE.with(|active| {
        if let Some(active) = active.borrow_mut().as_mut() {
            let cost = &mut active.phases[phase as usize];
            cost.calls = cost.calls.saturating_add(1);
            cost.total_us = cost.total_us.saturating_add(elapsed);
            cost.max_us = cost.max_us.max(elapsed);
        }
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles_are_thread_local_non_nested_and_keep_operation_results() {
        assert_eq!(measure(Phase::StagingSync, || Err::<(), _>(7)), Err(7));
        let profile = Profile::begin().unwrap();
        assert!(Profile::begin().is_none());
        assert_eq!(measure(Phase::StagingSync, || Err::<(), _>(9)), Err(9));
        std::thread::spawn(|| {
            let child = Profile::begin().unwrap();
            measure(Phase::StagingHash, || ());
            let counts = child.finish();
            assert_eq!(counts.phases[Phase::StagingHash as usize].calls, 1);
            assert_eq!(counts.phases[Phase::StagingSync as usize].calls, 0);
        })
        .join()
        .unwrap();
        let counts = profile.finish();
        assert_eq!(counts.phases[Phase::StagingSync as usize].calls, 1);
        assert_eq!(counts.phases[Phase::StagingHash as usize].calls, 0);
        assert!(Profile::begin().is_some());
    }
    #[test]
    fn unwinding_an_operation_cannot_leave_a_profile_active() {
        let result = std::panic::catch_unwind(|| {
            let _profile = Profile::begin().unwrap();
            measure(Phase::MediaVerify, || panic!("synthetic profile unwind"));
        });
        assert!(result.is_err());
        let next = Profile::begin().unwrap().finish();
        assert_eq!(next.phases.iter().map(|c| c.calls).sum::<u64>(), 0);
    }
    #[test]
    fn real_audio_commit_and_corrupt_payload_keep_checks_and_publication_order() {
        use crate::{
            original_tests::{epoch, fixture},
            originals::{Archive, OriginalError},
        };
        use std::io::{Seek, SeekFrom, Write};
        let root = tempfile::tempdir().unwrap();
        let archive = Archive::open(root.path()).unwrap();
        let (recording, track) = fixture();
        let mut writer = archive.audio(&recording, &track, 0, 0).unwrap();
        writer.samples(&[0.25, -0.5].repeat(1024)).unwrap();
        let profile = Profile::begin().unwrap();
        let mut stages = Vec::new();
        writer.finish(|stage| stages.push(stage)).unwrap();
        let costs = profile.finish();
        assert!(costs.phases.iter().all(|c| c.calls == 1));
        assert_eq!(stages.len(), 3);
        assert_eq!(
            archive
                .scan(recording.recording_id, recording.participant_id)
                .unwrap()
                .segments
                .len(),
            1
        );

        let mut writer = archive.audio(&recording, &track, 1, 1024).unwrap();
        writer.samples(&[0.25, -0.5].repeat(1024)).unwrap();
        let pending = std::fs::read_dir(epoch(root.path(), &recording, &track))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with(".uncommitted-")
                    && p.extension().is_some_and(|e| e == "wav")
            })
            .unwrap();
        let mut tamper = std::fs::OpenOptions::new()
            .write(true)
            .open(pending)
            .unwrap();
        tamper.seek(SeekFrom::Start(56)).unwrap();
        tamper.write_all(&0.75f32.to_le_bytes()).unwrap();
        drop(tamper);
        let profile = Profile::begin().unwrap();
        let mut published = false;
        assert!(matches!(
            writer.finish(|_| published = true),
            Err(OriginalError::Checksum)
        ));
        let costs = profile.finish();
        assert!(!published);
        assert_eq!(costs.phases[Phase::AudioVerify as usize].calls, 1);
        assert_eq!(costs.phases.iter().map(|c| c.calls).sum::<u64>(), 1);
        assert_eq!(
            archive
                .scan(recording.recording_id, recording.participant_id)
                .unwrap()
                .segments
                .len(),
            1
        );
    }
}
