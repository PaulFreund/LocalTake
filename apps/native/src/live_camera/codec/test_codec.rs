//! Explicit synthetic codec edge for the actual live worker. No native codec,
//! device or decodable AVC is claimed. The codec itself is !Send.
use super::*;
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Condvar, Mutex},
    thread::ThreadId,
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Create,
    Prime,
    Description,
    Keyframe,
    Push,
    Packet,
}
#[derive(Clone, Default)]
pub(crate) struct Snapshot {
    pub(crate) attempts: usize,
    pub(crate) created: usize,
    pub(crate) primed: usize,
    pub(crate) pushes: usize,
    pub(crate) drops: usize,
    pub(crate) drop_entered: usize,
    pub(crate) key_requests: usize,
    pub(crate) screen: bool,
    pub(crate) settings: Option<(u32, u32, u32, u32, u32)>,
    pub(crate) frames: Vec<(u64, bool, usize)>,
    /// Live bitrate changes requested while encoding.
    pub(crate) bitrates: Vec<u32>,
}
#[derive(Default)]
struct State {
    proof: Snapshot,
    hold_push: bool,
    hold_drop: bool,
    fail_push: bool,
    failure: Option<Failure>,
    next_push_failure: bool,
}
#[derive(Clone, Default)]
pub(crate) struct Test(Arc<(Mutex<State>, Condvar)>);
impl Test {
    pub(crate) fn fail(&self, failure: Option<Failure>) {
        self.0.0.lock().unwrap().failure = failure;
    }
    pub(crate) fn fail_next_push(&self) {
        self.0.0.lock().unwrap().next_push_failure = true;
    }
    pub(crate) fn hold_push(&self, enabled: bool) {
        self.0.0.lock().unwrap().hold_push = enabled;
        self.0.1.notify_all();
    }
    pub(crate) fn hold_drop(&self, enabled: bool) {
        self.0.0.lock().unwrap().hold_drop = enabled;
        self.0.1.notify_all();
    }
    pub(crate) fn fail_push(&self, enabled: bool) {
        self.0.0.lock().unwrap().fail_push = enabled;
        self.0.1.notify_all();
    }
    pub(crate) fn snapshot(&self) -> Snapshot {
        self.0.0.lock().unwrap().proof.clone()
    }
    pub(crate) fn wait(&self, predicate: impl Fn(&Snapshot) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        self.wait_until(end, predicate);
    }
    fn wait_until(&self, end: Instant, predicate: impl Fn(&Snapshot) -> bool) {
        let mut s = self.0.0.lock().unwrap();
        while !predicate(&s.proof) {
            let Some(left) = end.checked_duration_since(Instant::now()) else {
                // Report the original timeout without poisoning the mutex
                // needed by the release guard and actual codec destructor.
                drop(s);
                panic!("synthetic live codec deadline");
            };
            s = self.0.1.wait_timeout(s, left).unwrap().0;
        }
    }
    pub(super) fn create(&self, settings: Settings, screen: bool) -> Result<Encoder> {
        let count = settings.frame_bytes()?;
        // Same size bounds as the real Windows live encoders (level 5.1, see
        // the real-encoder test; B33's 1080p once passed here but failed
        // there). Rates follow the link within the bands of the size steps.
        assert!(
            settings.rate_num == if screen { 15 } else { 30 }
                && settings.rate_den == 1
                && if screen {
                    settings.width <= 3840
                        && settings.height <= 2160
                        && (300_000..=16_000_000).contains(&settings.bitrate)
                } else {
                    settings.width <= 1920
                        && settings.height <= 1080
                        && (150_000..=5_000_000).contains(&settings.bitrate)
                        && (settings.width > 640
                            || settings.height > 360
                            || settings.bitrate <= 1_200_000)
                }
        );
        let mut s = self.0.0.lock().unwrap();
        s.proof.attempts += 1;
        if s.failure == Some(Failure::Create) {
            return Err(video_encoder::Error::Bitstream);
        }
        s.proof.created += 1;
        s.proof.screen = screen;
        s.proof.settings = Some((
            settings.width,
            settings.height,
            settings.rate_num,
            settings.rate_den,
            settings.bitrate,
        ));
        self.0.1.notify_all();
        Ok(Encoder {
            test: self.clone(),
            thread: std::thread::current().id(),
            bytes: count,
            first: true,
            key: false,
            description: video_encoder::Config::from_annex_b(&[
                0, 0, 0, 1, 0x67, 66, 0xe0, 31, 0x80, 0, 0, 0, 1, 0x68, 0x80,
            ])?
            .description()
            .to_vec(),
            end: None,
            _local: Rc::new(Cell::new(0)),
        })
    }
}
pub(crate) struct Encoder {
    test: Test,
    thread: ThreadId,
    bytes: usize,
    first: bool,
    key: bool,
    description: Vec<u8>,
    /// Like the real encoders: each picture starts where the previous ended.
    end: Option<u64>,
    _local: Rc<Cell<u8>>,
}
impl Encoder {
    fn check(&self) {
        assert_eq!(self.thread, std::thread::current().id());
    }
    pub(super) fn prime(&mut self) -> Result<()> {
        self.check();
        let mut s = self.test.0.0.lock().unwrap();
        s.proof.primed += 1;
        if s.failure == Some(Failure::Prime) {
            return Err(video_encoder::Error::Bitstream);
        }
        drop(s);
        self.test.0.1.notify_all();
        Ok(())
    }
    pub(super) fn description(&self) -> Result<&[u8]> {
        self.check();
        if self.test.0.0.lock().unwrap().failure == Some(Failure::Description) {
            return Err(video_encoder::Error::Bitstream);
        }
        Ok(&self.description)
    }
    pub(super) fn set_bitrate(&mut self, bitrate: u32) -> Result<()> {
        self.check();
        let mut s = self.test.0.0.lock().unwrap();
        if s.proof.bitrates.len() < 64 {
            s.proof.bitrates.push(bitrate);
        }
        drop(s);
        self.test.0.1.notify_all();
        Ok(())
    }
    pub(super) fn request_keyframe(&mut self) -> Result<()> {
        self.check();
        let mut s = self.test.0.0.lock().unwrap();
        s.proof.key_requests += 1;
        if s.failure == Some(Failure::Keyframe) {
            return Err(video_encoder::Error::Bitstream);
        }
        self.key = true;
        Ok(())
    }
    pub(super) fn push(
        &mut self,
        bytes: &[u8],
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        self.check();
        assert_eq!(bytes.len(), self.bytes);
        if time.duration_us == 0 || self.end.is_some_and(|end| end != time.timestamp_us) {
            return Err(video_encoder::Error::Timing);
        }
        self.end = Some(time.timestamp_us + u64::from(time.duration_us));
        let mut s = self.test.0.0.lock().unwrap();
        s.proof.pushes += 1;
        let fail_once = std::mem::take(&mut s.next_push_failure);
        self.test.0.1.notify_all();
        while s.hold_push {
            s = self.test.0.1.wait(s).unwrap();
        }
        if fail_once || s.fail_push || s.failure == Some(Failure::Push) {
            return Err(video_encoder::Error::Bitstream);
        }
        let key = std::mem::take(&mut self.first) || std::mem::take(&mut self.key);
        let packet = if s.failure == Some(Failure::Packet) {
            vec![0]
        } else {
            vec![0, 0, 0, 2, if key { 0x65 } else { 0x41 }, 0x80]
        };
        if s.proof.frames.len() < 128 {
            s.proof.frames.push((time.timestamp_us, key, bytes.len()));
        }
        drop(s);
        sink(Packet {
            timestamp_us: time.timestamp_us,
            duration_us: time.duration_us,
            key,
            bytes: packet,
        })
    }
}
impl Drop for Encoder {
    fn drop(&mut self) {
        self.check();
        let mut s = self.test.0.0.lock().unwrap();
        s.proof.drop_entered += 1;
        self.test.0.1.notify_all();
        while s.hold_drop {
            s = self.test.0.1.wait(s).unwrap();
        }
        s.proof.drops += 1;
        self.test.0.1.notify_all();
    }
}

#[test]
fn expired_synthetic_wait_does_not_poison_codec_cleanup() {
    let test = Test::default();
    let encoder = test
        .create(
            Settings {
                width: 16,
                height: 16,
                rate_num: 15,
                rate_den: 1,
                bitrate: 750_000,
            },
            true,
        )
        .unwrap();
    let failed = std::panic::catch_unwind(|| test.wait_until(Instant::now(), |_| false));
    assert!(failed.is_err());
    test.hold_push(false);
    test.hold_drop(false);
    drop(encoder);
    assert_eq!(test.snapshot().created, 1);
    assert_eq!(test.snapshot().drops, 1);
}
