# macOS AudioQueue route verification

The private source reads the actual queue's CurrentDevice UID and application
stream description and compares them with the explicit selected UID and valid
F32 stream. A setter success alone no longer passes preparation. There is no
default-device query, identity substitution, retry with another UID or automatic
reopen after a mismatch. Checks run after binding, in the full Start preflight,
after native Start and in the existing source owner's bounded status cycle.
The post-Start check must succeed before copied packets can reach Delivery.

During capture, the check also requires a nonzero IsRunning UInt32. Apple
documents that this property can change after Start returns, so it is not
queried at the immediate Start boundary. The first running check is at least
250 ms later. A still-stopped queue then fails conservatively; this is not
verified Mac startup timing or a universal device grace period.

## CF ownership and bounds

Apple explicitly documents that AudioQueueGetProperty duplicates CF results
and the caller releases them, despite the function's Get name. The reader
initializes output to null and adopts a returned non-null CF reference before
status, reported size, type, length or equality validation. The private ABI
seam requires any non-null output to be a valid owned CF reference, including
a partial failure output. Drop releases it on the source thread on every exit.
It never releases the independently owned setter UID as a getter result.

The value must be a CFString of exactly the selected UTF-16 units, bounded to
4096 units. Type and length are checked before character access. Expected UID
uses at most 8192 additional bytes; each check has a fixed 8192-byte stack
buffer and one temporary CF reference. No per-check Rust String/Vec allocation,
new callback registration or production thread. The native getter can allocate
internally and has no hard time or energy bound. Private UIDs are absent from
Debug, serialization and errors. Fixed-size ASBD/UInt32 reads validate exact
reported byte counts; every ASBD field must match the prepared stream.

## Property changes and callback lifetime

The staged native registration now installs CurrentDevice and StreamDescription
property listeners after its explicit UID setter and before the first readback.
Any matching notification retires that attempt, even when the value has already
returned by the next getter. IsRunning is deliberately not watched this way:
its ordinary Start/Stop transitions would falsely retire every capture. Its
existing periodic check and the no-packet timeout remain.

The callback never receives a Rust object address. Its opaque SDK custom data is
a positive, bounded integer generation represented as a pointer value and never
dereferenced. A single process slot holds three atomic words: next generation,
current state and expected queue address. That is 24 bytes on the two 64-bit Mac
targets. The callback checks generation, queue and watched property and attempts
one atomic retirement. No allocation, lock, queue/getter call, dispatch work,
permission scan or user UID occurs on this path. Generation exhaustion fails
closed before reuse; the counter never wraps.

The existing process Permit still excludes overlapping native registrations
through acknowledged disposal. The event slot does not grant or release it.
Changed or closed state cannot admit input, and bind cannot rebind a token.
A stale callback cannot retire the next generation even if the OS reuses the
same queue address. The property callback touches only permanent atomic storage,
so its own custom-data safety does not depend on joining callback entry or
freeing a raw Rust context. There is no per-registration userdata leak or growing
callback registry. These are implementation properties tested synthetically,
not a claim about native callback ordering on an untested Mac.

Apple's RemovePropertyListener documentation describes removal without a callback
join contract. No Remove call is introduced. The existing synchronous Dispose
owns the queue and its resources; failed Dispose retains the registration,
input block, executor and Permit. The input block still closes and drains through
the established owner. New property userdata points to none of those objects.

Event state is checked before preparation, around Start policy/readback, before
and after taking each copied packet, and again after synchronous disposal before
publishing the final tail. Native input admission also checks it before touching
callback extents. Input already retired by normal shutdown ignores late callback
attempts without inventing a device-change error. Owner close preserves an earlier
change while sealing ordinary later notifications. An active event becomes
Unavailable and follows the existing no-automatic-reopen failure path. Dispose
failure still takes priority. Prepared sources keep waiting for explicit Start
or close; the callback records a change without a new wake or polling thread.

## Loss, fallback and observation limits

