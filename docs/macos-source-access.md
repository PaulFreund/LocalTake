# macOS source permission boundaries and revocation

Current status360: normal Mac microphone selection326 and camera selection360
use explicit, one-use room consent. Generic factories remain disabled. Camera
checks wrap its existing SDK registration before/after Prepare, Check and Start,
and before native-frame copy. Catalog, permission, UI and room retirement stop
waiting sources without bypassing SDK Stop, callback drain or actual joins.
Lifecycle generations invalidate stale choices; the existing actor owns room
cancellation and joins. Normal Mac build360 and183 portable cases are separate
proofs, not runtime permission or sensor acceptance. See
[current parity](native-parity.md) and [camera binding](macos-camera-source.md).

## Historical AudioQueue boundary description before selection326


The private AudioQueue source now reuses the normal microphone UI's read-only
bundle, purpose, security and authorization policy. It checks before native
preparation and again immediately before explicit Start, after any scheduled
recording-start wait. An Authorized status without the complete application
policy is insufficient. After the slower path/signature queries it re-reads the
current AVFoundation authorization. Neither source check requests permission.
The separate UI request still needs a user action and never starts capture.

Closing during a full policy check is observed before allocating the prepared
registration or arming/starting it. A denied start permanently retires that
attempt. Its unstarted registration is disposed without Stop; it cannot retry
itself when permission later changes. OS status and queue calls are separate
operations, so this is not an atomic guarantee against a permission change
between a successful read and a native call. macOS remains the enforcing party.

## Running checks and termination

The existing source worker's 10-ms loop checks only the current AVFoundation
authorization, at most once per 250 ms measured from the preceding read's
completion. It performs no repeated filesystem, entitlement or signature scan.
No additional polling thread or timer is created. This interval is an application
policy, not a measured energy improvement or a hard revocation-latency bound:
scheduling, native calls, callback barriers and Stop/Dispose can take longer.

A non-Authorized result immediately retires packet admission. The source then
uses its existing serial-executor drain, synchronous Stop and Dispose. Previously
admitted callbacks can finish safely, but queued packets are not drained into
the media timeline after the denied result. A later re-grant does not reopen
the failed attempt, recreate a queue, or restart a take/live stream. Disposal
failure retains the registration and single permit and has error priority, as
before. A joined Rust worker alone does not prove native disposal succeeded.

Live failure closes its observer. Original failure marks its existing WAV input
interrupted: the prefix already accepted by that worker is retained and the
take cannot be confirmed complete. No silence is invented. An abrupt process
termination by the OS cannot execute these in-process cleanup paths or recover
samples not yet durable. Device removal, route fallback and format changes are
separate checks still required before enabling the ordinary source factory.

The shared source Permission error now says that microphone access is missing
or revoked without incorrectly naming Android for a Mac failure. Other source
and permission UI behavior is unchanged by that wording.

The source status cycle now also checks the queue's selected UID, application
ASBD and IsRunning through [the route reader](macos-audio-route.md). No extra
thread or full security scan is added. Separate route observations have a window
in which changes can occur; normal Mac selection remains disabled.

## Verification and remaining activation blockers

Windows synthetic tests execute the shared source owner/driver, including an
actual joined synthetic callback executor, explicit live/original starts,
denied and blocked start policy, shutdown during a policy read, revocation,
late callback rejection and a queued tail after a denied read. The original
worker retains 480 valid frames in a 1976-byte WAV segment and reports an
incomplete take. These are synthetic data and a real local WAV worker, not a
Mac microphone or OS permission test.

AVFoundation/NSBundle/Security and AudioQueue bindings remain Mac-only and
uncompiled on ENVY. There are no new native selectors, frameworks, dependencies,
features or lockfile changes. Existing SDK fixtures and
`scripts/native-macos-devices-check.sh` already cover the reused calls and tests.
Run that check first when the existing Mac-access question is answered; it
starts no application, queue, device, permission dialog, signer or installer.

Normal Mac microphone factories and device selection remain disabled pending
real selected UID/no-fallback behavior and the documented route-observation
window, hot-plug/hardware-format behavior,
confirmed disposal during live/original single-permit handoff and real Mac
SDK/compiler/runtime evidence. The CurrentDevice setter still borrows the
registration's own retained UID. The getter's separate output is now adopted
under Apple's documented CF ownership exception and released after bounded
comparison. The existing open access questions in TASK-0155 remain the triggers
for Mac and physical Windows-folder/Pixel evidence.

## Primary references

Reviewed on 2026-11-09 (Europe/Berlin):

- [Apple: current authorization and changes in Settings](<https://developer.apple.com/documentation/avfoundation/avcapturedevice/authorizationstatus(for:)>)
- [Apple: check authorization before capture setup](https://developer.apple.com/documentation/avfoundation/requesting-authorization-to-capture-and-save-media)
- [Apple AVCam: capture-service actor and authorization checks](https://developer.apple.com/documentation/avfoundation/avcam-building-a-camera-app)
- [Existing application bundle/security policy](macos-microphone-consent.md)
- [Existing registration, buffer and disposal ownership](macos-audio-input.md)

Apple's actor sample is an iOS example supporting off-main-thread AVFoundation
use; it is not a Mac build result or a promise that permission revocation always
leaves a running process able to finalize. The 250-ms status interval and
fail-closed integration are LocalTake implementation decisions.
