# macOS microphone preflight and development bundle

The current explicit request owner and security policy are described in
[macOS microphone consent](macos-microphone-consent.md). The sections below record
the original turn194 read-only preflight and the still unchanged development
bundle command. The later queue owner is described in
[macOS audio input](macos-audio-input.md). Explicit microphone selection326 now
uses the selected-route checks and one-use room consent; generic factories stay
disabled. Normal Mac build359 verifies the current source at compile/link time
(Cargo/worker0, arm64/MACOS/min12.0/SDK27.2,29 warnings). Runtime policy and
device acceptance remain open; no app or sensor was started for that build.

## Original read-only preflight (turn194)

The normal Mac startup and the existing device refresh read microphone
authorization with `AVCaptureDevice authorizationStatusForMediaType:` and
`AVMediaTypeAudio`. The UI distinguishes not determined, restricted, denied,
authorized and unknown values. The read creates no capture device, input or
session and never asks for permission. Device enumeration alone still does not
prove microphone access or a usable recording format.

The same preflight reads the main bundle's `NSMicrophoneUsageDescription`, checks
that the value really is an NSString, bounds it to 4096 UTF-16 units before Rust
conversion, and rejects missing, blank or NUL-containing messages. A missing or
invalid purpose is reported in the device area. Permission status is read again
on an explicit device refresh rather than treated as a permanent grant.

At that stage the Mac microphone selector was disabled because its selected-input
capture provider was still missing. The Android request button was hidden on Mac. On
Android its default visibility and behavior remain intact. No new permission
button, background poller, callback owner or native request selector is installed
in this slice. An authorized status and a valid purpose alone do not establish
sandbox or hardened-runtime entitlements and do not authorize starting a source.
The visible status explicitly says microphone recording is unavailable.

## Local development bundle

`apps/native/macos/Info.plist` provides the LocalTake executable and bundle
identity, version, a macOS 12 minimum and a real microphone purpose describing
local originals and direct room audio. It changes no system setting, signing
identity, sandbox or entitlement. It does not yet describe camera capture.

On an actual Mac with existing Rust, Xcode tools and Node.js, first run the SDK
and build checks, then optionally create the local development bundle:

```sh
sh scripts/native-macos-devices-check.sh --offline
node scripts/native-macos-dev-bundle.mjs --offline
```

Omit `--offline` only if the existing dependency cache is incomplete. Neither
command installs a toolchain. The bundle command is Mac-only and performs a
normal locked Cargo build with two jobs, no incremental compilation/debug info,
and a macOS 12 deployment target. It takes the exact normal executable from the
successful Cargo JSON result; a failed, ambiguous, foreign-manifest or test
artifact is rejected.

Before packaging, it requires a regular file no larger than 128 MiB with a native
64-bit MH_EXECUTE Mach-O header matching the running Node host architecture
(arm64 or x64). This is a header/selection guard, not proof a program can launch.
Under Rosetta, use a Node/Rust combination producing the same architecture;
cross-architecture and universal headers are deliberately rejected by this
development path. Full distribution packaging is a separate future task.

The command lints the source and copied plist with the actual Mac `plutil`, then
creates a fresh `work/macos-dev-bundle-*/LocalTake.app/Contents` layout, copies
the executable and plist, verifies their bytes/hashes and writes Cargo logs and a
receipt. Existing bundles and originals are preserved. The command performs no
explicit signing, notarization, installation, launch or permission request.
Apple's linker may itself emit an ad-hoc signature; `signingPerformed: false`
means this packaging command did not run a signing operation, not that it has
inspected or disproved an embedded signature. TCC identity and launch behavior
must still be verified on that Mac.

## Evidence and limits

On Windows, three Rust policy tests cover the exact authorization values and
purpose-message boundaries, and six Node tests cover Cargo artifact selection,
native-header checks, small synthetic layout copies, old-output preservation,
rejection before output creation and refusal to build on this non-Mac host.
The synthetic files are 40-byte header fixtures, not Mac programs or successful
Mac bundles. They are retained as local test evidence and never executed.

The actual AVFoundation/NSBundle adapter is cfg-excluded on Windows. No Mac
compiler, framework linker, SDK, plist lint, TCC query, prompt, bundle build,
installation, app launch, microphone or speaker result has been obtained here.
The existing Mac check script adds a fourth syntax-only SDK contract for the
NSInteger/status values and exact query/bundle selectors, plus a plist lint and
the new Rust policy filter. It does not execute that Objective-C fixture.

At the end of turn194, selected microphone capture, permission-request ownership,
revocation while capturing, timestamps, bounded callback transfer and actual
source cancellation/joins remained open. Later source work is linked above. The
Mac-access question in TASK-0155 remains open; no duplicate contact is needed.

## Primary references

Reviewed on 2026-11-08:

- [Apple: macOS media authorization and purpose descriptions](https://developer.apple.com/documentation/bundleresources/requesting-authorization-for-media-capture-on-macos)
- [Apple: read authorization status](<https://developer.apple.com/documentation/avfoundation/avcapturedevice/authorizationstatus(for:)>)
- [Apple: asynchronous permission requests](<https://developer.apple.com/documentation/avfoundation/avcapturedevice/requestaccess(for:completionhandler:)>)
- [Apple: NSMicrophoneUsageDescription](https://developer.apple.com/documentation/bundleresources/information-property-list/nsmicrophoneusagedescription)
- [Slint: macOS packaging](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/macos/packaging/)
- [Maintainer-generated AVFoundation 0.3.2 selector/ABI reference](https://docs.rs/objc2-av-foundation/0.3.2/src/objc2_av_foundation/generated/AVCaptureDevice.rs.html)

The adapter declares one narrow public system selector using the existing objc2
runtime. It adds no AVFoundation registry crate or copied implementation. Only
the existing Foundation 0.3.2 NSBundle feature is enabled; Cargo.lock and all its
existing package versions/checksums remain unchanged.
