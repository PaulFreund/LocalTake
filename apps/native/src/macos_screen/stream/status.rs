//! The six SDK values already asserted in macos-screen-stream/abi.m. A status
//! is callback metadata; only Complete admits a new measured pixel payload.
use super::{Error, Result};

#[repr(i64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Complete = 0,
    Idle = 1,
    Blank = 2,
    Suspended = 3,
    Started = 4,
    Stopped = 5,
}
impl Status {
    pub(super) fn decode(raw: i64) -> Result<Self> {
        match raw {
            0 => Ok(Self::Complete),
            1 => Ok(Self::Idle),
            2 => Ok(Self::Blank),
            3 => Ok(Self::Suspended),
            4 => Ok(Self::Started),
            5 => Ok(Self::Stopped),
            _ => Err(Error::Format),
        }
    }
}
