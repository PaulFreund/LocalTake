# macOS AudioQueue input: staged registration and source owner

The source now includes an actual private AudioToolbox registration as well as
the packet bridge. It owns a serial DispatchQueue, copied callback block, explicit
UID string, queue buffers and a bounded registration permit, and connects the
existing Source/Control worker to live or original Timeline delivery. Generic
Mac microphone factories remain unavailable. The explicit normal selector326
uses the [current route checks](macos-audio-route.md) and one-use room consent
to bind this owner. Build359 now compiles/links that normal path on PRIDE:
Cargo/worker0,554 exact native inputs from357, arm64/MACOS/min12.0/SDK27.2,
29 warnings. No app, queue, permission dialog or sensor was started. Real
route, hot-plug, policy and live/original handoff acceptance remains open.

[Source-boundary permission and revocation](macos-source-access.md) now reuses the
existing UI policy before preparation and explicit Start. The running source
reads only current authorization at a bounded interval and terminates through
this owned disposal path on loss; actual Mac behavior is still unverified.

[Queue UID/ASBD readback](macos-audio-route.md) now checks the selected identity
after bind, before/after Start and in that bounded source-status cycle, together
with IsRunning during capture. Apple's getter-CF ownership rule is explicit.
Separate observations do not prove atomic route binding, zero fallback samples
or immediate hot-plug detection; those limits remain activation blockers.

Windows tests compile and execute the shared owner/driver with synthetic
registrations. The Mac-only bindings, real queue construction, mach clock and
Apple SDK checks have not been compiled or executed on ENVY. They are source
implementation, not a Mac build or hardware result.

## Format and callback boundary

Admission requires an explicitly checked interleaved, packed, little-endian
32-bit float LPCM stream description with one frame per packet, exact byte/frame
sizes, an integral 8–192 kHz rate and 1–8 channels. No assumed or lossy format
substitution. The delivery side also checks its common Timeline format against
the pool format before emitting samples.

The callback boundary validates SDK buffer capacity, used byte length, complete
frames, packet-count agreement, absence of compressed packet descriptions and
both valid sample/host timestamp flags. Empty callbacks are harmless. Positive
integral sample positions stay within the existing exact-integer budget. Host
ticks are converted with a nonzero mach timebase ratio and checked 128-bit
arithmetic into the common 100 ns time unit. No callback-arrival or wall clock is
substituted for a sample timestamp. The Mac source owner reads
mach_timebase_info and measures mach_absolute_time inside the existing bounded
Instant bracket after explicit start authorization and the scheduled take start.
This measurement is implemented in Mac-only source, not executed here.

Exactly eight reusable byte blocks and two bounded channels are allocated before
publication. A block covers at most 20 ms and 4096 frames; at the largest accepted
format (192 kHz, eight channels) the sample pool contains 983040 bytes. A normal
callback copies into a preallocated block and uses try operations. It never waits
for capacity, encodes, touches a file, writes an archive, calls UI code or creates
a per-packet block. Library atomics/wakeups and error-path destruction do not
provide a wait-free or hard realtime latency guarantee. The intended outer
registration uses an owned serial callback dispatch queue and leaves heavier
work to the existing source worker. Three additional native 20 ms buffers are
allocated before Prepared; at the largest accepted format their PCM capacity is
368640 bytes, making 1351680 bytes with the bridge pool. This bounds declared PCM
storage, not AudioToolbox's internal allocations or total process memory.

Full capacity, malformed metadata and invalid time make this bridge fail
permanently. It does not overwrite queued data, invent silence, skip a missing
packet or resume the same failed Timeline. A consumer lease retains copied bytes
while delivering them and returns the block afterward. No borrowed SDK pointer
is retained. Closing or dropping the consumer closes admission; late callbacks
check that gate before dereferencing native pointers. An already admitted call
can finish against its own channel-owned storage. A separate armed gate rejects
callbacks before the explicit Source start. The normal callback copies and
re-enqueues only while admission remains open. Empty input buffers are recycled;
enqueue errors or caught Rust panics retire the attempt. Panic handling is an
error boundary, not a realtime performance guarantee.

## Shared live and original delivery

A drain processes at most eight blocks per call. Live packets enter the existing
LiveTimeline, which validates order, sample time and finite PCM before sending
room-clock samples to the existing observer. Original packets require the
existing bound StartedTake and writer input and enter the normal Timeline and
WAV worker. Failure closes live observers or marks original input failed; a
failed recording retains only its accepted prefix and cannot become complete.
The existing Source/Control owns explicit start, cancellation and actual thread
joins. The new driver drains at most eight blocks per iteration, waits up to
10 ms using the existing Control condition variable while active, and fails
after two seconds without delivered packets. This adds an active polling path,
not another production Rust thread or a background idle timer. No CPU/thermal
improvement is inferred from it.

Tests include actual common live delivery, a temporary synthetic original WAV
with a valid 480-frame prefix followed by a timestamp gap, and an existing
Source/Control worker that waits for explicit live start and really joins before
a retained late callback is attempted. Additional ownership tests exercise
partial preparation, failed Start/Stop/Dispose, callback retirement during an
actual in-flight synthetic callback, executor/source thread joins, clock failure
before native start and an incomplete WAV prefix after Stop failure. These are
synthetic registrations and data, not native AudioQueue execution.

## Registration and retirement

