use super::{Authorization, Backend, Media, NotStarted, Snapshot, valid_bundle, valid_purpose};
use crate::macos_security::{self, Entitlement};
use block2::{Block, RcBlock};
use objc2::{MainThreadMarker, extern_class, extern_methods, rc::autoreleasepool, runtime::Bool};
use objc2_foundation::{NSBundle, NSObject, NSString};

extern_class!(
    #[unsafe(super(NSObject))]
    struct AVCaptureDevice;
);
impl AVCaptureDevice {
    extern_methods!(
        #[unsafe(method(authorizationStatusForMediaType:))]
        #[unsafe(method_family=none)]
        unsafe fn authorizationStatusForMediaType(media_type: &NSString) -> isize;
        #[unsafe(method(requestAccessForMediaType:completionHandler:))]
        #[unsafe(method_family=none)]
        unsafe fn requestAccessForMediaType_completionHandler(
            media_type: &NSString,
            reply: &Block<dyn Fn(Bool)>,
        );
    );
}
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: &'static NSString;
    static AVMediaTypeVideo: &'static NSString;
}

pub(crate) struct Native;
fn media_type(media: Media) -> &'static NSString {
    // These immutable NSString constants belong to the linked framework.
    unsafe {
        match media {
            Media::Microphone => AVMediaTypeAudio,
            Media::Camera => AVMediaTypeVideo,
        }
    }
}
pub(super) fn authorization(media: Media) -> Authorization {
    autoreleasepool(|_| {
        Authorization::from_raw(unsafe {
            AVCaptureDevice::authorizationStatusForMediaType(media_type(media))
        })
    })
}
fn text(value: Option<&NSString>, limit: usize) -> Option<String> {
    value
        .filter(|value| value.length() <= limit)
        .map(|value| value.to_string())
}
fn canonical(value: Option<String>) -> Option<String> {
    std::fs::canonicalize(value?)
        .ok()?
        .to_str()
        .map(str::to_owned)
}
impl Backend for Native {
    type KeepAlive = RcBlock<dyn Fn(Bool)>;
    fn snapshot(&self, media: Media) -> Snapshot {
        autoreleasepool(|_| {
            let bundle = NSBundle::mainBundle();
            let authorization = authorization(media);
            let value = bundle.objectForInfoDictionaryKey(&NSString::from_str(media.purpose_key()));
            let purpose = text(
                value
                    .as_ref()
                    .and_then(|value| value.downcast_ref::<NSString>()),
                4096,
            );
            let identifier = text(bundle.bundleIdentifier().as_deref(), 4096);
            let root = canonical(text(Some(&bundle.bundlePath()), 32768));
            let executable = canonical(text(bundle.executablePath().as_deref(), 32768));
            let actual = std::env::current_exe()
                .ok()
                .and_then(|path| std::fs::canonicalize(path).ok())
                .and_then(|path| path.to_str().map(str::to_owned));
            let bundled = match (&root, &executable, &actual) {
                (Some(root), Some(executable), Some(actual)) => {
                    valid_bundle(identifier.as_deref(), root, executable, actual)
                }
                _ => false,
            };
            Snapshot {
                media,
                authorization,
                bundle: bundled,
                purpose: valid_purpose(purpose.as_deref()),
                sandbox: macos_security::entitlement("com.apple.security.app-sandbox"),
                runtime: macos_security::runtime(),
                microphone: match media {
                    Media::Microphone => {
                        macos_security::entitlement("com.apple.security.device.microphone")
                    }
                    Media::Camera => Entitlement::Absent,
                },
                audio_input: match media {
                    Media::Microphone => {
                        macos_security::entitlement("com.apple.security.device.audio-input")
                    }
                    Media::Camera => Entitlement::Absent,
                },
                camera: match media {
                    Media::Camera => {
                        macos_security::entitlement("com.apple.security.device.camera")
                    }
                    Media::Microphone => Entitlement::Absent,
                },
            }
        })
    }
    fn request(
        &self,
        media: Media,
        reply: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<Self::KeepAlive, NotStarted> {
        let _main = MainThreadMarker::new().ok_or(NotStarted(
            "Die macOS-Systemfrage benötigt den AppKit-Hauptthread.",
        ))?;
        // Re-read immediately before dispatch. Every Err is before the SDK
        // request, so only this error permits releasing an unanswered ticket.
        if !self.snapshot(media).requestable() {
            return Err(NotStarted(
                "Der macOS-Freigabestatus hat sich geändert. Bitte erneut prüfen.",
            ));
        }
        let block = RcBlock::new(move |granted: Bool| reply(granted.as_bool()));
        // SAFETY: Explicit UI request already validated the current purpose,
        // bundle and security policy for this exact media type. This is only
        // the public audio/video permission request;
        // no device/input/session/AudioQueue is constructed. The escaping API
        // retains its block; keep our own copy as well until retire/replacement.
        unsafe {
            AVCaptureDevice::requestAccessForMediaType_completionHandler(media_type(media), &block);
        }
        Ok(block)
    }
}
