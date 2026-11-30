//! Fixed output-sample association for the software H.264 decoder. The MFT
//! processing token is deliberately separate from RTP, sender NTP and playout.
use super::{Result, port};
use std::collections::VecDeque;

pub(super) const STEP: i64 = 333_333;
const PENDING: usize = 16;
#[derive(Default)]
pub(super) struct Pending {
    next: i64,
    entries: VecDeque<(i64, port::FrameTiming)>,
}
impl Pending {
    #[cfg(any(target_os = "android", test))]
    pub(super) fn oldest_received(&self) -> Option<std::time::Instant> {
        self.entries.iter().map(|(_, stamp)| stamp.received).min()
    }
    pub(super) fn input_time(&self) -> Result<i64> {
        self.next
            .checked_add(STEP)
            .ok_or("H.264-Verarbeitungszeit überschritten.")?;
        Ok(self.next)
    }
    /// Call only after ProcessInput accepted the sample, including its retry
    /// after MF_E_NOTACCEPTING. No record for an unaccepted/rejected input.
    pub(super) fn accepted(&mut self, token: i64, unit: &port::Unit) -> Result<()> {
        if token != self.input_time()? {
            return Err("H.264-Eingabezeit nicht eindeutig.");
        }
        if self.entries.len() == PENDING {
            return Err("Zu viele wartende H.264-Zeitzuordnungen.");
        }
        self.entries.push_back((
            token,
            port::FrameTiming {
                timestamp: unit.timestamp,
                received: unit.received,
                sender_time: unit.sender_time,
            },
        ));
        self.next += STEP;
        Ok(())
    }
    pub(super) fn output(&mut self, token: i64) -> Result<port::FrameTiming> {
        let index = self
            .entries
            .iter()
            .position(|(time, _)| *time == token)
            .ok_or("H.264-Ausgabezeit keiner angenommenen Eingabe zugeordnet.")?;
        Ok(self.entries.remove(index).unwrap().1)
    }
}

#[cfg(test)]
#[path = "video_display_timing_tests.rs"]
mod tests;
