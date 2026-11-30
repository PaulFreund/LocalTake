//! Test-only factory reusing the independent SPS writer and structural fake.
//! The Rc session is constructed on the actual encoder thread, never sent.
use super::{Fake, Signal, State, sps};
use crate::{
    macos_screen::{Error, Result},
    video_encoder::{
        self, Settings, Time,
        macos::{Encoded, Session, screen::Screen},
    },
};
use std::{
    rc::Rc,
    sync::{Arc, Condvar, Mutex},
    thread::{self, ThreadId},
};

#[cfg(windows)]
#[path = "session_windows.rs"]
mod windows;

#[derive(Default)]
struct Gate {
    state: Mutex<(bool, bool)>,
    wake: Condvar,
}
impl Gate {
    fn wait(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 = true;
        self.wake.notify_all();
        while !state.1 {
            state = self.wake.wait(state).unwrap();
        }
    }
}
pub(crate) struct Block(Arc<Gate>);
impl Block {
    pub(crate) fn entered(&self) -> bool {
        self.0.state.lock().unwrap().0
    }
    pub(crate) fn open(&self) {
        self.0.state.lock().unwrap().1 = true;
        self.0.wake.notify_all();
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        self.open();
    }
}
#[derive(Default)]
struct Trace {
    threads: Vec<ThreadId>,
    creates: usize,
    encodes: usize,
    drops: usize,
    encode_block: Option<(usize, Arc<Gate>)>,
    drop_block: Option<Arc<Gate>>,
    factory_error: bool,
    periodic_idr: bool,
    #[cfg(windows)]
    windows_codec: bool,
}
#[derive(Clone)]
pub(crate) struct Factory {
    settings: Settings,
    codec: Arc<Mutex<State>>,
    trace: Arc<Mutex<Trace>>,
}
impl Factory {
    pub(crate) fn new(settings: Settings) -> Self {
        Self {
            settings,
            trace: Arc::new(Mutex::new(Trace::default())),
            codec: Arc::new(Mutex::new(State {
                sps: sps(
                    settings,
                    Signal {
                        constraints: 0x40,
                        ..Signal::default()
                    },
                ),
                pps: vec![0x68, 0xce, 0x80],
                inputs: Vec::new(),
                resets: 0,
                completes: 0,
                encode_error: None,
                complete_error: false,
            })),
        }
    }
    pub(crate) fn create(&self) -> Result<Screen<NonSend>> {
        let mut trace = self.trace.lock().unwrap();
        trace.creates += 1;
        trace.threads.push(thread::current().id());
        let fail = trace.factory_error;
        #[cfg(windows)]
        let windows_codec = trace.windows_codec;
        drop(trace);
        if fail {
            return Err(Error::Codec(video_encoder::Error::Platform(
                "synthetic factory",
                -19,
            )));
        }
        Screen::with_test_session(
            self.settings,
            NonSend {
                inner: Fake(self.codec.clone()),
                trace: self.trace.clone(),
                settings: self.settings,
                key_at: None,
                #[cfg(windows)]
                windows: if windows_codec {
                    let codec = windows::Codec::new(self.settings).map_err(Error::Codec)?;
                    let (sps, pps) = codec.parameters();
                    let mut state = self.codec.lock().unwrap();
                    state.sps = sps;
                    state.pps = pps;
                    Some(codec)
                } else {
                    None
                },
                _owner: Rc::new(()),
            },
        )
        .map_err(Error::Codec)
    }
    pub(crate) fn fail_factory(&self) {
        self.trace.lock().unwrap().factory_error = true;
    }
    pub(crate) fn periodic_idr(&self) {
        self.trace.lock().unwrap().periodic_idr = true;
    }
    /// Explicit ignored Windows-host interop only; old structural fixtures
    /// never open an OS codec unless their caller opts in before creation.
    #[cfg(windows)]
    pub(crate) fn real_windows(&self) {
        self.trace.lock().unwrap().windows_codec = true;
    }
    pub(crate) fn fail_encode(&self) {
        self.codec.lock().unwrap().encode_error =
            Some(video_encoder::Error::Platform("synthetic encode", -17));
    }
    pub(crate) fn fail_finish(&self) {
        self.codec.lock().unwrap().complete_error = true;
    }
    pub(crate) fn block_encode(&self, at: usize) -> Block {
        let gate = Arc::new(Gate::default());
        self.trace.lock().unwrap().encode_block = Some((at, gate.clone()));
        Block(gate)
    }
    pub(crate) fn block_drop(&self) -> Block {
        let gate = Arc::new(Gate::default());
        self.trace.lock().unwrap().drop_block = Some(gate.clone());
        Block(gate)
    }
    pub(crate) fn creates(&self) -> usize {
        self.trace.lock().unwrap().creates
    }
    pub(crate) fn drops(&self) -> usize {
        self.trace.lock().unwrap().drops
    }
    pub(crate) fn threads(&self) -> Vec<ThreadId> {
        self.trace.lock().unwrap().threads.clone()
    }
    pub(crate) fn inputs(&self) -> Vec<(Time, bool, Vec<u8>)> {
        self.codec.lock().unwrap().inputs.clone()
    }
    pub(crate) fn avcc(&self) -> Vec<u8> {
        let state = self.codec.lock().unwrap();
        let sps = &state.sps;
        let pps = &state.pps;
        let mut out = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
        out.extend_from_slice(&(sps.len() as u16).to_be_bytes());
        out.extend_from_slice(sps);
        out.push(1);
        out.extend_from_slice(&(pps.len() as u16).to_be_bytes());
        out.extend_from_slice(pps);
        out
    }
}
pub(crate) struct NonSend {
    inner: Fake,
    trace: Arc<Mutex<Trace>>,
    settings: Settings,
    key_at: Option<u64>,
    #[cfg(windows)]
    windows: Option<windows::Codec>,
    _owner: Rc<()>,
}
impl Session for NonSend {
    fn encode(&mut self, bytes: &[u8], time: Time, key: bool) -> video_encoder::Result<Encoded> {
        let block = {
            let mut trace = self.trace.lock().unwrap();
            trace.encodes += 1;
            trace.threads.push(thread::current().id());
            trace
                .encode_block
                .as_ref()
                .filter(|(at, _)| *at == trace.encodes)
                .map(|(_, gate)| gate.clone())
        };
        if let Some(block) = block {
            block.wait();
        }
        // Opt-in only: model the native codec's configured two-second GOP.
        // Old fixtures keep their exact requested-key behavior by default.
        let periodic = self.trace.lock().unwrap().periodic_idr;
        let key = key
            || periodic
                && self
                    .key_at
                    .is_none_or(|at| time.timestamp_us.saturating_sub(at) >= 2_000_000);
        #[cfg(windows)]
        if let Some(codec) = &mut self.windows {
            self.inner
                .0
                .lock()
                .unwrap()
                .inputs
                .push((time, key, bytes.to_vec()));
            let encoded = codec.encode(bytes, time, key)?;
            if key {
                self.key_at = Some(time.timestamp_us);
            }
            return Ok(encoded);
        }
        let mut encoded = self.inner.encode(bytes, time, key)?;
        if key {
            self.key_at = Some(time.timestamp_us);
        }
        // The base SPS fixture uses 16x16. This factory also exercises real
        // queue byte budgets with larger explicitly configured fake pictures.
        encoded.width = self.settings.width;
        encoded.height = self.settings.height;
        Ok(encoded)
    }
    fn complete(&mut self) -> video_encoder::Result<()> {
        self.trace
            .lock()
            .unwrap()
            .threads
            .push(thread::current().id());
        #[cfg(windows)]
        if let Some(codec) = &mut self.windows {
            return codec.complete();
        }
        self.inner.complete()
    }
    fn reset(&mut self) -> video_encoder::Result<()> {
        self.key_at = None;
        self.trace
            .lock()
            .unwrap()
            .threads
            .push(thread::current().id());
        #[cfg(windows)]
        if let Some(codec) = &mut self.windows {
            return codec.reset();
        }
        self.inner.reset()
    }
}
impl Drop for NonSend {
    fn drop(&mut self) {
        let block = {
            let mut trace = self.trace.lock().unwrap();
            trace.drops += 1;
            trace.threads.push(thread::current().id());
            trace.drop_block.clone()
        };
        if let Some(block) = block {
            block.wait();
        }
    }
}
