//! A short, bounded queue of RGB pictures per source (each up to the display
//! bound, `incoming_video::DISPLAY_WIDTH` x `DISPLAY_HEIGHT`), each released
//! when the audio plan allows it. One slot per source used to cap a live view
//! at one picture per lip-sync hold (B42: a 30 fps camera showed ~7 fps).
use super::*;
use playback::{Audio, VideoPlan};
use std::collections::VecDeque;

const LIMIT: Duration = Duration::from_millis(200);
/// The longest hold (LIMIT) at 30 pictures/s.
pub(super) const DEPTH: usize = 6;
/// All queued pixels together: six full display pictures (about 37 MB).
const BUDGET: usize =
    6 * port::DISPLAY_WIDTH as usize * port::DISPLAY_HEIGHT as usize * 3;
struct Picture {
    stream: Uuid,
    epoch: u64,
    decoded: Instant,
    frame: Frame,
}
#[derive(Default)]
pub(super) struct Pending(HashMap<Uuid, VecDeque<Picture>>);
impl Pending {
    fn bytes(&self) -> usize {
        self.0.values().flatten().map(|p| p.frame.rgb.len()).sum()
    }
    pub(super) fn retain(&mut self, batches: &[port::Batch]) {
        self.0.retain(|id, queue| {
            queue.retain(|p| {
                batches
                    .iter()
                    .any(|b| *id == b.peer && p.stream == b.stream && p.epoch == b.epoch)
            });
            !queue.is_empty()
        });
    }
    /// Whether another picture of this source may be converted now.
    pub(super) fn has_room(&self, peer: Uuid) -> bool {
        self.0.get(&peer).is_none_or(|q| q.len() < DEPTH)
    }
    pub(super) fn conversion_size(
        &self,
        peer: Uuid,
        requested: (u32, u32),
        sources: usize,
    ) -> Option<(u32, u32)> {
        let share = BUDGET / sources.clamp(1, port::PEERS);
        let pixels = requested.0 as usize * requested.1 as usize;
        // Share the full hold window fairly, even when another source used
        // the budget before this one arrived.
        let scale = ((share / (DEPTH * 3)) as f64 / pixels as f64)
            .sqrt()
            .min(1.0);
        let width = (requested.0 as f64 * scale) as u32;
        let height = (requested.1 as f64 * scale) as u32;
        let reservation = width as usize * height as usize * 3;
        (self.has_room(peer) && self.bytes() + reservation <= BUDGET).then_some((width, height))
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn remove(&mut self, peer: Uuid) {
        self.0.remove(&peer);
    }
    pub(super) fn insert(&mut self, batch: &port::Batch, frame: Frame) -> bool {
        let now = Instant::now();
        let fits = self.has_room(batch.peer)
            && (self.0.contains_key(&batch.peer) || self.0.len() < port::PEERS)
            && self.bytes() + frame.rgb.len() <= BUDGET;
        if frame.valid(now) && fits {
            let queue = self.0.entry(batch.peer).or_default();
            // A new stream or dependency epoch replaces older pictures.
            queue.retain(|p| p.stream == batch.stream && p.epoch == batch.epoch);
            queue.push_back(Picture {
                stream: batch.stream,
                epoch: batch.epoch,
                decoded: now,
                frame,
            });
            return true;
        }
        false
    }
    pub(super) fn present(&mut self, video: &Video, audio: &Audio, revision: u64) {
        let delays = if self.0.values().any(|q| !q.is_empty()) {
            audio.audible_delays_us()
        } else {
            Vec::new()
        };
        self.present_timed(
            video,
            revision,
            |id, frame| audio.video_plan(id, frame.timing),
            |id| delays.iter().find(|(peer, _)| *peer == id).map(|(_, us)| *us),
        );
    }
    #[cfg(test)]
    fn present_with(
        &mut self,
        video: &Video,
        revision: u64,
        plan: impl FnMut(Uuid, &Frame) -> VideoPlan,
    ) {
        self.present_timed(video, revision, plan, |_| None);
    }
    fn present_timed(
        &mut self,
        video: &Video,
        revision: u64,
        mut plan: impl FnMut(Uuid, &Frame) -> VideoPlan,
        audio_delay: impl Fn(Uuid) -> Option<i64>,
    ) {
        let mut ready = Vec::with_capacity(port::PEERS);
        self.0.retain(|id, queue| {
            // In decode order: every picture whose time has come is due; only
            // the newest due one is shown, the rest wait their turn.
            let mut due = None;
            while let Some(p) = queue.front() {
                let decision = plan(*id, &p.frame);
                let now = Instant::now();
                let held = now.checked_duration_since(p.decoded);
                if held.is_none() || !p.frame.valid(now) || decision == VideoPlan::Drop {
                    queue.pop_front();
                    continue;
                }
                let held = held.unwrap();
                if decision == VideoPlan::Wait && held < LIMIT {
                    break;
                }
                let presentation = port::Presentation {
                    held,
                    audio_difference_us: match decision {
                        VideoPlan::Present(value) => value,
                        _ => None,
                    },
                    wait_limit: decision == VideoPlan::Wait,
                    audio_delay_us: audio_delay(*id),
                };
                due = Some((queue.pop_front().unwrap(), presentation));
            }
            if let Some(due) = due {
                ready.push((*id, due));
            }
            !queue.is_empty()
        });
        for (id, (mut p, presentation)) in ready {
            p.frame.presentation = Some(presentation);
            // Recheck source/epoch/revision and original input age at publication.
            video.publish(id, p.stream, revision, p.epoch, p.frame);
        }
    }
}

#[cfg(test)]
#[path = "video_display_schedule_tests.rs"]
mod tests;
