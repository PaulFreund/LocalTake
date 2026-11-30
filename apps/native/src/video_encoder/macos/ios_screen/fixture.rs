//! Independent old SPS writer, structurally synthetic encoder output. Never
//! opens VideoToolbox. The Rc ensures the owner does not send its codec.
use super::{
    super::{Encoded, MediaTime, Session},
    Encoder,
};
use crate::{
    ios_screen::live,
    video_encoder::{self, Settings, Time},
};
use std::{
    rc::Rc,
    sync::{Arc, Condvar, Mutex},
    thread::{self, ThreadId},
};
#[derive(Default)]
pub(crate) struct Trace {
    pub threads: Vec<ThreadId>,
    pub creates: usize,
    pub drops: usize,
    pub inputs: Vec<(Time, bool, Vec<u8>)>,
    pub fail: bool,
    pub bad_sps: bool,
    pub block_encode: Option<Arc<Gate>>,
    pub block_drop: Option<Arc<Gate>>,
}
#[derive(Default)]
pub(crate) struct Gate(pub Mutex<(bool, bool)>, pub Condvar);
impl Gate {
    fn wait(&self) {
        let mut s = self.0.lock().unwrap();
        s.0 = true;
        self.1.notify_all();
        let (s, timed) = self
            .1
            .wait_timeout_while(s, std::time::Duration::from_secs(5), |s| !s.1)
            .unwrap();
        assert!(
            !timed.timed_out() && s.1,
            "new synthetic encoder gate deadline"
        );
    }
    pub(crate) fn entered(&self) -> bool {
        self.0.lock().unwrap().0
    }
    pub(crate) fn open(&self) {
        self.0.lock().unwrap().1 = true;
        self.1.notify_all();
    }
}
#[derive(Clone, Default)]
pub(crate) struct Factory(pub Arc<Mutex<Trace>>);
impl live::Factory for Factory {
    type Encoder = Encoder<Fake>;
    fn create(&self, settings: Settings) -> video_encoder::Result<Self::Encoder> {
        let mut trace = self.0.lock().unwrap();
        trace.creates += 1;
        trace.threads.push(thread::current().id());
        drop(trace);
        let avcc = super::super::screen::session_fixture::Factory::new(settings).avcc();
        let n = u16::from_be_bytes(avcc[6..8].try_into().unwrap()) as usize;
        let p = 8 + n + 1;
        let m = u16::from_be_bytes(avcc[p..p + 2].try_into().unwrap()) as usize;
        Encoder::with_test_session(
            settings,
            Fake {
                trace: self.0.clone(),
                settings,
                sps: avcc[8..8 + n].to_vec(),
                pps: avcc[p + 2..p + 2 + m].to_vec(),
                probe: true,
                _owner: Rc::new(()),
            },
        )
    }
}
pub(crate) struct Fake {
    trace: Arc<Mutex<Trace>>,
    settings: Settings,
    sps: Vec<u8>,
    pps: Vec<u8>,
    probe: bool,
    _owner: Rc<()>,
}
impl Session for Fake {
    fn encode(&mut self, bytes: &[u8], time: Time, key: bool) -> video_encoder::Result<Encoded> {
        let (fail, bad, block) = {
            let mut trace = self.trace.lock().unwrap();
            trace.threads.push(thread::current().id());
            trace.inputs.push((time, key, bytes.to_vec()));
            (
                trace.fail,
                trace.bad_sps,
                (!self.probe).then(|| trace.block_encode.clone()).flatten(),
            )
        };
        if let Some(block) = block {
            block.wait();
        }
        if fail {
            return Err(video_encoder::Error::Platform(
                "synthetic screen encoder",
                -17,
            ));
        }
        let mut sps = self.sps.clone();
        if bad {
            sps[1] = 100;
        }
        Ok(Encoded {
            pts: MediaTime::from_us(time.timestamp_us),
            duration: MediaTime::from_us(u64::from(time.duration_us)),
            dts: MediaTime::default(),
            width: self.settings.width,
            height: self.settings.height,
            sps,
            pps: self.pps.clone(),
            nal_width: 4,
            avc: vec![0, 0, 0, 2, if key { 0x65 } else { 0x41 }, 0x80],
        })
    }
    fn complete(&mut self) -> video_encoder::Result<()> {
        Ok(())
    }
    fn reset(&mut self) -> video_encoder::Result<()> {
        self.probe = false;
        Ok(())
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        let block = self.trace.lock().unwrap().block_drop.clone();
        if let Some(block) = block {
            block.wait();
        }
        let mut trace = self.trace.lock().unwrap();
        trace.threads.push(thread::current().id());
        trace.drops += 1;
    }
}
