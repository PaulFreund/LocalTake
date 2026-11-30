//! Fixed owned block pool between a future serial AudioQueue callback and the
//! existing source worker. Normal publication copies bytes and uses try calls;
//! it never encodes, writes files, allocates a block, or waits for capacity.
use super::{Error, Packet, Result, Settings, ffi};
use crossbeam_channel::{Receiver, Sender, TryRecvError, bounded};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU8, Ordering},
};

pub(super) const SLOTS: usize = 8;
const MAX_POSITION: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub settings: Settings,
    pub frames: usize,
    pub bytes: usize,
}
impl Layout {
    pub(super) fn from_stream(stream: ffi::StreamFormat) -> Result<Self> {
        if stream.format != u32::from_be_bytes(*b"lpcm")
            || stream.flags != 9 // float + packed, little-endian and interleaved
            || !stream.sample_rate.is_finite()
            || stream.sample_rate.fract() != 0.0
            || !(8000.0..=192000.0).contains(&stream.sample_rate)
            || !(1..=8).contains(&stream.channels)
            || stream.bits != 32 || stream.frames_per_packet != 1
            || stream.bytes_per_frame != stream.channels * 4
            || stream.bytes_per_packet != stream.bytes_per_frame || stream.reserved != 0
        {
            return Err(Error::Input);
        }
        Self::new(Settings {
            sample_rate: stream.sample_rate as u32,
            channels: stream.channels as u16,
        })
    }
    pub(super) fn new(settings: Settings) -> Result<Self> {
        settings.validate()?;
        let frames = (settings.sample_rate as usize / 50).min(4096);
        let bytes = frames * usize::from(settings.channels) * 4;
        Ok(Self {
            settings,
            frames,
            bytes,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Timebase {
    numerator: u32,
    denominator: u32,
}
impl Timebase {
    pub(super) fn new(numerator: u32, denominator: u32) -> Result<Self> {
        if numerator == 0 || denominator == 0 {
            return Err(Error::Timestamp);
        }
        Ok(Self {
            numerator,
            denominator,
        })
    }
    pub(super) fn hns(self, ticks: u64) -> Result<u64> {
        if ticks == 0 {
            return Err(Error::Timestamp);
        }
        let value =
            u128::from(ticks) * u128::from(self.numerator) / u128::from(self.denominator) / 100;
        u64::try_from(value)
            .ok()
            .filter(|v| *v > 0)
            .ok_or(Error::Timestamp)
    }
}

#[derive(Clone, Copy, Default)]
struct Stamp {
    position: u64,
    hns: u64,
    frames: u32,
}
struct Block {
    bytes: Box<[u8]>,
    used: usize,
    stamp: Stamp,
}
struct Gate {
    closed: AtomicBool,
    error: AtomicU8,
}
impl Gate {
    fn fail(&self, error: Error) -> Error {
        let code = match error {
            Error::Timestamp => 2,
            Error::Worker(super::audio_worker::Error::Capacity) => 3,
            Error::Thread => 4,
            Error::Unavailable => 5,
            _ => 1,
        };
        let _ = self
            .error
            .compare_exchange(0, code, Ordering::AcqRel, Ordering::Acquire);
        self.closed.store(true, Ordering::Release);
        error
    }
    fn error(&self) -> Result<()> {
        match self.error.load(Ordering::Acquire) {
            0 => Ok(()),
            2 => Err(Error::Timestamp),
            3 => Err(Error::Worker(super::audio_worker::Error::Capacity)),
            4 => Err(Error::Thread),
            5 => Err(Error::Unavailable),
            _ => Err(Error::Input),
        }
    }
}

#[derive(Clone)]
pub(super) struct Producer {
    layout: Layout,
    timebase: Timebase,
    free: Receiver<Block>,
    ready: Sender<Block>,
    gate: Arc<Gate>,
}
pub(super) struct Consumer {
    layout: Layout,
    ready: Receiver<Block>,
    free: Sender<Block>,
    gate: Arc<Gate>,
}
pub(super) struct Lease {
    block: Option<Block>,
    free: Sender<Block>,
}
impl Lease {
    pub(super) fn packet(&self) -> Packet<'_> {
        let b = self.block.as_ref().unwrap();
        Packet {
            position: b.stamp.position,
            qpc_hns: b.stamp.hns,
            frames: b.stamp.frames,
            flags: 0,
            bytes: Some(&b.bytes[..b.used]),
        }
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(b) = self.block.take() {
            let _ = self.free.try_send(b);
        }
    }
}
pub(super) fn pool(stream: ffi::StreamFormat, timebase: Timebase) -> Result<(Producer, Consumer)> {
    let layout = Layout::from_stream(stream)?;
    let (free_tx, free_rx) = bounded(SLOTS);
    let (ready_tx, ready_rx) = bounded(SLOTS);
    for _ in 0..SLOTS {
        free_tx
            .try_send(Block {
                bytes: vec![0; layout.bytes].into_boxed_slice(),
                used: 0,
                stamp: Stamp::default(),
            })
            .map_err(|_| Error::State)?;
    }
    let gate = Arc::new(Gate {
        closed: AtomicBool::new(false),
        error: AtomicU8::new(0),
    });
    Ok((
        Producer {
            layout,
            timebase,
            free: free_rx,
            ready: ready_tx,
            gate: gate.clone(),
        },
        Consumer {
            layout,
            ready: ready_rx,
            free: free_tx,
            gate,
        },
    ))
}
impl Producer {
    pub(super) fn is_open(&self) -> bool {
        !self.gate.closed.load(Ordering::Acquire)
    }
    pub(super) fn close(&self) {
        self.gate.closed.store(true, Ordering::Release);
    }
    pub(super) fn fail(&self, error: Error) -> Error {
        self.gate.fail(error)
    }
    /// # Safety
    /// While open, pointers must refer to SDK-layout values and the claimed
    /// readable audio extent for this call. No native pointer is retained.
    pub(super) unsafe fn receive(
        &self,
        buffer: *const ffi::QueueBuffer,
        stamp: *const ffi::Timestamp,
        packets: u32,
        descriptions: *const std::ffi::c_void,
    ) -> Result<bool> {
        if self.gate.closed.load(Ordering::Acquire) {
            self.gate.error()?;
            return Ok(false);
        }
        let result = (|| {
            let buffer = unsafe { buffer.as_ref() }.ok_or(Error::Input)?;
            let used = buffer.byte_size as usize;
            if used == 0 {
                return Ok(false);
            }
            let frame_bytes = usize::from(self.layout.settings.channels) * 4;
            if used > self.layout.bytes
                || used > buffer.capacity as usize
                || used % frame_bytes != 0
                || buffer.data.is_null()
                || !descriptions.is_null()
                || !buffer.descriptions.is_null()
                || buffer.description_count != 0
            {
                return Err(Error::Input);
            }
            let frames = u32::try_from(used / frame_bytes).map_err(|_| Error::Input)?;
            if packets != 0 && packets != frames {
                return Err(Error::Input);
            }
            let stamp = unsafe { stamp.as_ref() }.ok_or(Error::Timestamp)?;
            if stamp.flags & 3 != 3
                || !stamp.sample_time.is_finite()
                || stamp.sample_time < 0.0
                || stamp.sample_time > MAX_POSITION as f64
                || stamp.sample_time.fract() != 0.0
            {
                return Err(Error::Timestamp);
            }
            let stamp = Stamp {
                position: stamp.sample_time as u64,
                hns: self.timebase.hns(stamp.host_time)?,
                frames,
            };
            let mut block = self
                .free
                .try_recv()
                .map_err(|_| Error::Worker(super::audio_worker::Error::Capacity))?;
            // SAFETY: Caller keeps the native extent readable; all lengths were
            // checked. Copy into one preallocated block before SDK reuse.
            block.bytes[..used].copy_from_slice(unsafe {
                std::slice::from_raw_parts(buffer.data.cast::<u8>(), used)
            });
            block.used = used;
            block.stamp = stamp;
            self.ready.try_send(block).map_err(|_| Error::Thread)?;
            Ok(true)
        })();
        result.map_err(|e| self.gate.fail(e))
    }
}
impl Consumer {
    pub(super) fn settings(&self) -> Settings {
        self.layout.settings
    }
    pub(super) fn next(&mut self) -> Result<Option<Lease>> {
        self.gate.error()?;
        match self.ready.try_recv() {
            Ok(block) => Ok(Some(Lease {
                block: Some(block),
                free: self.free.clone(),
            })),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(Error::Thread),
        }
    }
    pub(super) fn close(&self) {
        self.gate.closed.store(true, Ordering::Release);
    }
}
impl Drop for Consumer {
    fn drop(&mut self) {
        self.close();
    }
}
