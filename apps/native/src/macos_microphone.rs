//! Shared, explicitly scoped camera/microphone TCC requests and preflight.
//! Permission callbacks only refresh UI; the explicit input binder stays inert.
use super::macos_security::{Entitlement, Runtime};
#[cfg(target_os = "macos")]
mod platform;
mod requests;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod ui;
#[cfg(target_os = "macos")]
pub(crate) use ui::PermissionUi;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Media {
    Microphone,
    Camera,
}
impl Media {
    fn purpose_key(self) -> &'static str {
        match self {
            Self::Microphone => "NSMicrophoneUsageDescription",
            Self::Camera => "NSCameraUsageDescription",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Authorization {
    NotDetermined,
    Restricted,
    Denied,
    Authorized,
    Unknown,
}
impl Authorization {
    fn from_raw(value: isize) -> Self {
        match value {
            0 => Self::NotDetermined,
            1 => Self::Restricted,
            2 => Self::Denied,
            3 => Self::Authorized,
            _ => Self::Unknown,
        }
    }
}
fn valid_purpose(value: Option<&str>) -> bool {
    value.is_some_and(|s| {
        !s.trim().is_empty() && !s.contains('\0') && s.encode_utf16().count() <= 4096
    })
}

// Native callers canonicalize all three paths first. Keep this contract pure
// so Windows tests can check Mac path semantics without interpreting them as
// Windows filesystem paths or trusting a plist adjacent to a command-line host.
fn valid_bundle(identifier: Option<&str>, bundle: &str, executable: &str, actual: &str) -> bool {
    let path = |p: &str| {
        p.starts_with('/')
            && p.len() <= 32768
            && !p.contains('\0')
            && !p.split('/').any(|s| matches!(s, "." | ".."))
    };
    // The release identifier or a development variant of it (the installed
    // Mac preview keeps "dev.localtake.native.task155448preview" so its data
    // and macOS grants stay attached). Any other app is rejected.
    let own = |id: &str| {
        id == "dev.localtake.native"
            || id.strip_prefix("dev.localtake.native.").is_some_and(|suffix| {
                !suffix.is_empty()
                    && suffix.len() <= 64
                    && suffix.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
    };
    identifier.is_some_and(own)
        && path(bundle)
        && bundle.ends_with(".app")
        && path(executable)
        && executable == actual
        && executable == format!("{bundle}/Contents/MacOS/localtake-native")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blocked {
    Bundle,
    Purpose,
    UnknownSecurity,
    SandboxMicrophone,
    RuntimeAudio,
    Camera,
}
impl Blocked {
    fn message(self, media: Media) -> &'static str {
        match self {
            Self::Bundle if media == Media::Microphone => {
                "Für den Mikrofonzugriff die zu diesem Programm gehörende LocalTake.app öffnen."
            }
            Self::Bundle => {
                "Für den Kamerazugriff die zu diesem Programm gehörende LocalTake.app öffnen."
            }
            Self::Purpose if media == Media::Microphone => {
                "Der Mikrofon-Nutzungshinweis der App fehlt oder ist ungültig."
            }
            Self::Purpose => "Der Kamera-Nutzungshinweis der App fehlt oder ist ungültig.",
            Self::UnknownSecurity => {
                "Die macOS-Systemberechtigungen dieser App konnten nicht bestimmt werden."
            }
            Self::SandboxMicrophone => {
                "Diese App-Variante besitzt keine Mikrofonfreigabe für die macOS-Sandbox."
            }
            Self::RuntimeAudio => {
                "Diese App-Variante besitzt keine Systemfreigabe für Audioeingabe."
            }
            Self::Camera => {
                "Diese App-Variante besitzt keine Kamerafreigabe für ihre macOS-Sandbox oder Laufzeitbeschränkung."
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Snapshot {
    media: Media,
    authorization: Authorization,
    bundle: bool,
    purpose: bool,
    sandbox: Entitlement,
    runtime: Runtime,
    microphone: Entitlement,
    audio_input: Entitlement,
    camera: Entitlement,
}
impl Snapshot {
    fn policy(self) -> Result<(), Blocked> {
        if !self.bundle {
            return Err(Blocked::Bundle);
        }
        if !self.purpose {
            return Err(Blocked::Purpose);
        }
        if self.sandbox == Entitlement::Unknown || self.runtime == Runtime::Unknown {
            return Err(Blocked::UnknownSecurity);
        }
        if self.media == Media::Camera {
            if self.sandbox == Entitlement::Boolean(true) || self.runtime == Runtime::Hardened {
                match self.camera {
                    Entitlement::Boolean(true) => {}
                    Entitlement::Unknown => return Err(Blocked::UnknownSecurity),
                    _ => return Err(Blocked::Camera),
                }
            }
            return Ok(());
        }
        if self.sandbox == Entitlement::Boolean(true) {
            match self.microphone {
                Entitlement::Boolean(true) => {}
                Entitlement::Unknown => return Err(Blocked::UnknownSecurity),
                _ => return Err(Blocked::SandboxMicrophone),
            }
        }
        if self.runtime == Runtime::Hardened {
            match self.audio_input {
                Entitlement::Boolean(true) => {}
                Entitlement::Unknown => return Err(Blocked::UnknownSecurity),
                _ => return Err(Blocked::RuntimeAudio),
            }
        }
        Ok(())
    }
    fn requestable(self) -> bool {
        self.authorization == Authorization::NotDetermined && self.policy().is_ok()
    }
    fn capture_allowed(self) -> bool {
        self.authorization == Authorization::Authorized && self.policy().is_ok()
    }
    fn message(self, pending: bool, dispatch_failed: bool) -> String {
        self.message_with_selection(pending, dispatch_failed, false)
    }
    fn message_with_selection(
        self,
        pending: bool,
        dispatch_failed: bool,
        selection: bool,
    ) -> String {
        if self.media == Media::Camera {
            let state = if let Err(blocked) = self.policy() {
                blocked.message(self.media)
            } else if pending {
                "macOS-Kamerafreigabe wird angefragt. Bitte den Systemdialog beantworten."
            } else if dispatch_failed {
                "Das Ergebnis der Kamerafrage konnte nicht angezeigt werden. Geräte erneut anzeigen."
            } else {
                match self.authorization {
                    Authorization::NotDetermined => "Kamerazugriff noch nicht erlaubt.",
                    Authorization::Restricted => "macOS schränkt den Kamerazugriff ein.",
                    Authorization::Denied => {
                        "macOS-Kamerazugriff abgelehnt. In den Systemeinstellungen unter Datenschutz prüfen."
                    }
                    Authorization::Authorized => "macOS-Kamerazugriff erlaubt.",
                    Authorization::Unknown => "macOS-Kamerafreigabe konnte nicht bestimmt werden.",
                }
            };
            // With device selection the status alone is enough; the picker
            // itself is the explicit choice.
            if selection {
                return state.into();
            }
            return format!(
                "{state} Kameraaufnahme ist auf macOS noch nicht verfügbar. Eine Freigabe startet keine Aufnahme."
            );
        }
        let state = if let Err(blocked) = self.policy() {
            blocked.message(self.media)
        } else if pending {
            "macOS-Mikrofonfreigabe wird angefragt. Bitte den Systemdialog beantworten."
        } else if dispatch_failed {
            "Das Ergebnis der Mikrofonfrage konnte nicht angezeigt werden. Geräte erneut anzeigen."
        } else {
            match self.authorization {
                Authorization::NotDetermined => "Mikrofonzugriff noch nicht erlaubt.",
                Authorization::Restricted => "macOS schränkt den Mikrofonzugriff ein.",
                Authorization::Denied => {
                    "macOS-Mikrofonzugriff abgelehnt. In den Systemeinstellungen unter Datenschutz prüfen."
                }
                Authorization::Authorized => "macOS-Mikrofonzugriff erlaubt.",
                Authorization::Unknown => "macOS-Mikrofonfreigabe konnte nicht bestimmt werden.",
            }
        };
        if selection {
            return state.into();
        }
        format!(
            "{state} Mikrofonaufnahme ist auf macOS noch nicht verfügbar. Eine Freigabe startet keine Aufnahme."
        )
    }
}

// Private seam for the shared permission UI. Its generic UI code is typechecked
// in Windows tests; only the concrete AVFoundation backend is Mac-only.
pub(crate) trait Backend: 'static {
    type KeepAlive;
    fn snapshot(&self, media: Media) -> Snapshot;
    // Err proves the native request was never invoked. Unknown outcomes keep
    // the process request slot until the actual native completion is observed.
    fn request(
        &self,
        media: Media,
        reply: impl Fn(bool) + Send + Sync + 'static,
    ) -> Result<Self::KeepAlive, NotStarted>;
}
pub(crate) struct NotStarted(pub(crate) &'static str);
#[cfg(target_os = "macos")]
pub(crate) fn bind(app: &super::StudioWindow) -> std::rc::Rc<PermissionUi<platform::Native>> {
    ui::bind(app, platform::Native)
}
#[cfg(target_os = "macos")]
pub(crate) fn bind_sources(
    app: &super::StudioWindow,
    devices: std::rc::Rc<crate::device_ui::DeviceUi>,
    lifecycle: localtake_native_core::Lifecycle,
    selection: crate::source_choices::Selection,
) -> std::rc::Rc<PermissionUi<platform::Native>> {
    ui::bind_sources(
        app,
        platform::Native,
        ui::Sources::new(
            devices,
            selection,
            lifecycle,
            crate::audio_source::macos_input::native_builder(),
        )
        .with_cameras(crate::macos_camera::native_builder()),
    )
}
#[cfg(test)]
mod camera_source_tests;
#[cfg(test)]
#[path = "macos_microphone/source_tests.rs"]
mod source_tests;

// Read-only source boundaries share the UI's exact policy. Re-read just the
// current authorization after the slower filesystem/security queries. Neither
// entry point can request permission, and the running check does not re-read
// paths/signatures/entitlements or construct capture objects.
#[cfg(target_os = "macos")]
pub(crate) fn capture_preflight() -> bool {
    platform::Native
        .snapshot(Media::Microphone)
        .capture_allowed()
        && capture_authorized()
}
#[cfg(target_os = "macos")]
pub(crate) fn capture_authorized() -> bool {
    platform::authorization(Media::Microphone) == Authorization::Authorized
}

#[cfg(target_os = "macos")]
pub(crate) fn camera_capture_preflight() -> bool {
    platform::Native.snapshot(Media::Camera).capture_allowed() && camera_capture_authorized()
}
#[cfg(target_os = "macos")]
pub(crate) fn camera_capture_authorized() -> bool {
    platform::authorization(Media::Camera) == Authorization::Authorized
}

#[cfg(test)]
fn candidate() -> Snapshot {
    Snapshot {
        media: Media::Microphone,
        authorization: Authorization::NotDetermined,
        bundle: true,
        purpose: true,
        sandbox: Entitlement::Absent,
        runtime: Runtime::Plain,
        microphone: Entitlement::Absent,
        audio_input: Entitlement::Absent,
        camera: Entitlement::Absent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_sdk_authorized_value_is_authorized() {
        assert_eq!(Authorization::from_raw(0), Authorization::NotDetermined);
        assert_eq!(Authorization::from_raw(1), Authorization::Restricted);
        assert_eq!(Authorization::from_raw(2), Authorization::Denied);
        assert_eq!(Authorization::from_raw(3), Authorization::Authorized);
        for value in [-1, 4, 256, isize::MIN, isize::MAX] {
            assert_eq!(Authorization::from_raw(value), Authorization::Unknown);
        }
    }
    #[test]
    fn purpose_requires_a_real_nonempty_bounded_message() {
        for value in [
            None,
            Some(""),
            Some(" \t\r\n"),
            Some("\u{2003}"),
            Some("audio\0"),
        ] {
            assert!(!valid_purpose(value));
        }
        assert!(valid_purpose(Some(
            "LocalTake nutzt ausgewählte Mikrofone."
        )));
        assert!(valid_purpose(Some(&"a".repeat(4096))));
        assert!(!valid_purpose(Some(&"a".repeat(4097))));
    }
    #[test]
    fn purpose_budget_counts_utf16_units_before_native_string_conversion() {
        assert!(valid_purpose(Some(&"🎙".repeat(2048))));
        assert!(!valid_purpose(Some(&"🎙".repeat(2049))));
    }
    #[test]
    fn bundle_identity_and_canonical_executable_must_belong_to_the_same_app() {
        let root = "/Applications/LocalTake.app";
        let exe = "/Applications/LocalTake.app/Contents/MacOS/localtake-native";
        assert!(valid_bundle(Some("dev.localtake.native"), root, exe, exe));
        assert!(valid_bundle(Some("dev.localtake.native.task155448preview"), root, exe, exe));
        for id in ["dev.localtake.nativeX", "dev.localtake.native.", "dev.localtake.native.a.b", "dev.localtake.native.x y"] {
            assert!(!valid_bundle(Some(id), root, exe, exe));
        }
        for (id, bundle, executable, actual) in [
            (None, root, exe, exe),
            (Some("other.app"), root, exe, exe),
            (Some("dev.localtake.native"), "relative.app", exe, exe),
            (
                Some("dev.localtake.native"),
                "/Applications/../LocalTake.app",
                exe,
                exe,
            ),
            (
                Some("dev.localtake.native"),
                "/Applications/LocalTake",
                exe,
                exe,
            ),
            (Some("dev.localtake.native"), root, "/bin/other", exe),
            (Some("dev.localtake.native"), root, exe, "/bin/other"),
            (
                Some("dev.localtake.native"),
                root,
                "/Applications/LocalTake.app/Contents/MacOS/other",
                "/Applications/LocalTake.app/Contents/MacOS/other",
            ),
        ] {
            assert!(!valid_bundle(id, bundle, executable, actual));
        }
        assert!(!valid_bundle(
            Some("dev.localtake.native"),
            &format!("/{}.app", "a".repeat(32768)),
            exe,
            exe
        ));
        assert!(!valid_bundle(
            Some("dev.localtake.native"),
            "/LocalTake\0.app",
            exe,
            exe
        ));
    }
    #[test]
    fn sandbox_and_runtime_require_their_own_distinct_boolean_entitlements() {
        let mut s = candidate();
        assert_eq!(s.policy(), Ok(()));
        s.sandbox = Entitlement::Boolean(true);
        s.audio_input = Entitlement::Boolean(true);
        assert_eq!(s.policy(), Err(Blocked::SandboxMicrophone));
        s.microphone = Entitlement::Boolean(true);
        assert_eq!(s.policy(), Ok(()));
        s = candidate();
        s.runtime = Runtime::Hardened;
        s.microphone = Entitlement::Boolean(true);
        assert_eq!(s.policy(), Err(Blocked::RuntimeAudio));
        s.audio_input = Entitlement::Boolean(true);
        assert_eq!(s.policy(), Ok(()));
        s.sandbox = Entitlement::Boolean(true);
        assert_eq!(s.policy(), Ok(()));
        for value in [
            Entitlement::Absent,
            Entitlement::Boolean(false),
            Entitlement::Unknown,
        ] {
            s.microphone = value;
            assert!(s.policy().is_err());
            s.microphone = Entitlement::Boolean(true);
            s.audio_input = value;
            assert!(s.policy().is_err());
            s.audio_input = Entitlement::Boolean(true);
        }
    }
    #[test]
    fn unknown_security_or_invalid_bundle_purpose_blocks_even_an_authorized_status() {
        for mode in 0..4 {
            let mut s = candidate();
            s.authorization = Authorization::Authorized;
            match mode {
                0 => s.bundle = false,
                1 => s.purpose = false,
                2 => s.sandbox = Entitlement::Unknown,
                3 => s.runtime = Runtime::Unknown,
                _ => unreachable!(),
            }
            assert!(s.policy().is_err());
            assert!(!s.requestable());
        }
    }
    #[test]
    fn only_an_undetermined_authorization_can_start_a_new_request() {
        let mut s = candidate();
        assert!(s.requestable());
        for status in [
            Authorization::Restricted,
            Authorization::Denied,
            Authorization::Authorized,
            Authorization::Unknown,
        ] {
            s.authorization = status;
            assert!(!s.requestable());
        }
        assert!(s.message(false, false).contains("noch nicht verfügbar"));
    }
    #[test]
    fn pending_and_delivery_failure_are_distinct_from_granted_permission() {
        let s = candidate();
        assert!(s.message(true, false).contains("Systemdialog"));
        assert!(s.message(false, true).contains("konnte nicht angezeigt"));
        let mut blocked = s;
        blocked.purpose = false;
        assert!(blocked.message(true, false).contains("Nutzungshinweis"));
    }
    #[test]
    fn capture_needs_authorized_and_the_same_complete_policy_as_the_request_ui() {
        let mut s = candidate();
        for authorization in [
            Authorization::NotDetermined,
            Authorization::Restricted,
            Authorization::Denied,
            Authorization::Unknown,
        ] {
            s.authorization = authorization;
            assert!(!s.capture_allowed());
        }
        s.authorization = Authorization::Authorized;
        assert!(s.capture_allowed());
        for mode in 0..6 {
            let mut blocked = s;
            match mode {
                0 => blocked.bundle = false,
                1 => blocked.purpose = false,
                2 => blocked.sandbox = Entitlement::Unknown,
                3 => blocked.runtime = Runtime::Unknown,
                4 => blocked.sandbox = Entitlement::Boolean(true),
                5 => blocked.runtime = Runtime::Hardened,
                _ => unreachable!(),
            }
            assert!(!blocked.capture_allowed());
        }
        s.sandbox = Entitlement::Boolean(true);
        s.runtime = Runtime::Hardened;
        s.microphone = Entitlement::Boolean(true);
        s.audio_input = Entitlement::Boolean(true);
        assert!(s.capture_allowed());
        assert!(!s.requestable());
    }

    #[test]
    fn camera_requires_its_own_boolean_entitlement_for_sandbox_or_hardened_runtime() {
        for (sandbox, runtime) in [
            (Entitlement::Boolean(true), Runtime::Plain),
            (Entitlement::Absent, Runtime::Hardened),
            (Entitlement::Boolean(true), Runtime::Hardened),
        ] {
            let mut s = Snapshot {
                media: Media::Camera,
                sandbox,
                runtime,
                ..candidate()
            };
            s.microphone = Entitlement::Boolean(true);
            s.audio_input = Entitlement::Boolean(true);
            for value in [
                Entitlement::Absent,
                Entitlement::Boolean(false),
                Entitlement::Unknown,
            ] {
                s.camera = value;
                assert_eq!(
                    s.policy(),
                    Err(if value == Entitlement::Unknown {
                        Blocked::UnknownSecurity
                    } else {
                        Blocked::Camera
                    })
                );
                assert!(!s.requestable());
                s.authorization = Authorization::Authorized;
                assert!(!s.capture_allowed());
                s.authorization = Authorization::NotDetermined;
            }
            s.camera = Entitlement::Boolean(true);
            assert!(s.requestable());
            // Camera never substitutes microphone/audio-input facts, or
            // requires those unrelated grants for a camera-only request.
            s.microphone = Entitlement::Unknown;
            s.audio_input = Entitlement::Unknown;
            assert_eq!(s.policy(), Ok(()));
        }
    }

    #[test]
    fn plain_unsandboxed_camera_policy_does_not_invent_a_signature_requirement() {
        for sandbox in [Entitlement::Absent, Entitlement::Boolean(false)] {
            for camera in [
                Entitlement::Absent,
                Entitlement::Boolean(false),
                Entitlement::Unknown,
            ] {
                let s = Snapshot {
                    media: Media::Camera,
                    sandbox,
                    camera,
                    ..candidate()
                };
                assert!(s.requestable());
            }
        }
        let s = Snapshot {
            camera: Entitlement::Boolean(true),
            ..candidate()
        };
        assert_eq!(
            Snapshot {
                sandbox: Entitlement::Boolean(true),
                ..s
            }
            .policy(),
            Err(Blocked::SandboxMicrophone)
        );
        assert_eq!(
            Snapshot {
                runtime: Runtime::Hardened,
                ..s
            }
            .policy(),
            Err(Blocked::RuntimeAudio)
        );
    }

    #[test]
    fn camera_purpose_bundle_security_and_sdk_authorization_all_remain_required() {
        let mut s = Snapshot {
            media: Media::Camera,
            ..candidate()
        };
        assert!(s.requestable());
        for auth in [
            Authorization::Restricted,
            Authorization::Denied,
            Authorization::Unknown,
        ] {
            s.authorization = auth;
            assert!(!s.requestable());
            assert!(!s.capture_allowed());
        }
        s.authorization = Authorization::Authorized;
        assert!(s.capture_allowed());
        assert!(!s.requestable());
        for blocked in [
            Snapshot { bundle: false, ..s },
            Snapshot {
                purpose: false,
                ..s
            },
            Snapshot {
                sandbox: Entitlement::Unknown,
                ..s
            },
            Snapshot {
                runtime: Runtime::Unknown,
                ..s
            },
        ] {
            assert!(!blocked.capture_allowed());
            assert!(!blocked.requestable());
        }
    }

    #[test]
    fn each_media_uses_its_own_purpose_and_honest_non_capture_status() {
        assert_eq!(
            Media::Microphone.purpose_key(),
            "NSMicrophoneUsageDescription"
        );
        assert_eq!(Media::Camera.purpose_key(), "NSCameraUsageDescription");
        let s = Snapshot {
            media: Media::Camera,
            ..candidate()
        };
        assert!(s.message(false, false).contains("Kamera"));
        assert!(s.message(true, false).contains("Systemdialog"));
        assert!(s.message(false, true).contains("konnte nicht angezeigt"));
        assert!(s.message(false, false).contains("startet keine Aufnahme"));
        assert!(
            Snapshot {
                purpose: false,
                ..s
            }
            .message(false, false)
            .contains("Kamera-Nutzungshinweis")
        );
        assert!(
            Snapshot { bundle: false, ..s }
                .message(false, false)
                .contains("Kamerazugriff")
        );
    }
}