Route reads share the existing authorization-status cycle, at least 250 ms
after completion of the preceding combined check. A failed read, changed UID
or ASBD, or stopped queue retires arming and packet admission before the owned
executor drain, Stop and Dispose. Queued tail is not delivered after failure.
Existing Dispose-error priority, quarantine and one permit remain. Live closes;
original WAV input retains its accepted prefix as incomplete. Device return
does not restart this attempt. Matching property notifications now also latch
failure between those getter cycles.

These separate observations are not atomic device-route enforcement. A route
can change between reads/checks and revert before the next observation. Earlier
delivered samples in that window cannot be attributed to the chosen hardware
solely from an earlier UID read. This does not prove zero fallback samples or
immediate hot-plug notification. A prepared source waits for explicit Start or
close without continuous polling; Start checks the latest route before arming.
Notifications may arrive late or be absent; the API does not establish that they
precede every affected sample. An already admitted input copy or timeline push
can race retirement, and notifications after the shutdown seal are ignored.
The new latch prevents a reported change/reversion from disappearing, but does
not make route reads, notification delivery and sample attribution atomic.

Only the queue's application ASBD is monitored. A hardware-format change that
the queue transparently converts while retaining that ASBD is not independently
observed. The existing two-second no-packet timeout remains additional loss
handling, without a hard native shutdown bound. Native reads/disposal can block;
the OS can terminate the process.

## Verification and activation

Windows synthetic ABI tests execute the real shared reader and CF ownership
branches: exact Unicode and maximum budget, foreign UID, partial-error output,
null/type/length/size failures, changed ASBD and running state. Each returned CF
reference is counted; duplicate or foreign release fails the test. Source tests
use actually joined synthetic callback executors and common live/original
timelines. Post-Start mismatch prevents first delivery. Running mismatch discards
a second copied packet; the accepted 480-frame/1976-byte WAV prefix is incomplete.

Native AudioQueue/CF bindings and the syntax-only Apple SDK fixture remain
uncompiled/unexecuted on ENVY. The existing fixture now also covers IsRunning,
CFRange and CF function signatures; the Mac check script already runs it and
these source tests. The existing fixture additionally checks property callback
and listener registration signatures and uintptr_t/pointer size. Actual Mac
integer-custom-data roundtrip and notification timing remain untested. No new
SDK, device or application execution is introduced.

Normal Mac source factories and selection stay disabled. Activation still needs
real Mac SDK/compiler/runtime checks, a route/hot-plug strategy addressing the
observation window and actual hardware behavior. The common live/original
controller now retains an unconfirmed release and blocks another microphone
factory after the actual join; see [microphone handoff](native-audio-handoff.md).
That synthetic controller evidence does not establish native Mac disposal or
permit reuse on hardware. Existing TaskBoard access questions remain the triggers.

## Primary references

Reviewed on 2026-11-09 (Europe/Berlin):

- [Apple: CF ownership exception for AudioQueueGetProperty](<https://developer.apple.com/documentation/audiotoolbox/audioqueuegetproperty(_:_:_:_:)>)
- [Apple: CurrentDevice hardware UID](https://developer.apple.com/documentation/audiotoolbox/kaudioqueueproperty_currentdevice)
- [Apple: queue StreamDescription](https://developer.apple.com/documentation/audiotoolbox/kaudioqueueproperty_streamdescription)
- [Apple: IsRunning and delayed notifications](https://developer.apple.com/documentation/audiotoolbox/kaudioqueueproperty_isrunning)
- [Apple: synchronous Dispose and no subsequent callbacks](<https://developer.apple.com/documentation/audiotoolbox/audioqueuedispose(_:_:)>)
- [Apple: property listener registration and custom data](<https://developer.apple.com/documentation/audiotoolbox/audioqueueaddpropertylistener(_:_:_:_:)>)
- [Apple: property callback arguments](https://developer.apple.com/documentation/audiotoolbox/audioqueuepropertylistenerproc)
- [Apple: listener removal](<https://developer.apple.com/documentation/audiotoolbox/audioqueueremovepropertylistener(_:_:_:_:)>)
- [Permission boundaries](macos-source-access.md)
- [Queue and callback ownership](macos-audio-input.md)
