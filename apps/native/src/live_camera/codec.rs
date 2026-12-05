//! The same live driver uses the native codec or an explicitly injected test
//! codec. A Screen always selects the validated SDR encoder contract.
use super::super::video_encoder::{self, Packet, Result, Settings, Time};
#[cfg(test)]
#[path = "codec/test_codec.rs"]
mod test_codec;
#[cfg(test)]
pub(crate) use test_codec::{Failure, Test};
pub(super) enum Factory {
    #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
    Native(video_encoder::Factory),
    #[cfg(test)]
    Test(Test),
}
impl Factory {
    pub(super) fn current() -> Result<Self> {
        #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
        return video_encoder::Factory::current().map(Self::Native);
        #[cfg(not(any(windows, target_os = "android", target_os = "macos", target_os = "ios")))]
        Err(video_encoder::Error::State)
    }
    pub(super) fn create(&self, settings: Settings, screen: bool) -> Result<Encoder> {
        match self {
            #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
            Self::Native(factory) => {
                #[cfg(windows)]
                if screen {
                    return factory
                        .create_screen_live_sdr(settings)
                        .map(Encoder::Native);
                }
                #[cfg(target_os = "android")]
                if screen {
                    return factory
                        .create_screen_live_sdr(settings)
                        .map(Encoder::Native);
                }
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                let _ = screen;
                factory.create_live(settings).map(Encoder::Native)
            }
            #[cfg(test)]
            Self::Test(factory) => factory.create(settings, screen).map(Encoder::Test),
        }
    }
}
pub(super) enum Encoder {
    #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
    Native(video_encoder::Encoder),
    #[cfg(test)]
    Test(test_codec::Encoder),
}
impl Encoder {
    pub(super) fn prime(&mut self) -> Result<()> {
        match self {
            #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
            Self::Native(codec) => codec.prime(),
            #[cfg(test)]
            Self::Test(codec) => codec.prime(),
        }
    }
    pub(super) fn description(&self) -> Result<&[u8]> {
        match self {
            #[cfg(windows)]
            Self::Native(codec) => Ok(codec.description()),
            #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios"))]
            Self::Native(codec) => codec.description(),
            #[cfg(test)]
            Self::Test(codec) => codec.description(),
        }
    }
    pub(super) fn request_keyframe(&mut self) -> Result<()> {
        match self {
            #[cfg(any(windows, target_os = "android"))]
            Self::Native(codec) => codec.request_keyframe(),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            Self::Native(_) => Err(video_encoder::Error::State),
            #[cfg(test)]
            Self::Test(codec) => codec.request_keyframe(),
        }
    }
    /// Follow the link estimate while encoding. Only the Windows encoder
    /// changes its rate in place; elsewhere the profile rate stays.
    pub(super) fn set_bitrate(&mut self, bitrate: u32) -> Result<()> {
        match self {
            #[cfg(any(windows, target_os = "macos", target_os = "ios"))]
            Self::Native(codec) => codec.set_bitrate(bitrate),
            #[cfg(target_os = "android")]
            Self::Native(_) => {
                let _ = bitrate;
                Ok(())
            }
            #[cfg(test)]
            Self::Test(codec) => codec.set_bitrate(bitrate),
        }
    }
    pub(super) fn push(
        &mut self,
        bytes: &[u8],
        time: Time,
        recover: bool,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        match self {
            #[cfg(windows)]
            Self::Native(codec) => {
                if recover {
                    let _ = codec.request_live_keyframe();
                }
                codec.push(bytes, time, sink)
            }
            #[cfg(target_os = "android")]
            Self::Native(codec) => {
                if recover {
                    codec.request_live_keyframe();
                }
                codec.push(bytes, time, sink)
            }
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            Self::Native(codec) => codec.push_live(bytes, time, recover, sink),
            #[cfg(test)]
            Self::Test(codec) => {
                if recover {
                    let _ = codec.request_keyframe();
                }
                codec.push(bytes, time, sink)
            }
        }
    }
}
