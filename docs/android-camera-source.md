# Android Camera2 capture owner

`CameraCapture` owns one explicitly named Camera2 device, one capture session,
one two-image `ImageReader`, one callback thread and two fixed NV12 destinations.
`CameraFrame` validates each acquired image and invokes the synchronous native
layout copier; the owner closes that
image before it closes the OS objects. No permission request, default device,
fallback quality, encoder, file or network output. The producer supplies raw
pixels. Explicit owned-buffer color/orientation adapters run on the Rust worker
after the exact Java packet release; see [orientation](android-camera-orientation.md).

The agreed raw dimensions must be an advertised YUV_420_888 output size within
the existing NV12 limits. The integer target rate must have an advertised fixed
AE range and a compatible minimum frame duration. A requested AE rate does not
guarantee actual frame cadence. Timestamp source must be REALTIME and sensor
orientation must be a quadrant angle. Unknown timebases are refused. Original
nanoseconds and orientation are returned unchanged; Rust clock correlation is
still required before these frames enter a take timeline.
[Android FPS request](https://developer.android.com/reference/android/hardware/camera2/CaptureRequest#CONTROL_AE_TARGET_FPS_RANGE),
[timestamp source](https://developer.android.com/reference/android/hardware/camera2/CameraCharacteristics#SENSOR_INFO_TIMESTAMP_SOURCE).

`CameraOwnership` holds one process-wide owner slot. Activity and capture
generations are positive, nonwrapping tokens. Creating a new Activity revokes
the previous Activity and signals its owner to stop, but retains that exact
owner until actual join. A new Activity cannot open a second camera while the
old one is closing. Late pause/destroy/resume calls and joins from an old
Activity cannot authorize it or retire a newer owner. Lifecycle callbacks only
change authority and signal stop; they do not take the allocation/open lock or
wait for OS cleanup. The explicit factory/open, start, preparation wait, frame
wait and close/join operations require a worker. Resume does not reopen.
Permission and current process ownership are checked again before opening,
configuring, starting and publishing. Since continuation357 the ordinary Android
UI uses `android_camera` to bind an explicit current catalog choice to one room
and to the existing recording/live Rust source. The generic
`android_cameras::CAPTURE_SUPPORTED` gate remains false; only the scoped binder
can provide these routes. Selection and room binding do not open a camera.
Catalog replacement, permission loss, Activity interruption and UI/room end
permanently revoke old factories and wake prepared sources before Start.
The exact AndroidApp remains retained through actual producer/thread join.
Clock, metadata, cadence, color and orientation checks are unchanged. This is
source/build integration, not a positive physical Camera2 or mixed-session test.

Continuation357 evidence: ten new portable software-Slint/cancellation tests,
70 targeted native tests passed in total, seven existing opt-in tests skipped.
The normal ARM64 app and unsigned APK built successfully with no probe features;
neither app nor sensors were started. Source, test and actual build receipts:
`work/task155-turn357-checkpoint.json`. Camera selection requires API33 for the
existing per-image [Image.getDataSpace](https://developer.android.com/reference/android/media/Image#getDataSpace()) contract.

Opening/configuring does not submit a capture request. `awaitPrepared` has a
finite 1–10,000 ms worker budget and wakes on configuration or stop.
`prepared()` means ready to accept the explicit start, not running. `start()`
accepts one request only after preparation; it posts the repeating request to
the camera event thread. Its return value acknowledges enqueueing, not receipt
of a frame. Starts before preparation, repeated starts and starts after stop
are refused. A stop racing the OS start call cannot restore RUNNING or publish
new data. A session may be configured and held without filling the two frame
slots. This is separate from Camera2 surface-buffer preallocation.
[Camera2 configured/ready contract](https://developer.android.com/reference/android/hardware/camera2/CameraCaptureSession.StateCallback#onConfigured(android.hardware.camera2.CameraCaptureSession)),
[explicit repeating request](https://developer.android.com/reference/android/hardware/camera2/CameraCaptureSession#setRepeatingRequest(android.hardware.camera2.CaptureRequest,%20android.hardware.camera2.CameraCaptureSession.CaptureCallback,%20android.os.Handler)).

`CameraMailbox` contains exactly two fixed-size direct NV12 buffers (at most
24,883,200 bytes together). A producer
reserves a new nonwrapping sequence, validates/copies, then publishes. The
consumer waits on a condition and releases the exact packet sequence after
copying/using it, before awaiting another. Queued packets retain FIFO order.
One slot can remain leased while the next frame is written/published; this
absorbs bounded scheduling jitter. A late acknowledgement cannot release a newer
packet. Two occupied slots fail the source explicitly; it never overwrites a held frame,
silently drops one or grows a queue. Invalid or regressing timestamps fail.
Close wakes waiters and preserves an already leased buffer through late release.
Each packet exposes an independent read-only direct view; changing that view's
position/limit cannot change the next lease. Packet data is borrowed until
release; consumers must not retain/use it after release. The future Rust/JNI
consumer must release the exact sequence on every success/error path. Direct
buffer lifetime follows its Java references; close does not promise immediate
native-memory reclamation while a packet is still retained.

Stop rejects new publications immediately, then posts OS cleanup to the camera
thread. The first stop reason wins, including a normal stop racing a copy;
cleanup failures remain errors. Late open/configure completions close their own objects. Session stop
and device close precede reader close; reader release waits for the exact
device `onClosed`. A worker-only bounded `closeAndJoin` waits for that callback
and actual callback-thread termination, then retires the Activity slot once.
UI/camera-thread waits are rejected. Timeout returns false and retains the
owner/thread for a later join; it is never reported as successful release.
An open that was refused before creating a device has no device-close callback.
[Android close contract](https://developer.android.com/reference/android/hardware/camera2/CameraDevice#close()),
[state callbacks](https://developer.android.com/reference/android/hardware/camera2/CameraDevice.StateCallback).

Pure Java mailbox checks cover exact leases, stale releases/publications, FIFO
ordering and safe slot reuse,
pending/leased overrun, close during write, held-buffer integrity, timestamp
failure, timeout bounds and publish/close wakeups. The separate synthetic probe
builds against the actual production owner. Physical cameras, API26–35,
permission loss during an active product take, forced service errors, native
clock integration and sustained throughput remain separate acceptance work.
Run the pure contracts with `scripts/native-android-camera-contract-test.ps1`;
they compile the complete Java bridge against the existing API36 jar and make
no Android service calls.

The current 29 pure Java groups also cover direct/read-only view isolation,
explicit start, terminal stop from
every phase, preparation notification, 200 start/stop races, exact process
ownership, Activity replacement, stale retirement, 100 competing claims and
generation exhaustion. In the own API36 software AVD, the generation probe
observed 2,704.485 ms of prepared state without a frame, then used actual
`Activity.recreate()`. The old owner was revoked, new open was refused before
its actual close/join, and the new Activity could prepare/start only after
retirement. Late old Activity calls and a second old join did not affect the
new owner. Five UI operations were rejected. Both devices/readers/event threads
closed, with exactly one retirement each. This uses the production Java owner
in a separate test Activity; it is not a native product-take recreation test.

At the previous Java-copy checkpoint, both six-case suites passed, before and after moving test JSON/hex formatting
after close/join. Both actual Home attempts failed first with mailbox OVERRUN
(2), including the attempt with deferred reporting. The second result observed
the real Activity pause, but overflow had already won the stop race. Device,
reader and thread cleanup still passed; these are not successful Home/throughput
acceptances. Keep both original results/sentinels. Preparation/generation work
does not solve the existing realtime budget problem. The two short eight-frame
normal samples had copy ranges 41.47–230.66 ms and 64.24–424.00 ms; they do not
establish sustained 30fps or a causal performance improvement. No queue growth,
frame overwrite/drop or reduced quality was introduced to hide overload.

Checkpoint: `work/task155-android-camera-ready-verification.json`. The test-only
update changed only `CameraSourceProbe.class`; 17 production/generation class
files were byte-identical. Seven original JSON/sentinel files were copied and
compared before removing the owned test package. No raw frames were saved.
Native camera selection remains disabled until source/clock/encoder integration
and the outstanding timing/failure acceptance are complete.

The production copy now uses `liblocaltake_camera_copy.so`, built for ARM64/API26
with the existing NDK, `-O2`, warnings as errors, hidden exports and 16-KiB ELF/APK
alignment. Only `JNI_OnLoad` is exported; it explicitly registers the ordinary
JNI method. There are no Java array pins, retained pointers/references, native
allocations, threads or device/codec operations in this helper. Java and C both
validate dimensions, strides, direct-buffer ranges and exact output length
before copying. C additionally refuses output aliasing any input plane before
the first write; U/V input planes may alias each other. The image remains open
until the synchronous call returns. Missing native code produces explicit
NATIVE(9) failure before a device is opened, with no Java fallback.
[JNI registration and exceptions](https://developer.android.com/ndk/guides/jni-tips),
[NDK target selection](https://developer.android.com/ndk/guides/other_build_systems),
[16-KiB alignment](https://developer.android.com/guide/practices/page-sizes).

The Java bulk-row implementation remains a reference oracle, including its two
small row arrays. It is not the production capture path. Each published packet
still includes measured copy duration; original timestamps are unchanged and
no Rust clock correlation is implied.

At the native-copy checkpoint, 29 Java groups and the exact ARM64 JNI helper
passed: 65 independent-pattern/Java/native layout comparisons (including the
maximum 12,441,600-byte frame), 20 direct JNI rejections, five Java rejections,
output-alias rejection and untouched canaries/positions. Product and probe
helper bytes match. The missing-library fixture has 21 byte-identical Java
class files and confirms NATIVE(9), no device opening, reader/thread join and
one retirement. The normal six-case suite and actual Activity recreation passed;
the latter remained prepared without frames for 2,703.954 ms before recreation.

The Home attempt failed with OVERRUN(2) before its first consumed frame or ready
sentinel, so the host did not issue Home. The requested 120-frame cadence case
also failed with OVERRUN after two frames (copy durations 47.3683 and 107.0494 ms).
Every opened device, reader and event thread still closed/joined and retired
once. A separate synthetic-buffer microbenchmark is not sustained capture or
causal performance evidence. The emulator also displayed a SystemUI ANR.
Neither throughput nor lifecycle acceptance is complete; capture stays disabled.
Six original result files, including both failed cases, were copied and compared
before removing the owned test package. No raw pixels were stored. Current
report: `work/task155-android-camera-native-verification.json`.

The following budget investigation leaves every production source and the
installed product APK unchanged. Only the test Activity adds optional sampling
and bounded consumer timings. Its 20 other Java class files and ARM64 helper
remain byte-identical. Three 1280x720/requested-30fps runs in one own API36
software boot produced: untraced overrun after four frames; sampled overrun after
one; then 120 consecutive frames without source error, sequence gap or timestamp
regression. All devices/readers/event threads closed/joined and retired once.
The last run spans about 4.186 sensor seconds and still contains a 43.476-ms
copy outlier. This is the first complete short cadence case, not reliable
throughput or a causal code improvement: neither capture code nor quality changed.

The 29,369-byte ART sampling trace has 521 records and explicit dual clocks.
Its CPU counters are monotonic, but three wall-clock regressions and 249 records
outside the reported trace duration make wall-time analysis invalid. The reader
refuses normal analysis. Explicit partial inspection keeps those raw anomalies,
returns no wall-duration estimates and reports 1.589 ms of sampled CPU residence
for one observed nativePack interval. Missing samples/open stack entries and
sampling overhead prevent exact per-call cost or scheduling-cause attribution.
The measured consumer's one returned frame waited 254.605 ms wall/0.373 ms CPU
and used/released in 0.170 ms wall/0.046 ms CPU. These observations do not resolve
the failure or qualify sensor/Rust clocks; signed sensor ages also remain negative.

Eleven parser tests cover bounded file reads, clock rejection/partial inspection, recursion/unwind,
open entries, ART method zero, stale PID, overflow, malformed/truncated records
and nested CPU accounting. No Rust/old Java-contract tests or product build were
rerun. Three original JSONs and the bounded trace were copied/byte-compared
before removing the owned test package; no pixels saved. Current investigation:
`work/task155-android-camera-budget-verification.json`. Continue direct bounded
phase CPU/wall observations if timing work is needed; do not change admission,
queue limits or quality based on the invalid sampling wall clock. The Rust/JNI,
AndroidApp lifetime, room-clock and encoder work remains required.
The global crash buffer grew from zero to 1,571 bytes: the emulator's
`com.android.phone` SatelliteController threw a NullPointerException before the
first capture request. All three own probe PID logs remain free of fatal/JNI
errors. This is another environment limit; no clean-emulator claim is made.

The next implementation checkpoint adds the worker-only Rust/JNI ownership
adapter in `apps/native/src/video_source/android.rs`. It retains the exact
CameraCapture GlobalRef, original Control and AndroidApp through actual join.
Positive, non-reused wake/Activity/capture tokens fence its single process slot.
Preparation, explicit start, frame availability and stop use source-condition
notifications. A missing frame has a finite failure deadline; prepared idle has
no polling timer. IDs are decoded from their bounded canonical inventory form.

Direct read-only NV12 is borrowed only inside a Rust closure. Every acquired
packet is released by exact Java object identity on success, error and unwind,
including when reading metadata raises a JNI exception. Local-reference frames
are bounded; pending exceptions are cleared before cleanup calls. False joins
retain the worker, owner and Activity for a late actual join; no replacement
owner or detached cleanup is created. Stop checks bracket processing/start.

Seven Java contract classes (30 groups) and 187 Rust client tests pass, with one
existing ignored Rust test. The opt-in `android-camera-jni-probe` fixture uses
the actual NativeActivity/AndroidApp and production camera classes. Six distinct
fault/stop cases pass in each of two implementation iterations: consumer error,
caught consumer panic, missing JNI field during a confirmed packet lease,
delayed join with replacement refusal, prepared stop and Home before start.
All fourteen devices/readers/event threads/source threads join, and all fourteen
NativeActivities confirm destruction. The ordinary four-frame case fails with
OVERRUN after one and then three frames; this remains negative throughput
evidence. The second iteration binds Control internally and strengthens the
JNI lease guard. These runs do not qualify active-recording Home/recreation.

Both opt-in and normal ARM64 builds pass signature, complete ZIP CRC, ELF and
16-KiB alignment checks. Sixteen shared production Java classes are identical;
the normal build excludes the probe entry and fault strings. Only module
declaration ordering was formatted after those builds (exact reverse hash
checked). Normal product builds were not installed. Forty-two original JSON
receipts were copied and compared before removing the two owned test installs;
no raw media was stored. Existing product data, permissions and installed APK
remain unchanged. Camera service shows fourteen owned connect/disconnect pairs,
no active client; both current crash buffers are empty. The two deliberately
caught consumer panics remain in their PID logs. SDK/ADB stop is confirmed.

Current report: `work/task155-android-camera-jni-verification.json`; fixture
instructions: `tests/android-camera-jni/README.md`. Capture stays disabled.
Next correlate raw REALTIME sensor nanoseconds to the Rust room Instant using
bounded paired observations, reject age/regression/gaps/unknown timebases, then
implement Android encoding and the complete source/live/preview/original stop
path. No stable frame rate, physical-device, thermal or full-ticket acceptance
is claimed by this ownership checkpoint.

The next clock checkpoint adds `android_camera_clock.rs`. It maps raw REALTIME
sensor nanoseconds to the original room Instant using a fixed bracketed native
CLOCK_BOOTTIME anchor. The exact Rust 1.99.1 Android implementation uses
CLOCK_MONOTONIC; Android elapsedRealtimeNanos includes deep sleep. Therefore
subsequent paired readings must retain a common offset interval. An incompatible
interval, clock regression or suspend discontinuity is terminal; the mapping
never rebases onto callback arrival or clamps signed ages.

The mapping binds the exact Activity/capture tokens, room origin and rational
frame rate. It retains integer nanoseconds through validation, bounds the whole
possible projected interval, and includes microsecond quantization in its
reported uncertainty. Admission budgets are 5 ms for a paired-read bracket,
5 ms future, 1 s age and 2.5 exact nominal frame periods for sensor gaps.
Unknown source, bad timespec/OS read, foreign key, sequence regression, duplicate
microsecond, out-of-range timestamp and incompatible observations fail closed.
`next_timed_frame` applies this policy inside the production packet-release
guard, so an invalid timestamp cannot escape with a borrowed image still held.

Eleven portable policy tests cover these boundaries and fixed-anchor behavior;
198 native client tests pass, one existing test remains ignored. An initial
Windows Instant fixture using unrepresentable one-nanosecond offsets was corrected to use a
representable microsecond boundary, without changing policy. The first feature
build caught a diagnostic JSON format typo; the corrected feature and normal
builds both pass. All code was formatted before these successful Android builds.

The current CPU-readable YUV ImageReader uses the default sensor timestamp base.
Do not reuse this mapping for a VIDEO_ENCODE-usage or display target without
checking its output timebase. References:
[Android timestamp defaults](https://developer.android.com/reference/android/hardware/camera2/params/OutputConfiguration#TIMESTAMP_BASE_DEFAULT),
[Android elapsed realtime](https://developer.android.com/reference/android/os/SystemClock#elapsedRealtimeNanos()),
[AOSP elapsedRealtimeNano implementation](https://android.googlesource.com/platform/system/core/%2B/refs/heads/main/libutils/SystemClock.cpp),
[pinned Rust Instant implementation](https://github.com/rust-lang/rust/blob/58cf8f9c35b355199727627d07ae34a4e2846d67/library/std/src/sys/time/unix.rs).
The AOSP link describes source semantics, not proof of an exact emulator binary;
the opt-in paired Java/native clock probe checks the running environment.

Three distinct requests on the owned API36 software AVD retain the actual
outcomes. The Java/native comparison stops at its first Java bracket of
5,395,900 ns, correctly rejecting the observation budget; 16 pairs were planned,
not completed. The real-frame case admits one frame and then fails OVERRUN(2).
Its room time is independently recomputed as 3,699,706 us, signed sensor age
741,679,040 ns and quantized mapping bound 27,160 ns. This bound describes the
clock bracket only, not sensor accuracy. The explicitly injected BOOTTIME +
50-ms case passes its expected age rejection and exact-packet release check.
No capture clock limit, quality setting or queue capacity was relaxed.

All three devices/readers/Java event threads/Rust source threads actually join,
and all three NativeActivities confirm destruction. Nine ready/result/destroyed
original JSONs are copied and byte-compared before removing the owned fixture;
no pixels or media digests are saved. The normal product build is not installed.
The product's prior APK, media and denied camera/microphone rights remain the
preservation baseline. No successful full Java/native correlation, reliable
frame rate, physical timing, active Home/recreation or thermal acceptance is
claimed. Current report: `work/task155-android-camera-clock-verification.json`.
Continue with Android H.264 and the complete source/live/preview/original/stop
path, retaining these clock and ownership admission rules and negative findings.
`CAPTURE_SUPPORTED` remains false.

2026-11-07: actual Activity recreation is now exercised through the permission-free
synthetic Java endpoint and production Rust Source/Factory/Control/Clock/Timeline.
This is separate from the earlier actual-Camera2 clock findings above. The fixture
uses production CameraOwnership/CameraMailbox, real MediaCodec and its file owner;
it does not open an Android camera or qualify the real LocalTakeActivity UI.

Four requests/eight generations pass Prepared, running-original, confirmed-stop
and live recreation. Bundle generation2 starts after old Java/native/outer-worker
closure in the same process. Lifecycle7 ends Prepared with zero media; running
observes four Source images but preserves only three confirmed100000us durations
as a Partial original. The pending fourth image gets no invented nominal tail.
Independent MediaExtractor/decoder verifies the three samples/144YUV checks.
Orderly Source close before confirmed Stop preserves all four images/400000us as
Saved. Each replacement original generation independently saves and decodes four
images. Both live generations admit real encoded IDRs and retire/join normally;
preview observers retire and old taps cannot paint their closed destinations.

Generation2 Prepared also checks the actual Rust callback registry via the
registered Java native method: four stale/mixed tuples cause no wake generation
change; the valid current tuple increments exactly once. Old callback slots are
retired after actual owner join. Java receipts retain activity/capture/wake tokens,
source-owner thread, exactly one join/retirement and balanced packet releases.
The prepared case has no StartedTake, so it does not execute a late-Start call.

All15 prior Source modes and both shared-decoder encoder consumers pass, along
with three decoder byte-test groups. Total21freshUUIDs/25Activity+outer-worker
generations/23Source joins;13MP4s decode51frames/2448YUV samples, directnormal
adds4frames/192samples. All274privatefiles/279122bytes copied/byte-compared before
uninstall. Three APK signing/CRC/ELF/exports/dependencies/16KiB pass. Normal client
never installed; its Rust/C/31Java/DEX/manifest/resources are exact to the prior
build. Public gate and production admission/quality/geometry/lease policy unchanged.

Before/after product originals/settings checks pass first try. Crash buffers
already contained8902bytes of system-process-death messages before fixture install;
final buffer is byte-identical, no fixture package/PID appears, root cause unknown.
The empty-buffer checker assumption was corrected with original script/log retained.
Initial bounded-count compile error and628inputs remain preserved. SDK/exactownADB
stopped normally, SDK processes/ports empty; separate host Cargo/rustc observed and
untouched, no global idle claim. No physical/performance/thermal/renderedSlint or
actual Camera2 acceptance. Report: `work/task155-source-recreate-verification.json`.
Next combine original, optional live and preview on one synthetic Source through
consent changes and recreation; actual camera clocks/sensors/geometry/media remain
open. Overall Todo and CAPTURE_SUPPORTED=false.

Turn145 now tests simultaneous original, optional live and preview on one
synthetic Source through consent changes and actual Activity.recreate. Both
generations match an original-only control in every encoded segment byte and
relative Source time: interrupted39/3900000us Partial (20+19), replacement
40/4000000us Saved (20+20). Preview-off keeps live active, live-off keeps preview
active, and each generation accepts a second actual IDR after a fresh revision.
Old bound revision is rejected before forwarding the new epoch's first frame.
Exact codec-owner receipts include prime/reopen/reset and output lease equality.
The wrapper uses MediaRecorder's Views; its state machine/UI/network peers and
actual Camera2 are not exercised. The existing2s segment boundary is respected.

Six recreation requests/twelve generations pass,14/15 legacy Source cases and
both encoder consumers pass. One original pre-start Timestamp failure remains
unexplained; new Source-only anchor diagnostics do not retrospectively explain
it. The separate legacy live failure logs13 conversions then rejects Observation
at sequence14 with5343600ns bracket over5ms. Its fixture waits for live status
after SourceEnded and eventually reports Timeout. Both codecs close with exact
output releases. No retry of either original UUID, Clock relaxation, hidden
quality/FPS/geometry/lease/queue/segment change or public capture enablement.

Total24 UUIDs/22pass/twofail,30 outer-worker/Activity completions,28 Source joins
including the dropped error path and64 actual Source codec-close receipts.
21 MP4s decode209frames/10032YUV samples; directnormal4/192 extra.269 positive
receipt Source observations are separate from13 failed-case conversion logs.
All366privatefiles/2102088bytes copied/byte-compared before removal, then rehashed.
Product/settings preservation succeeds at all three checkpoints. This run has
a pre-fixture Bluetooth abort in a177byte crash buffer, exactly unchanged after
tests; no fixture PID/new entry, cause unknown. SDK/ownADB normally stopped.
Normal C/31Java/DEX/manifest/resources exact; normal Rust979d6739... differs from
prior2ec3f864..., normal never installed. Eight successful package builds retain
their inputs/proofs, three final decoder byte groups pass; generic suites not
repeated. Report: `work/task155-source-combined-verification.json`.
Next validate/fix the fixture's live wait on actual SourceEnded, then test
optional-live codec failure while original and preview continue. Real camera
clocks/sensors/media/platform, physical Edge/thermal/Apple/web-storage work stays
open; overall Todo and CAPTURE_SUPPORTED=false.

Turn146 fixes the fixture's live-status wait to propagate the actual SourceEnded
error and closed-watch failures. The deterministic `live-source-error` case
injects Java mailbox9 only after the shared wait sees Running/inactive. Twelve
real Source images/leases and preview precede it; actual error9 returns in62560us,
Source close agrees, both owners join, registry/tap retire. No live codec/IDR is
claimed in this pending-wait case. Legacy receipts now include Source ownership.

The new combined live-open fault is isolated from original and RGB preview:
generation1 rejects live attempt3 before allocation, joins the failed optional
worker at image30, then receives ten more Source images. Actual recreation gives
Partial39/3.9s; the replacement independently accepts two live IDR epochs and
saves40/4s. Every original segment byte and relative Source time matches fresh
original-only control, with actual independent decoder checks. Four actual codec
closures in the failed generation, six in replacement; the rejected allocation
has no fictitious close. This is open-failure isolation, not encode/drain failure.

An initial control request has an Android initialization/start timeout before
application attachment and no app receipt/media; exact cause remains unknown.
Request/logs are retained, no UUID replay or invented owner join. A fresh control
after normal build completion passes. The normal Rust/C/31Java/DEX/manifest and
resources match the prior build, fixture strings absent. Production sources and
all clock/quality/geometry/FPS/lease/queue/segment rules remain unchanged. Public
capture stays disabled. `work/task155-live-failure-verification.json` records the
new ledger; earlier negative attempts remain separate and unexplained.


Turn147 verifies a synthetic JNI output-processing exception while a real live
MediaCodec output lease is held. Second live IDR precedes it; exact owner/ordinal
has5outputs/4releases, then a separate post-release/pre-close receipt has5/5 and
closed=false. Actual close retains5/5. Optional worker joins at Source image30,
ten more images arrive, and RGB Source time advances1000000us after join. G1
later lifecycle interruption preserves39/3.9s Partial; healthy G2 saves40/4s.
New fault/open-error/healthy-live cases pass. Current original-controlG1 passes,
G2 failsInput before Java capture is recorded, with early pause/destroy and two
codec closes. Cause unknown; no UUID replay. CurrentG1/prior decodedG2 control
segment bytes/relative times match; historical reference is rehashed, not a new
decode run. This is output-processing failure, not internal codec/EOS failure.

Four requests:3pass/1fail,7positive generations,8outer/Activity completions,
7confirmed Source joins,30codec closes,253positive Source observations.10MP4s
decode197frames/9456YUV;128privatefiles2268822bytes copied/byte-compared before
two uninstalls within2MiB each, rehashed. Three source-feature-only Rust hook
blocks disappear normally; complete previous encoder source restored by removal.
Normal Rust SHAfd6e3e67... differs, cause not established; C/31Java/DEX/manifest/
resources exact. Normal never installed, fixture absent; all629 compiled inputs
reconstruct. Three builds include retained static preview-check preflight.
Product/settings preserved at3checkpoints, fresh crash buffers all empty, own
SDK/ADB normally stopped. Report work/task155-live-encode-failure-verification.json.
Actual controller/UI/Camera2/media/platform/physical work remains, capture false.


Turn148 adds preparation diagnostics only in SourceProbe.java and recreate.rs:
at most12 stage records and24 lifecycle/codec/open records per Activity, bounded
in memory, persisted in final atomic receipts (16384character limit). Each stage
includes the actual original Status, Source watch payload, exact Activity context
comparison, BOOTTIME/thread and current valid/resumed/allowed generation snapshot.
Missed/overflow/end flags are explicit. There is no per-frame trace or extra
Source Clock bracket sample, no production edit or policy/threshold relaxation.
Readiness snapshots are evidence, not a new gate or an atomic cross-thread view.
Diagnostic work can alter scheduling; it cannot retroactively explain old runs.

Two expected faults after real Activity.recreate validate distinct boundaries.
Original-prepare fault UUID596ea613-0595-4cf4-a124-9fd2290a7560, G2: second original open denied before
allocation, after actual warmup codec close on owner76; exact
Failed/Encoder(Platform("Android-Encoder-JNI",-1)), zero frames/segments, actual
file-worker join, no Source created. One real codec close, no fabricated second.
Source-open fault UUID50a8cddc-f198-4d65-9052-6eaad39e163e, G2: original is actually Prepared, Java
endpoint throws before capture allocation on Source owner87.
The prepared helper still returns Input, but stage watch retains
Ended(Err(Platform("Android-Kamera-JNI",-1))). Source.close actually joins this
Rust owner with the same error; original worker joins with Interrupted/zero media.
Java capture/stats/ownership remain absent. No Java lease/registry-retirement
proof is invented for an unbound capture0.

New instrumented control UUID9373832e-9a91-43b7-a9be-634592e6c0bf passes both generations:40 Source
observations each, G1 actual Lifecycle7 =>39 durations/3.9s Partial(20+19), G2
orderly tail =>40/4s Saved(20+20). Its segment bytes and relative Source times
match the retained independently decoded prior control. All six current MP4s
are independently decoded:85 frames/4080 YUV samples. Historical reference is
not counted as a new decoder run. This successful changed control does not
assign a stage or cause to old UUID9b7968f3-b513-46d7-9ae7-9ecdf674f7de/PID2555;
that Input/resources-manager observation and other old failures remain unchanged,
unexplained, separate and unreplayed.

Three requests pass, six outer workers/NativeActivities join, five real Rust
Sources join (four Java capture owners plus one failed Java-open Rust owner),
11actual codec closures with exact output-release equality,88 Source observations.
One replacement capture callback test rejects four stale tuples and accepts one
valid wake. All97 private files/988683bytes copied and byte-compared
before the single own uninstall; entire inventory fits2MiB. Product/671archives/
18rooms/59private export-journal files/3public ZIPs/settings remain intact at both
full SHA checkpoints, product never starts/updates. Fresh crash baseline has
6858bytes (Bluetooth abort before fixture install), final8399bytes.
The exact baseline prefix remains plus1541bytes for a com.android.phone
SatelliteController NullPointerException/PID6029 at11-07 19:43:59.593. No Fixture PID
appears, but cause or relation to tests is not established. Buffers are not equal;
initial checker/equality-failure log and raw delta retained, no device replay.

An initial package checker wrongly required complete mode literals in optimized
Rust; its script/log remain. Corrected proof checks JNI endpoints in Source Rust,
mode constants in fixture Java, normal Java/DEX identity/fixture absence, and
actual Rust dispatch at runtime. No source/build change or device replay for it.
Three successful ARM64 builds retain preliminary Source, final Source and normal
client. Static preflight catches observe-after-ended race before device requests;
expected open failure skips observer, normal observe result is traced before
propagation. One final629-input snapshot precedes both final builds; reconstruct
all exact inputs via immutable maps and small overlays. Three tracked docs change
after compilation, verification journal is separately pinned. Production sources
all unchanged. Normal Rust51329352bytes/SHAfd6e3e671c6582043a906b2a6ea60ec9f7f84673e8d894e062dd5ef3b4efe7da,
exact to prior=true; independently compared, not presumed.
Normal C/31Java/DEX/manifest/resources exact; fixture strings/classes absent,
normal never installed. Source13sharedJava and DecoderCheck exact, unchanged
Encoder consumer and generic suites not rerun. Own emulator/exactADB stop normally;
no foreign process stopped or global idle claim, cache deletion/move/compaction,
attachments/uploads/commits/deployments. Report work/task155-source-stage-verification.json.

Public CAPTURE_SUPPORTED=false. Actual MediaRecorder controller, rendered Slint,
Camera2/physical/sensor/clock/media, network, Apple/platform/Edge load/thermal and
web-storage acceptance remain open. Overall Todo. Next exercise actual
Recorder::spawn -> media_recorder::run/run_with_sources using the existing
Spec::Video synthetic factories, then actual controller Prepare/Start/Stop/failure
and Activity recovery. Existing manual worker/Views graph does not qualify it.
Avoid more synthetic fault variants without a specific remaining coverage gap.


2026-11-07 / TASK-0155 turn149: actual Android MediaRecorder controller.

New controller.rs fixture runs actual native-core room actor/Recorder::spawn and
media_recorder::run -> run_with_sources -> media_take, with real original/live/
preview/codec/file owners. The room actor loads a fresh synthetic saved room and
acquires real profile/identity/archive leases before Recorder creation. Direct
fixture Io commands and a fixture clock are injected; the original core inbox
stays held/alive and actual wrapper shutdown/update channels stay in use. There
is no successful signaling connection (no INTERNET permission), wire-admission,
peer or rendered UI acceptance. Each Activity uses a fresh synthetic room/profile;
this is replacement-Activity operation, not same-room persisted resume proof.
Idle-only Source factories are intentionally absent and not qualified here.

A single android-video-source-probe-only observe() hook wraps the actual
controller Views in the existing bounded64-frame Tap. It observes after Views
returns, so Java buffer release alone cannot substitute for admitted image40.
No per-frame global lock/file I/O or extra Source Clock bracket sample. Without
the fixture observation guard old fixtures receive the same observer unchanged.
Normal builds exclude the hook. Removing its two cfg/let lines reconstructs the
entire previous Source text. Optional serde_json is enabled only by SourceProbe;
removing that feature/dependency edit reconstructs prior Cargo.toml. Lock unchanged.
No clock/quality/FPS/geometry/lease/queue/segment algorithm or public gate change.

recreate-controller-original and recreate-controller-live each pass both actual
Activity generations. Prepare/Start reach actual Prepared/Recording; live case
witnesses a real accepted live IDR plus RGB preview. G1 after40 observations:
actual Activity.recreate -> Source Lifecycle7 -> controller Recording with
sourceReady=false and explicit failure reason. Real room Disconnect shuts down
the actual Recorder wrapper; controller joins producers/writers/live and reaches
Finished/Partial39durations3.9s, segments20+19. G2 commanded Stop reaches healthy
Finished/Saved40durations4s, segments20+20. Recreated callback tests reject four
stale tuples and accept one valid wake. Retained Views/taps cannot revive preview
or live. Six sources/Java capture owners and16actual codec closures verified.

Real profile/identity locks block before capture; after actual room actor join
they reopen, saved room bytes stay exact, archive reopens with unchanged hashes.
Static preflight corrected an ownership-proof ambiguity before device requests:
drop driver's own archive Arc before Busy check. The actual selected archive is
still held by actor until shutdown. Retain preliminary Source/normal builds and
initial630snapshot; final Source differs only in normally uncompiled controller.rs.

Third request is fresh existing original control with no-op observer hook.
All three requests/six Activity generations pass. Four actual recorder wrappers/
room actors join;240 Source observations. Original segment bytes and relative
times in both controller variants match fresh original-only control in both
generations. Twelve current MP4s independently decoded:237frames/11376YUV samples.
No decoder/Encoder consumer rebuild or generic suites repeated; shared checker
class remains byte-exact. All140 private files/2764954bytes copied and byte-compared
before own uninstall. Two local bounded batches: 101files/2066805B, 39files/698149B;
each<=2MiB, total<=4MiB, per-file<=262144B. This is local synthetic evidence,
not attachments/uploads; no device UUID repeated or original discarded for budget.

First preinstall preservation pass stops at empty/error canonical ZIP read.
Full metadata/stat/SHA/canonical inspection then confirms all three public ZIPs;
complete baseline is rerun successfully before installation, original failure
and inspection kept, cause unknown (no guessed mount/boot cause). Product and
18rooms/671archives/59private export-journal files/3ZIPs/settings preserved at
successful full baseline and final checks; product never starts/updates. Fresh
crash buffers are both actually0bytes, no inherited Bluetooth/phone finding.
Own emulator/exactADB stop normally, SDK processes/ports empty; other compiler
processes are observed and untouched, no global host-idle claim.

Three successful ARM64 builds (host x86 software translation, not physical ARM)
retain signed/CRC/ELF/export/dependency/16KiB proofs and630input reconstruction.
Normal C/31Java/DEX/manifest/resources match previous; normal never installed,
fixture endpoints/classes absent. Normal Rust51329352bytes/SHA5ac27946348b532996d25f0ba45c8d7a06590404ed02cb9e8a8a65bbd81b0eb8
differs from prior fd6e3e67..., cause not assigned. Source13sharedJava/DecoderCheck
exact. Three tracked docs change after final snapshot, journal separately pinned.
Report work/task155-media-controller-verification.json. No cache deletion/move/
compaction, foreign process stop, attachments/uploads/commits/deployments.

Overall Todo, public CAPTURE_SUPPORTED=false. Same-room persisted recorder resume,
actual core signaling admission, idle/original consent handoff, rendered Slint,
Camera2/raw geometry/sensor/clock/media, peer/mixed sessions, physical Edge/thermal,
Apple/platform and remaining web-storage acceptance stay separate and open.
Next reuse G1's persisted synthetic room/profile/archive in replacement Activity,
verify discovery and exact retention of Partial bytes/identity before a new take;
do not treat current fresh per-Activity scopes as that proof. Avoid additional
fault variants without a concrete gap. All older unexplained failures remain
unreplayed and unassigned; current success does not explain them retroactively.


2026-11-07 / TASK-0155 turn150: persisted synthetic room after Activity.recreate.
Only controller.rs/recreate.rs changed: validated request UUID keys private profile
and archive, G2 requires successful G1 result/actual owner joins/native Activity
destruction, then Store.list/load exactly one SavedRoom/unchanged credentials.
G2 sends no Command::Archive: the actual new room actor restores persisted choice
and discovers Partial before Prepare. Archive.scan checks media/receipts; bounded
SHA inventory checks every old recording file before Resume/before new Take/after
Take/after actor join. JNI MessageDigest only outside capture, max32files/64nodes/
1MiB/262144Bperfile/no symlinks. No new Java/dependency or production change.
16KiBresult/12stage/24lifecycle limits and all Source Clock rules unchanged.

Three requests, two pass and one fails. Original-only UUIDbba2b540-a912-4c8f-b00c-f9b2806cf7dc/PID4163 reaches Recording but rejects Observation1 before
any observer frame: sensor252583370850ns/boot252612123700ns/bracket12106300ns,
above5000000ns. One Java image acquired+released; Source watch Ended Timestamp.
Actual room actor join/outer worker join/Activity destruction and2codec closes
observed, but no serialized FinishedSnapshot/exact Rust Source join result. No G2,
recreation or media for this request. Cause unknown; no unchanged replay or Clock
relaxation. Resources log messages are not a cause. Failed UUID/artifacts retained.

Separate original/live/preview UUID820e9b9c-0dad-47e8-a15d-da689887808b passes both generations; fresh
original control passes too. G2 restores same room/participant/profile/archive,
keeps all13old files/442838bytes exactly (including
metadata/MP4), and creates a distinct Saved recording. Exactly one room and two
archive entries: old Partial/new SourcesSaved. Room/choice hashes remain exact.
Media equals fresh control: G1Partial39/3.9s20+19; G2Saved40/4s20+20. Two successful
G2 callback tests reject4stale tuples and admit1current wake. Total5Activities/
outer workers,3actual Recorder-wrapper/room-actor joins,4explicit Rust Source joins
plus1failedSourceowner whose exactjoinresult is notserialized;5Java owners closed,
14codec closes,160Source observations.8current MP4s independently decoded:
158frames/7584YUV samples. Historical results are not new decode runs.

One optimized ARM64 Source build; normal compiled code inputs unchanged, existing
normal package reused/checked, not rebuilt or installed. Shared13Java/DecoderCheck
exact.630compiled inputs reconstructed before tests;3docs afterbuild/journal
separately pinned. All101private files/1860178bytes
copied and byte-compared before one own uninstall, within one2MiB local batch.
Product APK/18rooms/671archive files/59private exports-journals/3publicZIPs/settings
fully preserved; product never started/updated. Crash buffers independently read:
baseline0B/final4848B,
byteIdentical=false. Own SDK/ADB normally stopped;
no cache cleanup, foreign stops, attachments/uploads, commits or deployments.

This success covers same-process Activity recreation plus a new actual room actor,
not OS-process death, private core command/signaling admission, peers or Slint UI.
Fixture clock/direct bounded Io and actual wrapper shutdown/updates remain. Public
CAPTURE_SUPPORTED=false. PhysicalCamera2/clock/media, idle/consent, Apple/platform,
physicalEdge/thermal and remaining parity acceptance stay open. Older negatives
remain separate/unexplained/unreplayed. Next independently test explicit OS-process
restart with distinct PID/reset static registries and same durable room/archive;
retain original-only timing negative, do not blindly repeat it. OverallTodo.
Evidence: work/task155-room-resume-{verification,check,final-rehash,next-work}.json.

Current crash detail (separate from Source Timestamp): empty baseline, final4848B contains SIGABRT of /vendor/bin/hw/android.hardware.radio-service.ranchu, PID482/TID510; reported11-07 20:42:02.736, abort setResponseFunctions:1592 radioSimResponse is nullptr. Fixture installation receipt20:43:18.448Z. No LocalTake/fixture PID in crash buffer; cause or relationship not established. No older Bluetooth/phone incident or zero/equal-buffer claim inherited.


2026-11-07 / TASK-0155 turn151: process restart after durable Partial, with retained negatives.
New process fixture finishes Activity after40Source observations; actual lifecycle7
gives durable Partial39/3.9s20+19. Actual Source/file/controller/actor/outerworker
joins and Activity/native-ended receipts precede host's own-package force-stop.
OldPID8594 verified, pidof empty after stop, explicit resume intent same UUID;
newPID8889, no savedInstanceState, actual Activity/capture/wake reset1/1/1,
logical test phase2. Numeric tuples are process-local and can repeat: no stale
old-process rejection claim. G2 validates bounded predecessor receipts/differentPID,
loads same SavedRoom/profile/archive choice through actual Store/room actor, finds
old Partial before Prepare. All13old files/442854B stay exact at
4checkpoints and final host copy. Exactly one room/two catalog entries; distinct new
Saved take40/4s20+20, oldPartial preserved, room/choice/identity hashes unchanged.

Four requests total: two pass, two fail. Initial process-live UUID8cc45448-096c-4282-8d3d-137d29332351
G1/PID5318 ends Worker(Capacity) after25Source observations/26Java images,
before restart checkpoint. In-process controller-live G1 succeeds (6actual codec
closes including live reopen attempts), G2/PID6044 ends same Capacity
after33Source observations/34Java images. Both actual actor/outer/Activity ends and
balanced codecs retained; exact failed Rust Source join return and FinishedSnapshot
are not serialized. No root cause assigned, queue/clock rules unchanged, no replay.
Separate process-original case isolates persistence from optional live, does not fix
or explain Capacity. Fresh manual original control and isolated process-original pass.

7Activities/outer workers and Java owners end,
5actualRecorder/room actor joins,
5explicit Source join results plus2failed owners
without serialized exact return;24codec closes,258actual Source
observations/260Java images acquired/released.
10current MP4s independently decoded:197frames/9456YUV samples;
4additional failed-request MP4s retained/hashed, not independently decoded.
Successful controller media bytes/relative times equal the fresh control. Both actual
Activity recreations retained (one replacement errors); one true process termination
and distinctPID resume. Serialized stale4+valid1 callback proof is manual in-process
G2 only; no cross-process tuple claim. One prior macrorecursion compile failure fixed
with3small assignments, no global limit increase;2successful ARM64Source builds with
distinct snapshots, first3requests collected before replacing owned fixture package.
Only3fixture sources changed, no production/JavaProduction/Cargo/Clock/quality/FPS/
geometry/lease/queue/segment changes.630final inputs reconstructed from immutable
maps/overlays; normal149package reused/checked, not rebuilt/installed;13sharedJava/
DecoderCheck exact.3docs aftercompile, verificationjournal separately pinned.

All152private files/2935127B copied and secondbytecompared before
each of2own uninstalls, combined<=4MiB and bounded2MiB local batches. Product APK/
18rooms/671archive files/59private export-journals/3publicZIPs/settings preserved.
Fresh crash buffers baseline0B/final11041B,
equal=false; no inherited empty/equal-buffer assertion.
OwnSDK/exactADB normally stop; no cachedelete/move/compaction/foreignstops/globalidle
claim/attachments/uploads/commits/deployments. Scopeclock/direct boundedIo remain
fixture injected, actual wrapper shutdown/updates; no successful signaling/private
core admission/peer/UI or physicalCamera acceptance, CAPTURE_SUPPORTED=false.
Process kill is AFTER durable Partial/joins, not abrupt active-write recovery.
Prior Clock12106300ns/Input/init/prestart/softwareCamera negatives remain separate,
unexplained/unreplayed. Next diagnose exact Capacity stage/queue using bounded failure
cleanup snapshots before further lifecycle variants; no queue enlargement or Clock
relaxation. Active-process death/pending writes, idle/consent/corepeer/UI/platform/
Apple/physicalEdge/thermal/webstorage acceptance still open. OverallTodo.
Evidence work/task155-process-resume-{verification,check,final-rehash,next-work}.json.

Separate current AVD crash detail: baseline0B, final11041B.14DeadSystemException reports begin11-07 20:58:10.416 (system/WifiHandlerThread PID680 and service processes); Bluetooth PID3877/TID4159 SIGABRT logged20:59:36.658, stack.cc:144 Cannot start stack/starting Controller. First fixture install receipt21:00:34.056Z. No LocalTake/fixturePID in crash buffer. Root cause/relationship to Capacity not established, no emulator-stability or inherited-empty-buffer claim; no foreign service stopped/restarted.


2026-11-07 / TASK-0155 turn152: actual original queue Capacity evidence.
Two Source-only cfg hooks retain first rejection under existing original queue lock
(fixed scalar copy, no allocation/JNI/I/O) and Source.close result only after actual
OS-thread join. No healthy-frame diagnostics/clock samples. Full normalized Source/
worker text matches prior after removing new blocks. Fixture retains actual Recorder/
Source/camera states through error+actor join, verifies leases/identity/archive and
independently decodes committed failure segments; separate failure JSON <=16KiB.

Controlled original-output stall UUIDd024f310-34c2-446e-a54d-71c6c228ca54/PID7713 now proves
queue12frames/16588800B plus incoming1382400B >16777216B;
descriptors16 not full, duration100000us. One rejection, actual
Source join Err(Worker(Capacity)), actual Finished/sourceReadyfalse/Partial15frames/
1.5s/oneMP4, no uncommitted files, profile/identity released, archive reopened.
Original codec ordinal2/owner58 holds4120B output with3outputs/2releases/closedfalse;
after queue failure driver signals gate, actual post-release3/3/closedfalse precedes
actual close17/17. No forced final duration or queue/Clock/quality/FPS policy change.

First intended stall missed: existing output hook was live-only, so first three
requests are retained as successful controls, not fault evidence. Corrected Source-
only original-output opt-in queried once per original codec; only controlled mode
enables per-output callback. Healthy originals add no per-output JNI. Default codec
whole text matches initial after reverting these cfg-only edits. Corrected request
uses new UUID/build, not unchanged replay. Total4requests:3rawsuccess controls and
1expected deliberate failure; all diagnostic checks pass.7Activities/outerworkers/
Source+Java owners joined,5actualRecorder/roomActor joins,18codecs,256Sourceobs/
257Javaimages,13currentMP4 decoded252frames/12096YUV. Positive media bytes/relative
times equal fresh manual control; actual capacity cleanup is now serialized.

Three successful ARM64 builds: initialSource/default/finalSource; no buildfailure.
Default built with initial631snapshot, not installed; final differences onlySource-
cfg encoder opt-in/fixtureJava, full reversion proof. Shared13Java/DecoderCheck and
C/normal31Java/DEX/resources exact. Default Rust51329352B SHAff4d677294acfcff854726382b8aebe5805807f460defe2266eb1004c67caf8c
differs from149 with equal size; cause unknown/no binaryidentity claim.631final
inputs reconstructed via10initialcopies+2finalcopies;3docs aftercompile/journalpinned.
All153privatefiles2934713B copied/secondbytecompared before2ownuninstalls within
4MiB aggregate/2MiB localbatches. Inherited38file minimum stopped G1-only collector
before copying; retained failure and changed minimum17 with7explicit required
receipts, no data discarded/new install/request replay. Initial preinstall ZIP
checks failed (empty canonical query, Transport endpoint not connected/Permission
denied); retained inspection ofall3, then FULLbaseline and finalstat/SHA checks pass.
Product APK/18rooms/671archive files/59private export-journals/3publicZIPs/settings
preserved. Actual crash baseline/final both324B/samehash: two Bluetooth SIGABRT
lines PID1145/TID1375 at21:23:28.077 andPID1694/TID1953 at21:25:27.257, before tests.
No fixturePID/cause attribution or inherited old crash finding. OwnSDK/exactADB
normally stopped, no cachedelete/move/compaction/foreignstops/globalidleclaim/
attachments/uploads/commits/deployments. Observed free-space increase not owncleanup.

Controlled stall proves failure boundary/cleanup, NOT cause of prior spontaneous
Capacity in151 or throughput on physical hardware. Next bounded consumer-phase/
latency evidence around original Encoder.push and encoded sink to identify actual
stall in a changed diagnostic, before limits/lifecycle variants. Older Clock/Input/
init/prestart negatives remain separate/unexplained/unreplayed. FixtureIo+clock,
no successful signaling/privatecoreadmission/RTC/UI; publiccapturefalse, physical
Camera2/clock/media/Edge/thermal/Apple/parity stillopen. OverallTodo.
Evidence work/task155-capacity-evidence-{verification,check,final-rehash,next-work}.json.


2026-11-07 / TASK-0155 turn153: bounded original-consumer evidence.
Source-fixture-only owner counters bracket actual original Encoder.push, encoded
queue sink and Encoder.finish. Fixed scalar state/four owner slots, no per-picture
allocation/JNI/file IO here. Only two new *-consumer modes enable consumer timing/
locks; disabled modes return before both. Existing first Capacity error copies
current owner under the evidence lock with an error-only monotonic timestamp,
outside the Source Clock bracket. Remove ten new cfg hooks to reproduce complete
previous worker text. Default compiled code and all queue/Clock/quality/FPS/lease/
segment policies remain unchanged. Sink scope records return/unwind; owner-scope
end remains separate from independently confirmed actual Source/Recorder joins.

Controlled request 5b23d5a6-404d-4492-8018-1bec485ade63/PID3599: first rejection
12rawframes/16588800B plus1382400B >16777216B.
Consumer is encoder-push with one outstanding call, encoded sink inactive.
In-flight elapsed824.306ms; eventual max push
1215.691ms, max encoded-queue push
26.605ms. Rejected/current frame span exactly
(12queued+1inflight)*100000us. Java actual original ordinal2 output hold/release/
close independently confirmed. All16accepted pushes/packet enqueues and one
finish complete; actual Source join Err(Worker(Capacity)), Finished/sourceReadyfalse/
Partial, no uncommitted file, actual room actor join and lease release/archiveopen,
independent decode. This locates THIS deliberate hold inside Encoder.push before
sink, not a cause of old151 spontaneous Capacity or a physical throughput finding.

Live diagnostic FAILED in G1; G2/recreation never reached. UUID1e50cbf1-cdd5-4049-8564-b4fb42f6bc3b/PID4091:
SourceClock Observation sequence28, sensor272954740800ns/boot272974750300ns,
bracket9179900ns > unchanged5000000ns.27observed Source/28Java images,
actual Source join Err(Timestamp), actual Finished/sourceReadyfalse/Partial26frames/
2.6s in20+6, both MP4 independently decoded. No raw-queue rejection. All26original
pushes/enqueues finish without error and finish runs once; max push
921.816ms, max encoded enqueue30.328ms.
Six codecs closed with balanced outputs/releases, actual recorder/room actor join,
profile/identity released, room exact, archive reopened. No live IDR/G2 success
claim. Clock sample window is concrete rejection boundary; deeper cause unknown.
No Clock relaxation/unchanged replay, no host/optionalLive/diagnostic-overhead cause
inferred. Preplanned positive checker/finalizer retained unexecuted; current
verification explicitly keeps raw1pass/2fail and allDiagnosticContractsPassed=false,
while recorded evidence/controlled Capacity/cleanup checks pass.

Fresh manual original control passes both Activity generations (39Partial/40Saved).
Three requests:1rawsuccess,1expected controlled Capacity,1unexpected Timestamp.
4Activities/outerworkers/Javaowners,2actual recorder/room-actor joins,
4verified Source-close paths,12actual codec closures,124Source observations/
126Java images. All7MP4 decoded121frames/5808YUV checks.
90private files/1380017B copied+secondbytecompared before own fixture
uninstall;4MiB total/2MiB batch caps. Product never started/updated; old APK,18rooms/
671archives/59export-journals/3publicZIPs/settings preserved.

One successful optimized ARM64 Source build/no buildfailure;631immutable compiled
inputs reconstructed with8copies. Shared13Java/DecoderCheck/C exact. Normal152APK
reused/packagechecked, not rebuilt/installed; prior Source-only encoder reversion
proof retained. No generic suites/encoder consumer rerun. Initial full baseline
stopped BEFORE installation at empty/error publicZIP canonical query. Retained
error, subsequent readonly inspections all3ZIP metadata/stat/SHA/canonical succeed;
then FULLbaseline/final preservation pass. Cause unknown, no storage/permission
changes or prior152Transportendpoint/Permissiondenied finding inherited. Fresh
crash buffers separately compared. OwnSDK/exactADB normally stopped; no foreign
stops/cachedelete/move/compaction/attachments/uploads/commits/deployment. Overall
Todo/publiccapturefalse. Software-emulator wall times include diagnostic overhead
and are no physical throughput/CPU/thermal or earlier-cause proof.
Evidence work/task155-consumer-evidence-{verification,check,final-rehash,next-work}.json.


2026-11-07 / TASK-0155 turn154: active-abort fixture implemented, NOT accepted.
Source-only controller child fixture prepares an active32-observation checkpoint
with31completed raw pushes, a committed20-frame prefix, uncommitted writer, real
Recorder/profile/identity leases and an explicit own-process PID/UID/start-ticks
abort guard. G2 code distinguishes Missing completion, verifies old inventory and
explicit recover(0 promotions), then creates a different take in the same room.
These checkpoint/active-kill/G2 branches were NOT reached or accepted at runtime.
No active process abort or new-process resume was attempted in this turn.

Three distinct changed-build attempts failed before checkpoint, all retained:
1 UUID5eda5056-2448-49ac-add6-1f7e51f52f17/PID4135: nativeInput, actual Source join
  Err(Timeout),32observations,31frames independently decoded20+11 after actual
  cleanup. Finite producer incorrectly allowed Source's unchanged frame-gap
  timeout during prefix verification.
2 UUIDf119308b-7340-4776-bd87-4844264f6d50/PID5767: added bounded30s synthetic JNI
  poll hold after32released images; nativeTimeout because checkpoint incorrectly
  required Recorder captured3.1s while encoded-storage progress still2.6s, despite
  actual consumer31completed pushes. Source was Running before shutdown; gate
  deadline during cleanup yields actual Err(Platform("Android-Kamera-JNI",-1)).
  All31frames decoded20+11. No active abort performed.
3 UUID574ff983-6bbf-4dbb-8840-6a8b98d10cbb/PID7685: removed stale progress condition,
  retained snapshot and explicit raw/emitted counters. Fails before checkpoint at
  SourceClock Age sequence10: sensor1199368594700/boot1200380730000ns, age1012135300ns
  > unchanged1000000000ns; bracket34400ns passes5000000ns.9observed Source frames,
  Java11produced/10acquired+released, actual Source join Err(Timestamp), Finished/
  sourceReadyfalse/Partial8frames0.8s/oneMP4 independently decoded. One produced
  image was never acquired; no fabricated release. Deeper age cause not established.

Both separate manual controls pass two generations39Partial/40Saved. Total5requests
2rawpass/3rawfail,7Activities/outerworkers/Javaowners joined,3actual recorder/room
actor joins,3exact error Source joins+4verified control Source-close paths,14codecs
all closed with balanced outputs/releases.233Source observations,235Java produced/
234acquired+released.13committed MP4s independently decoded228unique frames/10944YUV
checks; additional unserialized initial prefix decode not counted. No checkpoint,
prekill copy, active kill, Missing/uncommitted reopen or G2 acceptance claimed.

Only five fixture code paths changed (one new child); production sources, queue/
Clock/Source-timeout/quality/FPS/lease/segment/public-capture rules unchanged. Three
successful ARM64Source builds, no buildfailure.632final compiled inputs reconstructed
via8initial+2Java+1checkpoint small copies. Initial/second nativeRust byte-identical;
third changes only fixture checkpoint code. Shared13Java/DecoderCheck/C exact.
Normal152APK reused/packagechecked, not rebuilt/installed. No generic suites or
encoder consumer rerun. All152privatefiles2614024B copied+secondbytecompared before
three own uninstalls, under4MiB total/2MiB batch caps. Full baseline FIRST attempt
and final preservation pass; product not started/updated,18rooms/671archivefiles/
59export-journals/3publicZIPs/settings preserved. Fresh crash buffers are recorded
separately; previous ZIP/Bluetooth/system failures not inherited as today's result.
OwnSDK/exactADB normally stopped, no foreign stops/cachedelete/move/compaction/
attachments/uploads/commits/deployment. Active-abort evidence remains open; no
unchanged SourceClock retry or tolerance relaxation. Next isolate real VideoWorker
file persistence/process death from AndroidCameraClock via explicit synthetic raw
input+real room/profile/archive owners, with source admission left unqualified.
OverallTodo, injected fixture Io/SessionClock, no successful signaling/private
admission/RTC/renderedUI, CAPTURE_SUPPORTED=false; physical/Apple/parity gaps remain.
Evidence work/task155-active-abort-{verification,check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn155: direct NV12 active process persistence verified.
Separate permission-free recreate-controller-raw-abort fixture uses actual
video_worker::Worker/Input, Recorder wrapper, Core room actor, Store/profile/
identity/archive leases and saved-room resume. Direct bounded NV12 input and
fixture Io/SessionClock are injected. CameraSource, MediaRecorder source admission,
AndroidCameraClock, preview/live/signaling/private admission/RTC/UI are NOT tested.
Production sources/policies and CAPTURE_SUPPORTED=false remain unchanged.

Three requests/three successful optimized ARM64 builds, no build failure:
1 4239ac95-f141-4bad-b42e-3870b15eccc6/PID2777 failed before checkpoint: my
  spatial marker generator mismatched the existing zero-rotation flat-color
  decoder oracle (Y expected32/actual39 at frame0,x640,y0). Changed only synthetic
  input to Y32+i*32,U96,V160; decoder and tolerance unchanged. Actual Worker and
  room actor joined, Partial31frames/3.1s in20+11 retained. These two MP4s did NOT
  receive an accepted full independent decode. No active abort/G2 in this request.
2 c4ea1634-7a80-4c93-a2b1-54aa7423b7cb/PID4696 ->5100 reached checkpoint and
  exact guarded active abort; all checkpoint files byte exact after death. G2
  opened saved Store/room/Recorder scope but failed before allocating a Worker.
  Fixture compared serde_json float-vs-integer number representations after Java
  JSONObject serialization. Expected Report now deserialized through its actual
  schema before complete report equality; exact file/identity hashes unchanged.
  Also explicit zero-codec-allocation receipt instead of spurious ownership error.
3 69089670-bd28-4e5d-8ffd-ec313cda7505/PID5589 ->5949 passes full target.31raw
  consumer pushes complete,20confirmed decoded frames/one segment, one unfinished
  writer and Missing completion.11accepted durations lack committed receipts;
  no tail invented. Host verifies APK, sole PID, UID, /proc start ticks and command,
  copies/second-byte-compares all checkpoint files, verifies no stop/shutdown/join
  receipts, force-stops only owned exact process within bounded window, proves
  PID absent and all files unchanged. G2 reopens same saved room/profile/archive,
  proves typed report equal/raw JSON unequal, recover0/empty issues, redecodes20,
  preserves all old files and uncommitted data, then creates distinct Saved40
  frame/4s take with20+20 independently decoded. Normal G2 Worker/room joins and
  identity/profile release followed by reopen pass. No G1 normal joins fabricated.

Aggregate allRecordedEvidenceChecksPassed=true, target verified=true, but
allScenarioContractsPassed=false because both changed-build failures remain.
Two active aborts/two new-process attempts; three normal Activity/outerworker/room
actor joins, two actual VideoWorker joins, six normally closed encoder receipts,
two codecs open at process deaths without close callbacks.133raw pushes consumed,
zero Source/Java camera frames. Four confirmed MP4 paths decoded80frames/3840YUV
checks;100frame observations including the repeated final prefix decode. Wrong
pattern media is separate.86privatefiles1551637B copied/secondbytecompared before
three own uninstalls; combined<4MiB and batches<=2MiB.633compiled inputs reconstructed
with7initial+1pattern+3JSON small copies; shared13Java/DecoderCheck/C exact. Normal
152APK reused, not rebuilt/installed; generic suites/encoder consumer not rerun.

Full product preservation baseline/final pass:18rooms/671archivefiles/59private
export-journals/3publicZIPs/settings and installed old APK unchanged; product not
started. Current boot Bluetooth PID1066 SIGABRT at23:16 precedes first fixture;
baseline/final crash buffers6858B byte-identical, zero additional crash bytes.
This is a fresh finding, not inherited from earlier turns; deeper cause unknown.
Own SDK/exact ADB normally stopped; no foreign stops/global hostquiet claim,
cache deletion/move/compaction, attachments/uploads/commits/deployment.

Scope is process persistence at a deliberately quiescent raw consumer with open
writer, NOT a kill specifically during write/fsync/rename, power loss, physical
Camera2/clock/media/Edge/thermal or background capture. Earlier Clock/Capacity/Input
negatives remain separate/unresolved. Next real Archive::export_recording from
preserved interrupted source: partial export/idempotence/source preservation,
source_complete=false,uncommitted_copied=false,retirement_allowed=false. Unperformed
here. OverallTodo, Apple/platform/mixed-session/web and physical evidence gaps remain.
Evidence work/task155-raw-abort-{verification,aggregate-check,final-rehash,next-work}.json.
