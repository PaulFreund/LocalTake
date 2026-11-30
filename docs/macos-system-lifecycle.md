# macOS system sleep and wake

The desktop `Monitor` now has an AppKit source adapter for genuine system sleep
and wake. It uses the shared `NSWorkspace` notification center and filters both
notification names and the shared workspace sender. Window focus, minimization,
display sleep and session activation do not produce an interruption through this
adapter.

`NSWorkspaceWillSleepNotification` publishes `Lifecycle::suspend()`;
`NSWorkspaceDidWakeNotification` publishes `Lifecycle::resume()`. The existing
bounded watch signal coalesces duplicate state changes while retaining an
interruption generation even if sleep and wake arrive before the session actor
polls. The existing actor closes the room and media owners, signals cancellation
before their actual joins, and requires an explicit room confirmation for the
current generation. Wake never opens a room or starts a source or recording.

## Ownership and shutdown

Creation requires a `MainThreadMarker`, retained by the registration to keep its
owner on the main thread. Exactly two copied blocks, observer tokens, the shared
workspace and its center remain owned until removal. With a nil operation queue,
Foundation invokes each block synchronously on its posting thread. Each block
captures only owned, thread-safe Rust signal state and one event enum; it neither
reads the notification nor captures a UI or borrowed Objective-C object.

The callback performs an atomic admission check and one existing Lifecycle
publication. It creates no worker, timer or event queue and does no media work,
filesystem work, native UI access, cancellation wait or join. This is bounded
application work, not a wait-free or hard latency guarantee: the existing watch
signal has internal synchronization.

Retirement closes admission before removing each exact observer/name/sender
entry. A callback admitted before retirement can finish its publication; its
copied block keeps its old signal state alive through an `Arc`. It cannot address
a new monitor or freed registration. Removal is not assumed to join callbacks.
Callbacks arriving after retirement are ignored. The registration has no strong
reference cycle. Rust unwind during partial installation follows the same
cleanup path; Objective-C exceptions and allocator failure are not recovered.

`launch()` holds the monitor across `launch_with()`, including normal session and
device joins. The session actor, rather than an OS callback, owns durable work
and media shutdown. The adapter does not request a sleep assertion or use the OS
notification window to wait for finalization. Actual suspension can interrupt
work before every tail sample is durable; existing saved originals and identity
remain the recovery boundary. Notification receipt and completion before OS
freeze are not guaranteed by a Windows test.

## Verification and remaining evidence

Six synthetic Rust tests exercise duplicate coalescing, rapid sleep/wake, late
sleep and wake suppression, retirement and drop, partial-install unwind,
independent monitor state, concurrent callbacks and an admitted callback that
outlives its owner until its actual test-thread join. They make no native Mac
notification calls and never request system sleep. Windows also retains its
existing real power-registration/token-retirement test without sleeping the OS.
The targeted common lifecycle tests check room admission, interruption handling,
explicit confirmation and cancellation/actual-join ordering.

The macOS adapter is excluded by cfg on Windows. Passing Windows tests or a
Windows application build does **not** compile, link or execute AppKit. Actual
Mac compiler/SDK checks, observation delivery, registration/removal behavior,
UI responsiveness, suspend/wake during recording/transfer/export and persistence
recovery remain open pending the existing Mac-access question in TASK-0155.

On that Mac, first run:

```sh
sh scripts/native-macos-devices-check.sh
# With an already populated dependency cache:
sh scripts/native-macos-devices-check.sh --offline
```

The script adds a syntax-only Objective-C SDK check for workspace notification
constants, block signatures, sender filtering and exact observer removal, then
runs the synthetic monitor filter and normal builds. It starts no client,
inventory probe, dialog, sensor, speaker, system sleep or signing operation.
This SDK check has not been executed on ENVY.

The direct `block2 = 0.6.2` dependency is macOS-only and uses an already locked,
cached MIT-licensed package. The manifest enables NSWorkspace and Foundation
notification/block features. Only one root dependency reference is added to
Cargo.lock; all existing package versions and checksums are retained. No platform
permission, system setting, signing configuration or common protocol changes.

## Primary references

Reviewed on 2026-11-08 against current official documentation and the exact
locked objc2 0.6.5, AppKit/Foundation 0.3.2 and block2 0.6.2 bindings:

- [NSWorkspace willSleepNotification](https://developer.apple.com/documentation/appkit/nsworkspace/willsleepnotification)
- [NSWorkspace didWakeNotification](https://developer.apple.com/documentation/appkit/nsworkspace/didwakenotification)
- [Workspace notificationCenter](https://developer.apple.com/documentation/appkit/nsworkspace/notificationcenter)
- [Block observer delivery and ownership](<https://developer.apple.com/documentation/foundation/notificationcenter/addobserver(forname:object:queue:using:)>)
- [Specific observer removal](<https://developer.apple.com/documentation/foundation/notificationcenter/removeobserver(_:name:object:)>)
- [Slint threading and event loop](https://docs.slint.dev/latest/docs/rust/slint/#threading-and-event-loop)
