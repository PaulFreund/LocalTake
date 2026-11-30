//! Private iOS27 current-app source. No normal UI/factory registration and no
//! original qualification. SDK owners stay on main; callbacks borrow media.
use super::{Error, Phase, Result};

pub(in crate::ios_screen) mod bridge;
#[cfg(target_os = "ios")]
pub(in crate::ios_screen) mod native;
mod sample;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    None,
    Pending,
    Done(Result<()>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Wait,
    Stop,
    Remove,
    Fence,
    Done,
}

/// This same state is driven by the native owner and injected callback tests.
/// Cancellation is admission closure; only stop/remove/drain prove retirement.
struct State {
    picker: usize,
    stream: usize,
    offered: bool,
    selected: bool,
    deliveries: usize,
    registered: bool,
    start: Call,
    stop: Call,
    removal: Call,
    clock: bool,
    closing: bool,
    ended: bool,
    fenced: bool,
    drained: bool,
    inflight: usize,
    fault: Option<Error>,
}
impl State {
    fn new(picker: usize) -> Result<Self> {
        if picker == 0 {
            return Err(Error::Unavailable);
        }
        Ok(Self {
            picker,
            stream: 0,
            offered: false,
            selected: false,
            deliveries: 0,
            registered: false,
            start: Call::None,
            stop: Call::None,
            removal: Call::None,
            clock: false,
            closing: false,
            ended: false,
            fenced: false,
            drained: false,
            inflight: 0,
            fault: None,
        })
    }
    fn fail(&mut self, error: Error) {
        if !self.ended {
            self.fault.get_or_insert(error);
            self.closing = true;
        }
    }
    fn close(&mut self) {
        self.closing = true;
    }
    fn offer(&mut self, picker: usize, stream: usize) -> bool {
        if picker != self.picker || self.ended {
            return false;
        }
        if stream != 0 {
            if stream == self.stream {
                self.fail(Error::Interrupted);
            }
            return false;
        }
        if self.offered || self.closing {
            return false;
        }
        self.offered = true;
        self.deliveries = 1;
        true
    }
    fn delivered(&mut self, accepted: bool) {
        assert_eq!(self.deliveries, 1);
        self.deliveries = 0;
        self.selected = accepted && !self.closing;
        if !accepted && !self.closing {
            self.fail(Error::Platform);
        }
    }
    fn cancel(&mut self, picker: usize, stream: usize) {
        if picker == self.picker && (stream == self.stream || stream == 0 && self.stream == 0) {
            self.fail(Error::Interrupted);
        }
    }
    fn bind(&mut self, stream: usize) -> Result<()> {
        if !self.selected || self.closing || self.stream != 0 || stream == 0 {
            return Err(Error::State);
        }
        self.selected = false;
        self.stream = stream;
        // Registration can have a partial effect even when the SDK returns NO.
        self.registered = true;
        Ok(())
    }
    fn starting(&mut self) -> Result<()> {
        if self.stream == 0 || !self.registered || self.closing || self.start != Call::None {
            return Err(Error::State);
        }
        self.start = Call::Pending;
        Ok(())
    }
    fn started(&mut self, result: Result<()>) {
        if self.start != Call::Pending {
            return;
        }
        self.start = Call::Done(result);
        if let Err(e) = result {
            self.fail(e);
        }
    }
    fn needs_clock(&self) -> bool {
        self.start == Call::Done(Ok(())) && !self.clock && !self.closing
    }
    fn bind_clock(&mut self) -> Result<()> {
        if !self.needs_clock() {
            return Err(Error::State);
        }
        self.clock = true;
        Ok(())
    }
    fn enter(&mut self, stream: usize, kind: isize) -> bool {
        if self.stream != stream || stream == 0 || self.ended {
            return false;
        }
        if kind != 0 {
            self.fail(Error::Sample);
            return false;
        }
        if self.phase() != Phase::Running {
            return false;
        }
        // The native queue is serial. A concurrent call is a source fault,
        // never an unbounded queue or an original silently dropped as live.
        if self.inflight != 0 {
            self.fail(Error::Loss);
            return false;
        }
        self.inflight = 1;
        true
    }
    fn leave(&mut self) {
        assert_eq!(self.inflight, 1);
        self.inflight = 0;
    }
    fn may_close_output(&self) -> bool {
        self.closing && self.inflight == 0
    }
    fn stopped(&mut self, result: Result<()>) {
        if self.stop == Call::Pending {
            self.stop = Call::Done(result);
            if let Err(e) = result {
                self.fail(e);
            }
        }
    }
    fn removed(&mut self, result: Result<()>) {
        if self.removal == Call::Pending {
            self.removal = Call::Done(result);
            if let Err(e) = result {
                self.fail(e);
            }
        }
    }
    fn next(&mut self) -> Action {
        self.next_when(true)
    }
    fn next_when(&mut self, output_drained: bool) -> Action {
        if self.ended {
            return Action::Done;
        }
        if !self.closing || self.start == Call::Pending {
            return Action::Wait;
        }
        if self.start != Call::None {
            match self.stop {
                Call::None => {
                    self.stop = Call::Pending;
                    return Action::Stop;
                }
                Call::Done(Ok(())) => {}
                _ => return Action::Wait,
            }
        }
        if self.registered {
            match self.removal {
                Call::None => {
                    self.removal = Call::Pending;
                    return Action::Remove;
                }
                Call::Done(Ok(())) => {}
                _ => return Action::Wait,
            }
            if !self.fenced {
                self.fenced = true;
                return Action::Fence;
            }
            if !self.drained {
                return Action::Wait;
            }
        }
        if self.deliveries != 0 || self.inflight != 0 || !output_drained {
            return Action::Wait;
        }
        self.ended = true;
        Action::Done
    }
    fn phase(&self) -> Phase {
        if self.ended {
            return Phase::Ended(self.fault.map_or(Ok(()), Err));
        }
        for call in [self.stop, self.removal] {
            if let Call::Done(Err(e)) = call {
                return Phase::Retained(e);
            }
        }
        if self.closing {
            return Phase::Closing;
        }
        if self.start == Call::Done(Ok(())) && self.clock {
            Phase::Running
        } else {
            Phase::Starting
        }
    }
}

#[cfg(test)]
mod output_tests;
#[cfg(test)]
mod tests;
