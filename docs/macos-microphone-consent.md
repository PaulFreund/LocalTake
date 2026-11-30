# macOS microphone consent and owner lifetime

The normal Mac UI now binds an explicit AVFoundation microphone request owner.
Startup and “Geräte anzeigen” only read status and policy. A request needs the
user's permission button, current NotDetermined authorization, no locked source
choice or busy device operation, and a valid bundle/security preflight. Denied,
restricted, unknown and already authorized states do not launch another request.
There is no automatic queue, device, take, live stream or session start after a
completion. Since326, explicit normal Mac microphone selection uses the
[selected-route checks](macos-audio-route.md) and one-use room consent. Generic
factories remain disabled. The normal arm64 Mac build360 includes this path and the explicit camera
binder: Cargo/worker Exit0,561 exact native inputs from360-a2,
MACOS/min12.0/SDK27.2,28 remaining warnings. Camera selection checks its own
permission snapshot; a microphone grant cannot authorize a camera. Both use the
existing shared request owner, with no new prompt queue or polling timer.
No app, permission dialog, queue or sensor was started. Actual route/hot-plug/
TCC/runtime acceptance remains separate. Evidence: work/task155-turn360-checkpoint.json.

The private source now reuses this policy at Prepare and explicit Start, with
bounded authorization-only checks during capture. See
[source boundaries and revocation](macos-source-access.md). This does not enable
the ordinary Mac source factory or prove native policy behavior on ENVY.

The button has a Mac label on Mac. Android retains its default label; the shared
button also disables during device queries. The normal unsigned Android APK360
contains the current shared Slint sources. It was compiled and package-checked,
without installing or running it on a device.

## Bundle and security facts

The preflight requires the known `dev.localtake.native` main bundle, a canonical
absolute `.app` path, and the exact current executable under
`Contents/MacOS/localtake-native`. Main-bundle and Rust executable paths must
agree; an adjacent plist in a command-line host is not substituted for the app.
Strings are bounded before Rust conversion. The existing nonblank,
NUL-free `NSMicrophoneUsageDescription` check retains its 4096 UTF-16-unit budget.

The folder picker and microphone policy share one read-only SecTask entitlement
helper. Its task, value and error CF references retain the earlier explicit
ownership and cleanup behavior. Both outputs are adopted before validation,
including an API result with a value and an error together. The picker's existing
rule still rejects sandbox/unknown direct path persistence; microphone permission
does not establish filesystem access or implement sandbox bookmarks.

Runtime policy reads the current SecCode, dynamically validates its identity,
then adopts its signing-information dictionary and reads typed integer signature
flags. Missing, invalid, floating or out-of-range flags, failed validation and
unsigned/unverifiable code produce Unknown rather than an assumed plain runtime.
This is a read-only local query, not a signing, entitlement or trust-policy change.
Security calls and canonical filesystem reads have no hard latency bound. The
permission UI introduces no background poller or repeated permission timer;
the private source's running check reads only authorization status.

The two current Apple resource entitlements are distinct:

| App restriction                       | Required true Boolean                                    |
| ------------------------------------- | -------------------------------------------------------- |
| App Sandbox enabled                   | `com.apple.security.device.microphone`                   |
| Hardened Runtime enabled              | `com.apple.security.device.audio-input`                  |
| Both enabled                          | Both respective keys                                     |
| Neither enabled, known valid identity | No extra resource entitlement required by this preflight |

A true key for the other restriction is not substituted. Unknown required facts
block the request. The current development-bundle helper changes no signature or
entitlement; creating a `.app` layout alone does not prove this policy passes.
An existing valid/ad-hoc signature may be inspected on a Mac. An unsigned or
unverifiable build remains blocked here; no automatic signing fix is attempted.
These checks are application preflight, not a replacement for OS enforcement or
proof that capture works.

## Request, copied block and shutdown

One owner admits one pending generation and at most one queued UI recheck. The
public request selector receives a copied block with the correct Objective-C BOOL
argument. The block captures only owned Send+Sync request state and a Slint weak
window. Native callback code never reads AppKit widgets or applies permission UI
directly. It queues a Slint event-loop callback, whose refresh queries the latest
authorization and security facts. The native completion Boolean alone never
marks a source as authorized or starts media.

Inline and repeated callbacks are safe. Duplicate replies post no second update.
Dispatch failure or a caught Rust dispatcher panic releases the pending attempt
with a failure state; an old reply cannot clear or replace a newer generation.
A late returned native block handle is retained only for its current generation.
There is no RefCell borrow or state lock held across the native request or UI
dispatcher. No new production Rust worker or polling timer is introduced.

The main-window close path, event-loop return and owner Drop retire admission.
Retirement suppresses later callbacks and queued UI updates, releases the UI
owner's block copy and prevents reopening the owner. A status query that finishes
after retirement is not rendered. AVFoundation's escaping request may retain its
own copy until its callback completes; its Arc state remains safe. Retirement is
not claimed to cancel the OS dialog, revoke a permission or join an OS callback.
The app does not wait indefinitely for the user to answer before closing.

## Evidence and remaining work

The shared Rust request gate, policy decisions and generic Slint UI wiring are
compiled by Windows tests. Synthetic tests cover single admission, refresh while
pending, inline/duplicate reply, failed/panicking dispatch, shutdown before/after
queued delivery, owner Drop, status query retirement, a real synthetic callback
thread and generation/poison handling. Existing folder and device tests cover
related regressions. No native dialog or sensor is invoked by those tests.

Mac-only AVFoundation, NSBundle and Security bindings are excluded on Windows.
The normal build359 on PRIDE supplies the current Mac compiler/link proof;
it does not turn portable tests into Mac runtime evidence. The existing
syntax-only SDK fixture includes BOOL/request selectors, bundle selectors,
Security prototypes and the runtime flag. It was not rerun in359. Signature
policy, TCC, native callback and actual device behavior remain unverified by
that build.

Selected-device readback and change checks are implemented as described in the
route document; their actual Mac runtime evidence remains open. Source-boundary
checks and revocation termination are implemented and synthetically tested as
described in the linked source document; actual Mac policy/revocation behavior
remains unverified. Original archive integrity and explicit
start requirements stay in the existing source/controller paths. Access was
restored for359. The current platform matrix separates build proof from missing
normal camera/screen wiring and actual Mac device acceptance.

## Primary references

Reviewed on 2026-11-09 (Europe/Berlin):

- [Apple: explicit async request and UI callback threading](<https://developer.apple.com/documentation/avfoundation/avcapturedevice/requestaccess(for:completionhandler:)>)
- [Apple: microphone purpose](https://developer.apple.com/documentation/bundleresources/information-property-list/nsmicrophoneusagedescription)
- [Apple: Sandbox microphone entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.device.microphone)
- [Apple: Hardened Runtime audio-input entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.device.audio-input)
- [Apple: owned entitlement values and errors](<https://developer.apple.com/documentation/security/sectaskcopyvalueforentitlement(_:_:_:)>)
- [Apple: dynamic identity validation](<https://developer.apple.com/documentation/security/seccodecheckvalidity(_:_:_:)>)
- [Apple: signing-information ownership and validation prerequisite](<https://developer.apple.com/documentation/security/seccodecopysigninginformation(_:_:_:)>)
- [Apple: signature flag definitions](https://github.com/apple-oss-distributions/Security/blob/main/OSX/libsecurity_codesigning/lib/CSCommon.h)
- [Slint: Weak event-loop bridge](https://docs.rs/slint/1.18.1/slint/struct.Weak.html#method.upgrade_in_event_loop)
