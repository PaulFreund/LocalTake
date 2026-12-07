//! Narrow codec dispatch for this original writer. Synthetic codecs are only
//! compiled in unit tests and must be passed explicitly with the track spec.
use super::super::video_encoder::{self, Packet, Result, Settings, Time};
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", test))]
#[path = "codec/provenance.rs"]
pub(super) mod provenance;

pub(super) enum Factory {
    #[cfg(target_os = "macos")]
    MacScreen,
    #[cfg(test)]
    TestMacScreen(video_encoder::macos::screen::session_fixture::Factory),
    #[cfg(test)]
    TestAndroidScreen(Synthetic),
    #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
    Native(video_encoder::Factory),
    #[cfg(test)]
    Synthetic(Synthetic),
}
impl Factory {
    pub(super) fn current() -> Result<Self> {
        #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
        return Ok(Self::Native(video_encoder::Factory::current()?));
        #[cfg(not(any(windows, target_os = "android", target_os = "macos", target_os = "ios")))]
        Err(video_encoder::Error::State)
    }
    pub(super) fn create(self, settings: Settings, screen: bool) -> Result<Encoder> {
        #[cfg(test)]
        let test_android_screen = matches!(&self, Self::TestAndroidScreen(_));
        match self {
            #[cfg(target_os = "macos")]
            Self::MacScreen => {
                if !screen {
                    return Err(video_encoder::Error::Input);
                }
                Ok(Encoder::MacScreen(
                    video_encoder::macos::screen::Screen::new(settings)?,
                ))
            }
            #[cfg(test)]
            Self::TestMacScreen(factory) => {
                if !screen {
                    return Err(video_encoder::Error::Input);
                }
                factory
                    .create()
                    .map(Encoder::TestMacScreen)
                    .map_err(|e| match e {
                        crate::macos_screen::Error::Codec(e) => e,
                        _ => video_encoder::Error::State,
                    })
            }
            #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
            Self::Native(factory) => {
                #[cfg(any(windows, target_os = "android"))]
                if screen {
                    return Ok(Encoder::Native(factory.create_screen_sdr(settings)?));
                }
                #[cfg(not(any(windows, target_os = "android")))]
                let _ = screen;
                Ok(Encoder::Native(factory.create(settings)?))
            }
            #[cfg(test)]
            Self::Synthetic(codec) | Self::TestAndroidScreen(codec) => {
                if test_android_screen {
                    assert!(screen);
                } else {
                    assert!(!screen, "synthetic Mac camera codec cannot select screen");
                }
                // Callers select the explicit test-only Screen variant. Its
                // packets exercise container/ownership, not a real codec.
                settings.frame_bytes()?;
                codec.trace.lock().unwrap().created += 1;
                Ok(Encoder::Synthetic(SyntheticEncoder {
                    codec,
                    config: video_encoder::Config::from_annex_b(&[
                        0, 0, 0, 1, 0x67, 66, 0, 31, 0x80, 0, 0, 0, 1, 0x68, 0x80,
                    ])?
                    .description()
                    .to_vec(),
                    pending: None,
                    frame_bytes: settings.frame_bytes()?,
                    frames: 0,
                    screen,
                }))
            }
        }
    }
}
pub(super) enum Encoder {
    #[cfg(target_os = "macos")]
    MacScreen(video_encoder::macos::screen::NativeScreen),
    #[cfg(test)]
    TestMacScreen(
        video_encoder::macos::screen::Screen<
            video_encoder::macos::screen::session_fixture::NonSend,
        >,
    ),
    #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
    Native(video_encoder::Encoder),
    #[cfg(test)]
    Synthetic(SyntheticEncoder),
}
impl Encoder {
    pub(super) fn prime(&mut self) -> Result<()> {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacScreen(codec) => codec.prime(),
            #[cfg(test)]
            Self::TestMacScreen(codec) => codec.prime(),
            #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
            Self::Native(codec) => codec.prime(),
            #[cfg(test)]
            Self::Synthetic(codec) => {
                codec.codec.trace.lock().unwrap().primed += 1;
                Ok(())
            }
        }
    }
    pub(super) fn description(&self) -> Result<&[u8]> {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacScreen(codec) => codec.description(),
            #[cfg(test)]
            Self::TestMacScreen(codec) => codec.description(),
            #[cfg(windows)]
            Self::Native(codec) => Ok(codec.description()),
            #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios"))]
            Self::Native(codec) => codec.description(),
            #[cfg(test)]
            Self::Synthetic(codec) => Ok(&codec.config),
        }
    }
    pub(super) fn push(
        &mut self,
        bytes: &[u8],
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacScreen(_) => Err(video_encoder::Error::Input),
            #[cfg(test)]
            Self::TestMacScreen(_) => Err(video_encoder::Error::Input),
            #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
            Self::Native(codec) => codec.push(bytes, time, sink),
            #[cfg(test)]
            Self::Synthetic(codec) => {
                if bytes.len() != codec.frame_bytes {
                    return Err(video_encoder::Error::Input);
                }
                if codec.codec.panic_after == Some(codec.frames) {
                    panic!("Synthetic codec panic");
                }
                if codec.codec.fail_after == Some(codec.frames) {
                    return Err(video_encoder::Error::Platform("Synthetic push", -1));
                }
                if let Some(previous) = codec.pending.take() {
                    sink(previous)?;
                }
                codec.codec.trace.lock().unwrap().pixels.push(bytes[0]);
                #[cfg(test)]
                codec.codec.consumed.notify_all();
                codec.pending = Some(Packet {
                    timestamp_us: time.timestamp_us,
                    duration_us: time.duration_us,
                    key: true,
                    // Container/ownership stub, not a decodable picture.
                    bytes: vec![0, 0, 0, 3, 0x65, bytes[0], 0x80],
                });
                codec.frames += 1;
                Ok(())
            }
        }
    }
    pub(super) fn push_frame(
        &mut self,
        frame: &super::Frame,
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        #[cfg(any(target_os = "android", test))]
        if let Some(picture) = &frame.android_screen {
            return match self {
                #[cfg(target_os = "android")]
                Self::Native(codec) => codec.push_screen_original(&picture.image, time, sink),
                #[cfg(test)]
                Self::Synthetic(codec) if codec.screen => {
                    self.push(picture.image.bytes(), time, sink)
                }
                #[cfg(any(not(target_os = "android"), test))]
                _ => Err(video_encoder::Error::Input),
            };
        }
        #[cfg(any(target_os = "macos", test))]
        if let Some(picture) = &frame.mac_screen {
            return match self {
                #[cfg(target_os = "macos")]
                Self::MacScreen(codec) => codec.push_original(&picture.image, time, sink),
                #[cfg(test)]
                Self::TestMacScreen(codec) => codec.push_original(&picture.image, time, sink),
                _ => Err(video_encoder::Error::Input),
            };
        }
        self.push(&frame.bytes, time, sink)
    }
    pub(super) fn finish(&mut self, sink: &mut impl FnMut(Packet) -> Result<()>) -> Result<()> {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacScreen(codec) => codec.finish(sink),
            #[cfg(test)]
            Self::TestMacScreen(codec) => codec.finish(sink),
            #[cfg(any(windows, target_os = "android", target_os = "macos", target_os = "ios"))]
            Self::Native(codec) => codec.finish(sink),
            #[cfg(test)]
            Self::Synthetic(codec) => {
                codec.codec.trace.lock().unwrap().finished += 1;
                if let Some(last) = codec.pending.take() {
                    sink(last)?;
                }
                if codec.codec.finish_error {
                    return Err(video_encoder::Error::Platform("Synthetic finish", -2));
                }
                Ok(())
            }
        }
    }
    #[cfg(any(windows, target_os = "android", test))]
    pub(super) fn request_keyframe(&mut self) -> Result<()> {
        match self {
            #[cfg(test)]
            Self::TestMacScreen(_) => Err(video_encoder::Error::State),
            #[cfg(any(windows, target_os = "android"))]
            Self::Native(codec) => codec.request_keyframe(),
            #[cfg(all(
                not(windows),
                not(target_os = "android"),
                any(target_os = "macos", target_os = "ios")
            ))]
            Self::Native(_) => Err(video_encoder::Error::State),
            #[cfg(target_os = "macos")]
            Self::MacScreen(_) => Err(video_encoder::Error::State),
            #[cfg(test)]
            Self::Synthetic(codec) => {
                if codec.screen {
                    Ok(())
                } else {
                    Err(video_encoder::Error::State)
                }
            }
        }
    }
}
#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct Synthetic {
    pub(crate) fail_after: Option<usize>,
    pub(crate) panic_after: Option<usize>,
    pub(crate) finish_error: bool,
    pub(crate) trace: std::sync::Arc<std::sync::Mutex<Trace>>,
    pub(crate) consumed: std::sync::Arc<std::sync::Condvar>,
}
#[cfg(test)]
impl Synthetic {
    pub(crate) fn wait_for_frames(&self, count: usize) {
        // The codec worker signals its existing trace directly. Observing
        // camera consumption must not advance unrelated Slint service work.
        let (trace, _) = self
            .consumed
            .wait_timeout_while(
                self.trace.lock().unwrap(),
                std::time::Duration::from_secs(5),
                |trace| trace.pixels.len() < count,
            )
            .unwrap();
        assert!(
            trace.pixels.len() >= count,
            "camera codec consumption deadline"
        );
    }
}
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Trace {
    pub(crate) created: usize,
    pub(crate) primed: usize,
    pub(crate) pixels: Vec<u8>,
    pub(crate) finished: usize,
    pub(crate) dropped: usize,
}
#[cfg(test)]
pub(super) struct SyntheticEncoder {
    codec: Synthetic,
    config: Vec<u8>,
    pending: Option<Packet>,
    frame_bytes: usize,
    frames: usize,
    screen: bool,
}
#[cfg(test)]
impl Drop for SyntheticEncoder {
    fn drop(&mut self) {
        self.codec.trace.lock().unwrap().dropped += 1;
    }
}
