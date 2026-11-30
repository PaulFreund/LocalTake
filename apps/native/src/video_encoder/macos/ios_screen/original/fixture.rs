//! Structural output only; never opens VideoToolbox or claims a clock mapping.
//! Rc makes codec ownership local to its constructing/encoding/dropping thread.
use super::Encoder;
pub(crate) use crate::video_encoder::macos::ios_screen::fixture::Gate;
use crate::video_encoder::{
    self, Settings, Time,
    macos::{Encoded, MediaTime, Session},
};
use std::{
    rc::Rc,
    sync::{Arc, Mutex},
    thread::{self, ThreadId},
    time::Duration,
};

#[derive(Default)]
pub(crate) struct Trace {
    pub threads: Vec<ThreadId>,
    pub creates: usize,
    pub drops: usize,
    pub inputs: Vec<(Time, bool, Vec<u8>)>,
    pub bad_sps: bool,
    pub bad_pts: bool,
    pub fail: bool,
    pub block_drop: Option<Arc<Gate>>,
}
#[derive(Clone, Default)]
pub(crate) struct Factory(pub Arc<Mutex<Trace>>);
impl Factory {
    pub(crate) fn create(&self, settings: Settings) -> video_encoder::Result<Encoder<Fake>> {
        settings.frame_bytes()?;
        let avcc =
            crate::video_encoder::macos::screen::session_fixture::Factory::new(settings).avcc();
        let n = u16::from_be_bytes(avcc[6..8].try_into().unwrap()) as usize;
        let p = 8 + n + 1;
        let m = u16::from_be_bytes(avcc[p..p + 2].try_into().unwrap()) as usize;
        let mut trace = self.0.lock().unwrap();
        trace.creates += 1;
        trace.threads.push(thread::current().id());
        drop(trace);
        Encoder::with_session(
            settings,
            Fake {
                trace: self.0.clone(),
                settings,
                sps: avcc[8..8 + n].to_vec(),
                pps: avcc[p + 2..p + 2 + m].to_vec(),
                _local: Rc::new(()),
            },
        )
    }
}
pub(crate) struct Fake {
    trace: Arc<Mutex<Trace>>,
    settings: Settings,
    sps: Vec<u8>,
    pps: Vec<u8>,
    _local: Rc<()>,
}
impl Session for Fake {
    fn encode(&mut self, bytes: &[u8], time: Time, key: bool) -> video_encoder::Result<Encoded> {
        let (bad_sps, bad_pts, fail) = {
            let mut trace = self.trace.lock().unwrap();
            trace.threads.push(thread::current().id());
            trace.inputs.push((time, key, bytes.to_vec()));
            (trace.bad_sps, trace.bad_pts, trace.fail)
        };
        if fail {
            return Err(video_encoder::Error::Platform(
                "synthetic original codec",
                -17,
            ));
        }
        let mut sps = self.sps.clone();
        if bad_sps {
            sps[1] = 100;
        }
        Ok(Encoded {
            pts: MediaTime::from_us(time.timestamp_us + u64::from(bad_pts)),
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
        Ok(())
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        let block = self.trace.lock().unwrap().block_drop.clone();
        if let Some(gate) = block {
            let mut state = gate.0.lock().unwrap();
            state.0 = true;
            gate.1.notify_all();
            let (state, timeout) = gate
                .1
                .wait_timeout_while(state, Duration::from_secs(5), |s| !s.1)
                .unwrap();
            assert!(
                !timeout.timed_out() && state.1,
                "original codec destructor deadline"
            );
        }
        let mut trace = self.trace.lock().unwrap();
        trace.threads.push(thread::current().id());
        trace.drops += 1;
    }
}
