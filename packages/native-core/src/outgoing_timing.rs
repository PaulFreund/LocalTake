//! Capture positions and SR pairs share one room-local monotonic origin.
//! Rewrite the library's existing reports; keep its counters and report timer.
use ::rtc::{
    interceptor::{Interceptor, Packet, StreamInfo, TaggedPacket},
    rtcp::{
        sender_report::SenderReport,
        source_description::{
            SdesType, SourceDescription, SourceDescriptionChunk, SourceDescriptionItem,
        },
    },
    sansio::Protocol,
    shared::error::Error,
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

fn ntp_duration(duration: Duration) -> u64 {
    ((duration.as_secs() as u32 as u64) << 32)
        | (((u64::from(duration.subsec_nanos())) << 32) / 1_000_000_000)
}

#[derive(Clone, Copy)]
pub(crate) struct Clock {
    origin: Instant,
    ntp_origin: u64,
    pub(crate) cname: Uuid,
}
impl Clock {
    pub(crate) fn new(origin: Instant) -> Self {
        // Sample wall time once, for the whole room. Later clock corrections
        // cannot move one medium relative to the other or retime a new link.
        let before = Instant::now();
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let after = Instant::now();
        let reference = before + after.duration_since(before) / 2;
        let ntp_now = ntp_duration(unix).wrapping_add(2_208_988_800u64 << 32);
        Self {
            origin,
            ntp_origin: ntp_now.wrapping_sub(ntp_duration(reference.duration_since(origin))),
            cname: Uuid::new_v4(),
        }
    }
    fn pair(&self, track: Track, now: Instant) -> Option<(u64, u32)> {
        let elapsed = now.checked_duration_since(self.origin)?;
        let ticks = (elapsed.as_nanos() * u128::from(track.rate) / 1_000_000_000) as u32;
        Some((
            self.ntp_origin.wrapping_add(ntp_duration(elapsed)),
            track.base.wrapping_add(ticks),
        ))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Track {
    pub(crate) ssrc: u32,
    rate: u32,
    base: u32,
}
impl Track {
    pub(crate) fn new(ssrc: u32, rate: u32) -> Self {
        assert!(matches!(rate, 48_000 | 90_000));
        Self {
            ssrc,
            rate,
            base: u32::from_be_bytes(Uuid::new_v4().as_bytes()[..4].try_into().unwrap()),
        }
    }
    pub(crate) fn timestamp(self, position: u64) -> u32 {
        self.base.wrapping_add(position as u32)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Config {
    pub(crate) clock: Clock,
    pub(crate) tracks: [Option<Track>; 2],
    pub(crate) screen: Option<Track>,
}
impl Config {
    fn all_tracks(&self) -> [Option<Track>; 3] {
        [self.tracks[0], self.tracks[1], self.screen]
    }
}

pub(crate) struct Reports {
    config: Config,
    bound: [bool; 3],
    read: VecDeque<TaggedPacket>,
    write: VecDeque<TaggedPacket>,
}
impl Reports {
    pub(crate) fn new(config: Config) -> Self {
        Self {
            config,
            bound: [false; 3],
            read: VecDeque::new(),
            write: VecDeque::new(),
        }
    }
    fn correct(&self, packets: &mut Vec<Box<dyn ::rtc::rtcp::Packet>>, now: Instant) {
        let mut sources = [None; 3];
        for packet in packets.iter_mut() {
            let Some(report) = packet.as_any().downcast_ref::<SenderReport>() else {
                continue;
            };
            let Some((index, track)) =
                self.config
                    .all_tracks()
                    .iter()
                    .enumerate()
                    .find_map(|(i, t)| {
                        t.filter(|t| self.bound[i] && t.ssrc == report.ssrc)
                            .map(|t| (i, t))
                    })
            else {
                continue;
            };
            let Some((ntp_time, rtp_time)) = self.config.clock.pair(track, now) else {
                continue;
            };
            let mut corrected = report.clone();
            corrected.ntp_time = ntp_time;
            corrected.rtp_time = rtp_time;
            sources[index] = Some(track.ssrc);
            *packet = Box::new(corrected);
        }
        if sources.iter().all(Option::is_none) {
            return;
        }
        // A compound SR needs the same CNAME as SDP. No name, address or other
        // personal SDES data; at most three source chunks in one added packet.
        let cname = self.config.clock.cname.to_string();
        for packet in packets.iter_mut() {
            let Some(description) = packet.as_any().downcast_ref::<SourceDescription>() else {
                continue;
            };
            let mut description = description.clone();
            for chunk in &mut description.chunks {
                if let Some(source) = sources.iter_mut().find(|s| **s == Some(chunk.source)) {
                    chunk.items.retain(|i| i.sdes_type != SdesType::SdesCname);
                    chunk.items.push(SourceDescriptionItem {
                        sdes_type: SdesType::SdesCname,
                        text: cname.as_bytes().to_vec().into(),
                    });
                    *source = None;
                }
            }
            *packet = Box::new(description);
        }
        let chunks: Vec<_> = sources
            .into_iter()
            .flatten()
            .map(|source| SourceDescriptionChunk {
                source,
                items: vec![SourceDescriptionItem {
                    sdes_type: SdesType::SdesCname,
                    text: cname.as_bytes().to_vec().into(),
                }],
            })
            .collect();
        if !chunks.is_empty() {
            packets.push(Box::new(SourceDescription { chunks }));
        }
    }
}
impl Protocol<TaggedPacket, TaggedPacket, ()> for Reports {
    type Rout = TaggedPacket;
    type Wout = TaggedPacket;
    type Eout = ();
    type Error = Error;
    type Time = Instant;
    fn handle_read(&mut self, msg: TaggedPacket) -> Result<(), Error> {
        if self.read.len() == 8 {
            return Err(Error::Other("Sender clock read queue full".into()));
        }
        self.read.push_back(msg);
        Ok(())
    }
    fn poll_read(&mut self) -> Option<TaggedPacket> {
        self.read.pop_front()
    }
    fn handle_write(&mut self, mut msg: TaggedPacket) -> Result<(), Error> {
        if self.write.len() == 8 {
            return Err(Error::Other("Sender clock write queue full".into()));
        }
        if let Packet::Rtcp(packets) = &mut msg.message.packet {
            self.correct(packets, msg.now);
        }
        self.write.push_back(msg);
        Ok(())
    }
    fn poll_write(&mut self) -> Option<TaggedPacket> {
        self.write.pop_front()
    }
}
impl Interceptor for Reports {
    fn bind_local_stream(&mut self, info: &StreamInfo) {
        for (index, track) in self.config.all_tracks().iter().enumerate() {
            if track.is_some_and(|t| t.ssrc == info.ssrc) {
                self.bound[index] = track.is_some_and(|t| t.rate == info.clock_rate);
            }
        }
    }
    fn unbind_local_stream(&mut self, info: &StreamInfo) {
        for (index, track) in self.config.all_tracks().iter().enumerate() {
            if track.is_some_and(|t| t.ssrc == info.ssrc) {
                self.bound[index] = false;
            }
        }
    }
    fn bind_remote_stream(&mut self, _: &StreamInfo) {}
    fn unbind_remote_stream(&mut self, _: &StreamInfo) {}
}

#[cfg(test)]
#[path = "outgoing_timing_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "outgoing_timing_transport_tests.rs"]
mod transport_tests;