The private Mac registration calls AudioQueueNewInputWithDispatchQueue with an
owned serial queue. It creates its own bounded CFString UID and borrows that
owned reference for CurrentDevice SetProperty, retaining it until disposal.
Only scalar ASBD data is read through AudioQueueGetProperty. The returned format
must exactly equal the requested validated F32 format before Prepared; a changed
rate/channel layout is rejected instead of silently reinterpreting PCM. Partial
buffer allocations remain owned by the native queue's disposal.

Retirement closes packet admission, then synchronously drains earlier callback
work from the source thread, then attempts immediate Stop and synchronous
Dispose. A final serial barrier precedes releasing the block, dispatch queue and
UID. Stop/Dispose never run from the callback executor. A successful Source
thread join alone is not treated as proof of native disposal. A disposal failure
takes precedence over an earlier error and retains the whole registration and
its permit; it does not retry or free callback storage. The one shared permit
prevents another native input registration after such a failure, bounding this
quarantine to one. After successful disposal the permit is reusable. This also
currently permits only one prepared/running native input at a time; live/original
handoff must respect confirmed closure before activation.

Already published valid blocks can be drained after normal shutdown. Immediate
Stop can discard a partially filled native buffer; the implementation promises
no recovery of that unsent tail. Stop/disposal failures mark original input
incomplete or close live delivery, while accepted WAV segments remain preserved.
OS calls and executor drains have no hard completion-time guarantee.

## Historical activation blockers before route verification

The following records the earlier private-owner stage. CurrentDevice readback
and change checks were subsequently implemented in the linked route adapter,
and explicit normal binding followed in326. Current build proof is359; these
earlier limitations are not a claim that the new build was never attempted.

CurrentDevice SetProperty success is not presented as independent UID readback
verification. The official property page and general CF Get rules reviewed here
did not settle the particular out-parameter ownership/fallback contract. The
implementation therefore never reads, retains or releases a CF result from
AudioQueueGetProperty and does not enable this path. Do not extrapolate the
existing HAL Name/DeviceUID transfer rule or guess a CF release. Resolve route
verification or use a documented alternative that avoids this ambiguous output;
retire on device/format/revocation changes and never accept silent default
microphone fallback.

The [explicit permission owner and bundle/security policy](macos-microphone-consent.md)
are now implemented in source, with synthetic lifetime/policy checks. Permission
completion only refreshes the UI and starts no source. Before connecting the
normal factories, verify this policy on a Mac and finish the route, hot-plug and
revocation checks above. Real Mac compiler/linker, SDK, queue lifecycle and
application runtime evidence remain open. The existing Mac-access question in
TASK-0155 covers the missing build host; no duplicate question is needed.

The Mac check script adds a fifth syntax-only SDK fixture for AudioQueueBuffer,
AudioTimeStamp, SMPTETime and mach timebase layout/flags, now extended with typed
block and function signatures for creation, properties, buffer allocation,
recycling, Start/Stop/Dispose. It enables Clang blocks for that syntax-only file.
The shared owner tests use the existing data-bridge filter. The script starts no
app, queue, device, prompt or speaker. The actual Apple SDK check and any Mac
build remain unexecuted.

The packet bridge uses the prior direct Mac/dev crossbeam-channel 0.5.17
reference (MIT OR Apache-2.0). The native registration adds only a Mac-target root
reference to already locked/cached dispatch2 0.3.1, default features disabled,
std enabled (Zlib OR Apache-2.0 OR MIT). Other lockfile bytes, versions and
checksums are preserved. No AudioToolbox registry crate is added; the narrow raw
ABI is compared with maintainer bindings and has a real SDK fixture pending Mac
execution. Existing block2 and CoreFoundation dependencies are reused.

## Primary references

Reviewed on 2026-11-08:

- [Apple: AudioQueue callback buffer and timestamp](https://developer.apple.com/documentation/audiotoolbox/audioqueueinputcallback)
- [Apple: queue creation with a dispatch queue](<https://developer.apple.com/documentation/audiotoolbox/audioqueuenewinputwithdispatchqueue(_:_:_:_:_:)>)
- [Apple: AudioTimeStamp](https://developer.apple.com/documentation/coreaudiotypes/audiotimestamp)
- [Apple: selected device UID property](https://developer.apple.com/documentation/audiotoolbox/kaudioqueueproperty_currentdevice)
- [Apple: synchronous queue disposal](<https://developer.apple.com/documentation/audiotoolbox/audioqueuedispose(_:_:)>)
- [Apple: immediate Stop semantics](<https://developer.apple.com/documentation/audiotoolbox/audioqueuestop(_:_:)>)
- [Apple: synchronous serial execution](<https://developer.apple.com/documentation/dispatch/dispatchqueue/sync(execute:)-3segw>)
- [Apple: CF ownership rules](https://developer.apple.com/library/archive/documentation/CoreFoundation/Conceptual/CFMemoryMgmt/Concepts/Ownership.html)
- [Maintainer-generated AudioQueue ABI reference](https://docs.rs/objc2-audio-toolbox/0.3.2/src/objc2_audio_toolbox/generated/AudioQueue.rs.html)
- [Crossbeam: bounded channel](https://docs.rs/crossbeam-channel/0.5.17/crossbeam_channel/fn.bounded.html)
- [Dispatch maintainer: owned serial queue](https://docs.rs/dispatch2/0.3.1/dispatch2/struct.DispatchQueue.html)
