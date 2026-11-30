# Native microphone handoff and unconfirmed release

The room recorder already waited for the live microphone Source thread before
preparing original audio, and waited for original providers before reopening
live capture. It discarded the live Source close result, however. A successful
thread join alone cannot acknowledge disposal of an AudioQueue whose native
Dispose call failed. The native adapter deliberately retains that registration
and its single process permit on failure.

## Release result and room state

The Mac adapter now reports a typed `audio_source::Error::Release(step, code)`
when synchronous AudioQueueDispose fails. The original native operation and
status code remain visible; the owner still retains the registration and permit
without retry. No native resource or callback lifetime is freed on that result.
This adds no OS function, entitlement, signing change or actual Mac execution.

IdleAudio retains the first blocking factory/close result. Its ordinary close
still signals source and encoder before either join, awaits both and retires
pending preparation. A cancelled close retains those owners; resuming close
obtains the same result after the actual source returns. A Release error and
ambiguous Thread error conservatively block further microphone attempts for
that room. Pause/resume, a new consent revision and source reconfiguration do
not clear the cause or invoke another microphone factory.

Other capture errors, such as Timestamp or an ordinary Stop platform error,
retain the existing explicit retry path once the source has actually joined.
The new classification does not convert every capture failure into a release
failure. The shared controller behavior is exercised on Windows with synthetic
providers; Android/iOS builds and actual platform errors are not established
by those tests.

## Both transitions

Live to original: the Prepare command pins its selected specifications, signals
all idle producers and awaits their actual close paths. If audio is selected
and release is blocked, it reports Finished/source_ready=false with the native
cause. It does not call the original audio factory, start a writer or create
that rejected take's files. Eligibility is still checked after the joins, so
shutdown or a closed command channel cannot open an original source.

Original to live: Provider close retains the typed audio error until Take
records the room's blocking cause. A previous retired-source reason cannot hide
the disposal error. The existing writer finalization and file ownership order
remain; the room passes the cause into IdleAudio before any later live opening.
The Prepare handler checks both owners as well, including a new command already
queued when a take fails. Source reconfiguration preserves that state and keeps
source_ready false for selected audio.

Rejection of another Prepare for the same recording retains the preceding
status and reason. It does not overwrite original completion bytes or replace
a saved/partial status with an invented empty recording. A rejected new
recording has its own failed status. The retained release cause is room state,
not durable recording metadata or a new global plugin mechanism. A new room
does not release the Mac process's separately quarantined native permit.
There is no automatic process restart, disposal retry or new permission request.

## Verification and limits

Synthetic tests use actual Source threads, held joins, the normal live encoder
and recorder loop, isolated temporary profiles/archives and core room leases.
The controller fixture explicitly injects a synthetic clock, archive and Io;
it is not an end-to-end coordinator or native-folder acceptance run. A fake
single slot models retained native ownership; the existing Mac queue-owner
tests independently exercise its real Rust permit/quarantine mechanism.

Cases cover successful live/original/live ordering, close cancellation followed
by unconfirmed release, no original factory/files after failed live disposal,
no live reopen after original disposal failure, replacement/resume/repeated
Prepare, shutdown during close and visibility of a release error after an
earlier source retirement. Completion bytes are compared unchanged on rejected
preparation. Real microphone/camera/speaker, native permission/folder dialogs
and external peers are absent. Local loopback sockets and temporary synthetic
files do not establish physical-device, mobile heat or browser-folder results.

On ENVY, 66 selected tests passed: 7 IdleAudio, 12 media-recorder, 43 Mac-source
and 4 common Source cases. Seven cases are new; 59 existing cases were retained.
The normal Windows client built successfully and was not launched. The first
attempt failed compilation before any test or new unit binary: two fixture
calls incorrectly used `unwrap()` on the previous value returned by
`watch::Sender::send_replace()`. Only those two calls changed before the second
frozen source snapshot and successful five-command Cargo run. First logs and
frozen inputs remain retained. This was not a failed product behavior test.

Mac bindings remain uncompiled/unexecuted on ENVY. The existing Mac check script
also runs the IdleAudio and media-recorder test filters now. Run it first when
the existing Mac-access question is answered; it starts no app, queue, device,
permission prompt, signer or installer. Normal Mac microphone factories and
selection remain disabled until actual SDK/runtime evidence and the separate
route/hot-plug observation limits are addressed. This change does not prove
zero fallback samples or immediate device-loss detection.

- [Queue disposal ownership and source limits](macos-audio-input.md)
- [Selected-route observations and remaining window](macos-audio-route.md)
- [Permission at Prepare and explicit Start](macos-source-access.md)
- [Apple: synchronous AudioQueueDispose](<https://developer.apple.com/documentation/audiotoolbox/audioqueuedispose(_:_:)>)
