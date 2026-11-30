Build this opt-in, test-only NativeActivity with
`scripts/native-android-build.ps1 -SignDebug -Camera2SourceProbe`.
The normal/default build remains ARM64. For this fixture only, an x86_64
software-emulator build is available with
`scripts/native-android-build.ps1 -SignDebug -Camera2SourceProbe -DiagnosticX86_64 -OptimizeNative`.
Install the matching Rust target first, for example
`rustup target add x86_64-linux-android --toolchain 1.99.1`.
The x86 switch rejects normal-client and other-fixture builds. Its separate
`x86_64.toolchain.cmake` selects API26/static C++ without changing the normal
ARM64 adapter. Both Rust and the C helper target x86_64; dev assertions and
overflow checks remain enabled. It exercises the production Rust Camera2 Source
through Slint's AndroidApp/NativeActivity, but does not render a Slint window.
[Rust](https://doc.rust-lang.org/rustc/platform-support/android.html),
[Slint](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/android/)
and [Android NDK](https://developer.android.com/ndk/guides/abis) document this ABI
(checked 2026-11-07). Emulator results do not qualify physical ARM performance.

The opt-in fixture also records at most one `clockFailureSnapshot` per Source.
It copies fixed primitive state before acquire and the iteration timer, then
records a failed state after the original lease has been released. It reads no
additional OS clocks and serializes only after the camera owner has joined.
Anchor offsets, overlap interval, last accepted sequence/sensor/projection,
supplied key and last attempted reading remain explicit; Rust Instants are
relative to this Clock's origin. A previous accepted attempt is not reused for
a later read failure. Anchor construction failures are outside this snapshot's
scope. No admission rule, timestamp or clock anchor is changed.

Run the production Clock tests and six diagnostic tests with
`node tests/android-camera2-source/admission_host.mjs --result work/new-clock-tests.json`.
Add `--input-root work/<probe-runtime>` to replay saved device snapshots. Every
invocation creates an immutable host stage containing inputs, executable and
logs. Replay restores local state and checks the production `Clock::project`
error and complete subsequent state; it does not replay Android/JNI/camera or
the full Source. It requires the host `Instant` to represent each captured
relative reading exactly. Restoration code is compiled only under `cfg(test)`.
The snapshot JSON has a tested 4 KiB budget; the existing 16 KiB trace and
32 KiB final-result limits remain unchanged.

The host must verify the exact owned AVD/process generation, both CLI camera
arguments set to `emulated`, and host audio off. Never select a host webcam.
The Activity requires the expected ranchu/gphone fingerprint, explicit software
marker, one of camera0/1, CAMERA permission and a fresh UUID. Its exported entry
requires DUMP. It has no microphone/network permission. The normal package
contains neither its Activity nor Rust entry.

All eight CameraCapture/CameraCoordinates/mailbox/ownership/JNI classes come
from production; there is no replacement Java camera. The opt-in Rust entry
calls the production Android source directly through its existing Source owner.
Public Camera::selected remains gated. The fixture explicitly requests raw
1280x720 and a720x1280 output for quarter turns, at30fps. It does not change the
product's fixed landscape profile or substitute another stream/quality.

`metadata` reports capabilities, dimensions, FPS and timestamp source without
opening a device. `stop-prepared` closes before Start. `pause-prepared` waits for
the host's actual HOME action and requires LIFECYCLE7. `observe` targets120
normalized source deliveries with RGB preview, and `pause-running` targets four
before asking the host to pause. No original writer or live encoder is used;
this does not test MP4, recording tail/export, rendered Slint or networking.
The observer keeps at most128 timestamp samples while separately counting every
delivery and checking monotonicity beyond that cap. It retains no raw media.
Cleanup joins the source before result publication and preserves negative
results too. Copy and byte-compare all private metadata before uninstall.

The API documents [orientation](https://developer.android.com/reference/android/hardware/camera2/CameraCharacteristics#SENSOR_ORIENTATION)
relative to natural-device orientation and warns about changing logical sensors.
[REALTIME timestamps](https://developer.android.com/reference/android/hardware/camera2/CameraCharacteristics#SENSOR_INFO_TIMESTAMP_SOURCE)
share the elapsedRealtimeNanos timebase. This does not establish the application's
5ms clock policy on arbitrary devices. The fixture changes no production clock,
future/age/gap/format/quality/queue limit; public capture stays false.

Turn129,2026-11-07: both normal and probe ARM64 packages build and pass signing,
ZIP-CRC/ELF/exports/16KiB checks. Seventeen production Java classes and the
10664-byte C/JNI helper are byte-identical. Normal is not installed. Initial
seven requests yield four passing cases and three negative findings; one
additional isolated rear observation with a new UUID reproduces an overrun.
All eight outer workers/NativeActivities and six source threads complete.

Passing: metadata for both cameras; rear stop before Start; actual rear pause
while Prepared, with error7, zero frames and confirmed device/reader/thread close.
Negative: first rear observe returns Unavailable before any Java owner exists.
System logs also contain Activity pause/top-resumed timeouts; causation is not
established. Rear pause-running and isolated observe each deliver one normalized
RGB-preview frame, then fail with OVERRUN2. HOME was not sent for pause-running
because four frames were never reached. Neither120-frame nor running-pause
acceptance is established; do not lower FPS, skip frames or enlarge the queue
to turn these results green. Processing/producer timings still need diagnosis.

Front reports capability11 (logical multicamera) and refuses with FORMAT4 before
opening a device, consistent with the current fixed-orientation guard. This is
an application admission policy, not a claim that Android cannot use logical
cameras. Rear/front report90/270 respectively and advertise raw1280x720 but no
raw720x1280; the product's fixed1280x720 output therefore remains unsupported by
these streams under the exact quarter-turn agreement. Geometry/profile
negotiation remains an explicit gap; this portrait fixture is not its solution.

All17 private metadata files/11537bytes are copied and byte-compared before
uninstall. The old product APK,18 rooms,671 archives,59 private export/journal
files,three public ZIPs,denied product permissions,archive off,display/IME/reverse
are preserved. One initial public-ZIP canonical-path read returns empty/exit1;
the negative is retained, then exact paths/sizes/full device hashes and a full
baseline pass before installation. No original is rewritten. Cause unknown.
Own emulator/ADB stop normally. Evidence:
`work/task155-camera2-route-verification.json` and its final rehash/handoff.
Physical/front/back/fold/UI behavior, sustained throughput and thermal/device
acceptance remain open. The earlier replaced mutable Cargo-binary limitation
and older transitive-evidence limits remain explicit.

Turn130,2026-11-07: added bounded diagnostics, disabled by ordinary production
open calls. The fixture explicitly enables32 primitive mailbox rows; native
timings retain32 rows and preview timings32 samples. Serialization and private
file writes occur after capture/worker joins, never in the frame path. The
existing128 source-timestamp cap, output, quality, queues and clock limits stay
unchanged. These timings include translation/scheduling and are wall time, not
CPU time; absolute Java and Rust clock readings are not compared.

The first diagnostic fixture incorrectly required window focus as well as
Resume/top-resumed. Both metadata cases pass; six source modes time out before
opening a source, with no focus callback observed during their10-second waits.
All eight results and the exact first Java source are retained. The corrected
fixture waits for Resume and
[top-resumed](https://developer.android.com/reference/android/app/Activity#onTopResumedActivityChanged(boolean))
and observes window focus separately. Android documents top-resumed as the
exclusive-camera admission indication. This changes only fixture setup; it does
not establish the cause of the earlier turn129 Unavailable result or qualify
the product's lifecycle behavior.

Six fresh corrected requests: stop-before-Start and actual pause-while-Prepared
pass; three rear streaming requests each deliver one normalized RGB preview and
then OVERRUN2; the logical front camera still refuses FORMAT4 before device open.
All six source threads/Java owners join, five actual device-close callbacks.
No running-pause HOME action because four frames are not reached. No120-frame
or sustained30fps acceptance. Initial fixture negatives are not reclassified.

Across the three first-frame samples, measured color-stage wall time is
60.681–119.2603ms, rotation15.0606–32.4583ms, preview30.0023–60.9009ms and
Java packet leases17.6054–115.8287ms. Acquire/release timing also includes waiting
for the first image; it is not consumer CPU time. One overrun occurs with one
pending/one leased packet; two occur after the first release with two pending
and no lease. Packing spans0.8568–88.3953ms over eight published packets.
Only cold first frames are measured. These observations locate expensive spans;
they do not isolate JNI lookup, kernel work, first-use initialization, trace
overhead or scheduling as a single cause. Next split those spans and prove a
targeted change under the same profile and guards. No queue/FPS/quality workaround.

Three ARM64 builds (normal, first probe, corrected probe) pass packaging checks;
normal is not installed.32 Java contract groups pass, including bounded
diagnostic saturation, overrun occupancy, snapshot isolation and lease release.
The first16 private metadata files/10582bytes and corrected13/18431bytes are
byte-verified before their respective uninstall. Full product preservation
passes before each installation and at final cleanup. Initial public-ZIP
canonical-path read again returns empty/exit1; failure retained, exact full
device hashes and repeated complete baseline pass before installation. Cause
unknown; no original rewrite or partial-read acceptance. Evidence:
`work/task155-camera2-timing-verification.json`, final rehash and handoff.

Turn131,2026-11-07: split the leased frame into call/poll, primitive fields,
buffer field/validation, clock read/project, consumer and release spans. Record
actual dataspace/route. Two fresh baseline streams each deliver one RGB frame
then OVERRUN2; metadata plus buffer validation takes17.8967–18.6027ms wall time.
The route is CAMERA_JFIF146931712 to CameraJfifSrgb, rather than an inferred route.

The production Rust adapter now resolves five packet fields and ten methods
once before Prepared. It uses the exact owner's class loader for the app packet
class and retains the defining classes/exact receiver through close/join.
[Android JNI guidance](https://developer.android.com/ndk/guides/jni-tips)
requires class-reference lifetime care when caching IDs. Cached method calls
have fixed signatures and stack arguments. Packet/ByteBuffer type, directness,
read-only status, position, remaining length/capacity, sequence, timestamp,
copy metadata and exact release checks remain. The deliberately missing field
still performs a real lookup/exception within a real lease. No public gate,
quality/profile/queue/clock or color/orientation kernel change.

Four actual-packet modes now pass: `lease-normal`, `lease-error`, `lease-panic`
and `lease-exception`. Each confirms one exact release, refuses another release,
checks exception clearance and joins the actual device/reader/worker. The panic
is deliberate and caught; its log remains. These modes bypass normalization/
preview/encoding and do not certify media throughput. Prepared stop and actual
prepared HOME/pause also pass. Three cached full-stream attempts produce1,2,1
RGB frames then OVERRUN2; the logical front camera still refuses FORMAT4. No
running-pause HOME,120-frame or sustained30fps acceptance. Cold small stream
samples show substantial wall variation and do not prove an overall speedup.

`lease-benchmark` acquires one actual packet, requests producer stop while
retaining the unchanged owned lease, then runs four paired rounds of eight
validations per path, alternating which path runs first. All metadata/address
checks agree, and release happens after producer stop. This mode explicitly
does not measure camera throughput. CLOCK_THREAD_CPUTIME_ID is read on the
native worker using the pinned NDK64 timespec ABI.32 validations per path cost
67.686192ms checked versus9.106058ms cached guest-thread CPU (86.55% lower), and
176.7668ms versus20.2331ms wall time. The result is one paired microbenchmark
under ARM64 translation; it excludes other-thread/JIT/GC/device CPU and does not
qualify physical power/thermal behavior. It supports reducing repeated JNI
lookup/parsing work, not a general capture-performance claim.

Thirteen fresh requests:7positive/6negative,13source/outer-worker/Activity joins,
12actual device-close callbacks (front never opens). Six normalized frames total,
plus separate narrow raw-lease cases. Five ARM64 packages build and pass package
checks; both normal packages are never installed.17 production Java classes and
the10664-byte CJNI helper match between each compared normal/probe pair. One
benchmark compile attempt failed on nested env borrowing; source/error/stage
retained, expressions split and both final configurations compile. Previous
32Java/212Rust suites are earlier evidence, not rerun here.

All27private metadata files/43735bytes are byte-verified before three uninstalls.
Full preservation passes before every install and final; old product APK and
18rooms/671archives/59export-journals/3publicZIPs remain. Two initial canonical
readlink queries return empty/exit1; negatives retained. A later read-only
diagnostic shows RUNNING_UNLOCKED and exact canonical path/size/full SHA, then
all ZIPs and complete baseline pass before installation. Cause unknown; no
partial acceptance or original repair. Emulator/ADB stop normally. Evidence:
`work/task155-camera2-lease-verification.json`, final rehash and handoff.

Turn132 (2026-11-07): bounded CPU diagnostics

The opt-in trace now pairs wall durations with CLOCK_THREAD_CPUTIME_ID on the
source worker for clone, acquire/release, color, rotation and observer delivery.
Preview is measured separately on its calling thread. Open/prepare and format
initialization have separate CPU metadata. CPU reads nest within wall spans;
u64::MAX means unavailable/nonmonotonic, never a fabricated zero. Storage stays
bounded at 32 rows and serialization follows actual join.

Packing runs on the Java camera-event thread, so its own
Debug.threadCpuTimeNanos indication is paired with wall time and packet sequence
in a separate 32-row primitive array. Ordinary open still disables diagnostics:
no CPU-clock calls or packing trace allocation. The Android API reports -1 when
unsupported and explicitly separates nanosecond resolution from accuracy; its
indication can include some I/O waiting. See [Debug CPU time](https://developer.android.com/reference/android/os/Debug#threadCpuTimeNanos()).
Do not subtract these spans to claim precise scheduler or pure kernel costs.

Twelve fresh UUIDs: six positive/six negative fixture phases. Two readiness
negatives show Resume/top-resumed followed by Pause and no source/device open;
cause unknown, guards unchanged. They remain negative. Two additional fresh
observe requests provide CPU samples after the initial series; no request is
replayed. Ten source threads/Java owners, nine actual device-close callbacks,
and all twelve outer workers/Activities join/destroy. Three full-stream cases
each deliver one normalized RGB frame then OVERRUN2; no running-pause HOME,
120-frame, sustained30fps or physical/thermal acceptance.

Three cold first frames: color JNI+kernel 54.133714–66.367734 ms thread CPU
(112.3481–219.9767 ms wall), rotation 13.975307–21.721885 ms CPU
(24.7936–81.0077 ms wall), preview 33.047525–49.622880 ms CPU
(76.6461–182.9498 ms wall). Fifteen packing spans cost 0.708960–20.933585 ms
event-thread CPU (0.7582–125.2216 ms wall). Five format-initialization spans
cost 17.549130–24.496710 ms source CPU. All recorded CPU spans are available
and fit within their enclosing wall spans. These are translated debug AVD
indications with instrumentation overhead, not total process/JIT/GC/device CPU,
steady-state samples, a before/after optimization result or a sole-cause proof.
Observer delivery also includes fixture validation/notifications beyond preview.

All four raw lease invariant scenarios pass exact release/second refusal and
exception clearance. Important additional negative: lease-normal records a late
Java OVERRUN2 after exact release, with two pending/no leased packets. Its
narrow fixture phase is successful; clean capture stop and throughput are not.
Other raw cases have Java error0; the deliberate panic is caught and retained.
The first evidence analysis incorrectly assumed every raw terminal error was0;
its failed script/assertion is retained and analysis now records this negative
explicitly, without changing runtime evidence or classifying it as clean.

All33 Java contract groups and two ARM64 builds pass package checks. Normal
package never installed;17 production Java classes match normal/probe and the
10664-byte CJNI helper is unchanged. Twenty-five private metadata files/41889 B
are copied and byte-compared before uninstall and rehashed. Full product/user
preservation before install and final passes on the first attempt. SDK normally
stopped, crash buffers0→0, no unexpected fatal/JNI/panic/binding patterns. No
generic Rust suite rerun. Evidence: `work/task155-camera2-cpu-verification.json`.
Next isolate repeated native color/JNI work and preview cold initialization and
fixture overhead using an owned actual frame after producer stop, retain exact
byte/geometry/lease checks, then prove a targeted change on the same full stream.

Turn133 (2026-11-07): precomputed preview transfer samples

The normal preview now uses 4097 immutable u8 samples (4097 B of sample data),
generated by `scripts/native-preview-display-lut.rs`. The first-frame table
allocation and floating-point formula evaluation are removed. Sampling,
matrix/range/transfer, RGB bytes, preview dimensions and the existing 5fps gate
are unchanged. Regeneration plus rustfmt reproduces the checked-in source
exactly. All10 host preview tests pass, including all4097 formula samples;
204 other tests were filtered, not run. The exact test executable is retained
outside mutable Cargo output. Normal builds exclude the runtime formula reference.

Two new actual-frame modes compare legacy-formula and static-table previews,
with opposite first-path order and four alternating warm rounds. Camera producer
stop precedes the original exact lease release; only then is the owned cloned
NV12 frame normalized with the existing guarded color/rotation route. Comparison
uses that one immutable normalized frame; no borrowed Java buffer escapes. Both
cases pass all4097 target formula samples and all10 RGB outputs byte-for-byte
(20 outputs total,101x180/54540 B each); Java error0 and all joins. Thumbnail
timestamp0 is fixture metadata, not a room-clock/capture-timeline qualification.

Reference table construction costs7.032099 and4.564809 ms source-thread CPU.
It no longer runs in normal preview. Total cold comparisons are mixed:
legacy-init+thumbnail27.524525 vs static16.067998 ms CPU with legacy first;
17.403947 vs18.148839 ms with static first. Warm reference uses the already
allocated formula table and bypasses old OnceLock bookkeeping. These two cold
cases/four warm pairs each do not establish an overall cold/warm/client speedup,
steady-state throughput or physical CPU/thermal improvement. Keep the negative
second total difference; do not report only the favorable order.

Twelve fresh requests:8positive/4negative,12source/Java-owner/outer-worker/
Activity joins,11actual device-close callbacks. Prepared stop/HOME-pause,
four raw lease contracts and both preview comparisons pass; raw Java errors0.
Three full streams deliver2/1/1 normalized frames then OVERRUN2; front remains
logical capability11/FORMAT4 before open. No120-frame/sustained30fps/running-pause
acceptance. Running-pause HOME not sent. Four source frames are distinct from
the20 off-stream comparison thumbnails. The second source frame is34.015ms
after the first, below the unchanged200ms preview gate; its short Tap call
does not mean another RGB thumbnail was rendered (inference from source times
and gate code). Do not turn the 2-frame result into a throughput claim.

Two ARM64 builds pass package checks; normal never installed.17production
Java classes match both packages and the previous turn;10664-byte CJNI unchanged.
Previous33Java groups not rerun.25private metadata files/48468 B copied,
byte-compared before uninstall and rehashed; first full baseline and final
preservation pass. SDK normally stopped; one intentional caught panic and no
unexpected own fatal/JNI/panic/binding patterns. No raw media/encoder/product
session or attachments. Evidence: `work/task155-camera2-preview-verification.json`.
Next isolate repeated color/JNI/native work and observer/fixture overhead,
and use exact old OnceLock behavior if extending a warm preview comparison.


TASK-0155 turn134: bounded nested C color timings (2026-11-07)

The opt-in Camera2 source build also defines LOCALTAKE_CAMERA_COLOR_PROBE for
the C helper. Normal builds exclude its native entry, clocks and TLS trace; the
normal10664-byte helper remains byte-identical (SHA256623070a1d9fa140172997943fcf7ffc12bebd24d031952e728adaf18e3b48771).
Only fixture modes lease-color-normal-first / lease-color-probe-first can call
the guarded native entry. Producer stop and original exact lease release happen
before long work; raw geometry/dataspace/default-sRGB checks stay intact. The
fixture uses owned raw1280x720 NV12, computes the portable Rust color reference
once, then runs four alternating ordinary/probe pairs. All16 C outputs from
two actual frames match the Rust reference byte-for-byte:22118400 compared
bytes, without saving raw media. Reference initialization/runs precede these
comparisons; they are not cold-start or normal-APK measurements. The fixture
only allows60s for these bounded reference/comparison workers; production and
all other existing source/lease/time/queue limits remain unchanged.

Each measured native call returns8long metadata values after timing: C whole,
JNI/direct-buffer checks, kernel/LUT validation, pixel loop (wall/CPU pairs).
CLOCK_THREAD_CPUTIME_ID is read inside each CLOCK_MONOTONIC bracket. Stack-owned
TLS trace state is cleared before result allocation/return; no retained media
pointers, Java buffers or arrays. Allocation/reset/full comparison are outside
conversion spans. Outer Rust span includes its distinct Java guard/dispatch,
result allocation and metadata copy. Ordinary facade has disabled probe-hook
checks in this diagnostic helper. Instrumented compiler layout/hooks/clocks
can change costs; nested spans/gaps are not a precise subtraction of Java or
scheduling time and do not establish normal-binary or physical performance.

Eight instrumented calls: C whole 22.046588–43.460639ms CPU, JNI checks
0.047339–1.209067ms, kernel/LUT validation 0.013546–1.569420ms,
pixels 21.892046–39.516110ms. Pixels account for
90.92–99.30% of measured C-whole CPU. These data direct
next investigation toward pixel arithmetic/code generation; they do not prove
a sole cause or an implemented optimization. No comparison to earlier cold
color-stage spans or a general CPU/thermal/throughput improvement is claimed.

Targeted C/Rust host contracts pass8000uniformtuples,128randomlayouts,
3259200bytes and12rejections-before-mutation. Two ARM64 packages pass signature/
CRC/ELF/exports/16KiB; normal never installed,17productionJava classes unchanged.
12freshUUIDs:8positive/4negative,12source/Java-owner/outer-worker/Activity joins,
11device callbacks. Prepared stop/HOME-pause, four raw contracts and both color
comparisons pass; raw Java errors0. Three full streams1/1/1normalizedRGBframes
thenOVERRUN2; logical front capability11/FORMAT4 before open. No120frame/30fps/
running-pauseHOME acceptance. 25private metadatafiles/48785B copied and byte-compared
before uninstall. First baseline/final preservation and normal SDK stop pass.
Evidence: work/task155-camera2-kernel-verification.json. Prior mixed preview
totals/OnceLock-reference omission/old mutable Cargo testEXE limits remain.


TASK-0155 turn135: reject exact shift/add indexing candidate (2026-11-07)

The ordinary production color header and normal C/JNI helper are restored exactly
to their pre-experiment values. The normal helper is10664B, SHA256
623070a1d9fa140172997943fcf7ffc12bebd24d031952e728adaf18e3b48771.
The shift/add candidate is retained only in color_shift.h for explicit fixture
comparison and host contracts. color_reference.h is the canonical old division
header with only include-guard/function names changed. Both are excluded from
normal builds. No color matrix, transfer table, clamp, rounding, quality, FPS,
preview gate, geometry, lease, clock or queue policy changed.

The candidate replaces division by4080 with exact unsigned folds after a shift.
Host contracts exhaust all16711681 clamped Q16 codes and seven clamp boundaries.
Current host tests compare both production and candidate against the portable
Rust reference on8000uniform tuples/128random layouts:6518400 total bytes exact;
12 production rejections occur before mutation. The ARM64 candidate assembly
replaces six vector widening-multiply sites with18shift-accumulate sites. This
static code change did not predict the observed cost.

Modes lease-color-divide-first and lease-color-shift-first compare both kernels
through the same instrumented native entry. Each stops the producer, clones the
actual frame and completes original exact release/second-release refusal before
long work. Four alternating pairs follow a Rust-reference run on each owned
raw1280x720/1382400B frame. Across two helper versions/four actual frames, all32
NV12 outputs match Rust exactly (44236800 bytes). All16paired pixel-CPU spans
are worse for the candidate. Initial totals: division230.697389ms,
shift282.978426ms (+22.66%). After isolation, separate
helper totals: division251.561635ms, shift343.653331ms
(+36.61%). Do not pool these datasets across helper layouts.
All pairs, first rounds and rounds1–3 remain in the local report. Some broader
wall/whole-call spans differ in direction; the all-pairs statement applies to
pixel CPU. These are translated debug AVD measurements with warmup, timers,
TLS/layout and host effects, not physical/normal-APK/steady-state performance.
Zero short CPU spans are retained and do not establish zero work or clock
resolution. The candidate was rejected for production.

The earlier lease-color-normal-first/probe-first modes select the preserved
production-equivalent division path for their instrumented call. A new continuity
case returned Err(Input), with Java error0, exact release and actual joins, but
no completed benchmark. Its cause is unknown: no output/timer/guard cause is
inferred and no partial output is counted. Keep this negative; next add bounded
failure-stage metadata before repeating it. Do not relax validity checks.

Seventeen fresh UUIDs:10positive/7negative,17source/Java-owner/outer-worker/
Activity joins,16device-close callbacks. Four raw contracts and prepared stop/
actual HOME-pause pass in the first phase. Five full streams (three candidate,
two restored) each deliver one normalized RGB source frame, then OVERRUN2.
Logical front remains capability11/FORMAT4 before device open. No120-frame,
sustained30fps or running-pauseHOME acceptance. Source frames are separate from
32 isolated color outputs. Five ARM64 packages pass signature/CRC/ELF/exports/
16KiB; neither normal package nor the intermediate restored probe was installed.
Production Java classes remain byte-identical.35private metadata files/73152B
were copied and byte-compared before two uninstalls. Full preservation passes
before each installation and after each phase; SDK stopped normally. No physical
camera/mic, product session, encoder, raw-media writer or attachment. Evidence:
work/task155-camera2-arith-verification.json.

TASK-0155 turn136: bounded old-profile failure diagnosis (2026-11-07)

The normal-first/probe-first profile modes now retain one last attempted row,
preparation/reference durations, the rejecting stage/error, a validation bitmask
and output difference counts/first offsets. An offset equal to input length
means no difference. No byte values or media are retained. The diagnosis is
published after actual source join; failed/partial attempts never become a
completed colorBenchmark or qualified output count.

The feature-only C entry returns 18 signed integers: the existing eight spans,
version1, conversion result, timer-valid flag, completed stages, first failure
code, failure stage, and first failing wall-start/CPU-start/wall-end/CPU-end
readings. Failure codes:1invalid reading/range,2wall reversal,3CPU reversal,
4CPU duration exceeds wall,5stage order. Stages0JNI,1kernel validation,2pixels,
3whole call. Unavailable spans/readings are -1; a short valid CPU span may be0.
JNI exceptions/allocation failures can still return no report; their cause is
not inferred. The stack TLS pointer is cleared before result allocation.

Rust rejection bits0..6 retain the ordinary CPU/wall, instrumented CPU/wall,
C CPU/wall, C/outer wall, C/outer CPU, nested wall sum and nested CPU sum guards.
Sums use checked addition and reject overflow. Bits7/8 are ordinary/measured
output differences;9/10 preparation/reference clocks. Invalid C status is
rejected earlier at instrumented-status, with its original signed report kept.
Independent host tests exercise invalid C status, every timing relationship,
sum overflow and valid zero subspans. Production C/Java, quality, FPS, preview,
buffer/lease/clock guards and public capture gating remain unchanged.

Host C guard test: `node tests/android-camera2-source/color_clock_contract.mjs <absolute-C-compiler-path>`.
It extracts the exact fixture structs/timer/stage functions into a fresh stage,
retains the entire original header, and substitutes deterministic clock reads.
Eleven value cases and three stage cases pass, including reversed/missing
readings, CPU greater than wall, zero spans, INT64 boundaries and first-failure
retention. This is not JNI execution or an Android clock fault injection. The
first generator had an output-string escaping error; its failed stage, script
and compiler log are retained. The corrected generator passes.

Four actual-frame old-profile runs (two of each first-call order) complete,
including the new metadata path. One paired division/shift comparison also
passes:40 isolated NV12 C outputs against Rust,55296000bytes. These outputs are
separate from the three normalized RGB source frames. No reproduction or cause
resolution of the earlier Err(Input), no Android failing color call observed
with the new metadata, no partial outputs counted and no new speed claim.

Fourteen fresh UUIDs:8positive/6negative. Prepared stop/actual HOME-pause and
the Java-exception raw-lease contract pass. Raw-normal is interrupted by
lifecycle error7 before Prepared; raw-error/raw-panic fail foreground readiness
before owner creation. Their causes remain open, and those three raw contracts
are not qualified this turn. All14 outer workers/Activities,12 actual sources/
Java owners and11 devices close. No deliberate panic executes this time. Three
full streams each deliver one RGB source frame thenOVERRUN2; running HOME is
not sent. No120frame/30fps/running-lifecycle qualification.

Both ARM64 packages pass signature/CRC/ELF/exports/16KiB; normal APK never
installed.17 production Java classes and normal C helper remain byte-identical;
no normal Rust binary-identity claim.29private metadata files/58279B are copied
and byte-compared before uninstall. Initial public-ZIP canonical read fails
empty before installation; original error retained, all3ZIP stat/full-SHA and
then full baseline/cleanup pass. No partial preservation result accepted or
readlink cause inferred. SDK/own ADB generation stop normally; foreign host
work remains untouched. Evidence:work/task155-camera2-failure-verification.json.

TASK-0155 turn137: observer stages and optional package optimization (2026-11-07)

The full source fixture records at most32 primitive16-column observer rows:
frame,source-time, and wall/CPU pairs for input validation, production preview,
fixture snapshot/shape validation, counters, metadata locking/push, watch
notification and the Tap body before the new diagnostic-row insertion.
Serialization stays after source join; no buffers/Java locals escape. Existing
preview calls, validity tests, sample limits, original times/preview lock
lifetimes across notification and watch behavior remain. The new row insertion
and final guard drops are outside the Tap total but inside Android's outer
deliverObserver span. Each meter includes its clock reads. Snapshot validates
shape/length/monochrome and clones shared state; it does not scan RGB pixels.

The Android builder's optional `-OptimizeNative` sets only the application
package to dev opt-level3. Cargo's actual cdylib artifact must confirm the
requested level and enabled debug assertions/overflow checks. Standard opt0,
the existing sha2 opt3 override, all other package/release profiles, native
C-O2, quality/FPS/preview200ms/clock/lease/queue/public capture guards stay.
Compare fixtures with identical source/settings and distinguish instrumentation,
compiler layout, translated/software AVD, cold/warm and host-work effects.

Actual opt0/opt3 builds compare631 Cargo artifact records:629 profiles unchanged,
only localtake-native and its build script move0to3; dev assertions/overflow
checks retained. All18 probe Java classes, DEX and18192B C helper match exactly.
The normal opt3 helper remains10664B623070...; normal APK built, never installed.
All three packages pass signature/CRC/ELF/exports/16KiB.

Three cold first delivered source frames per build, unpaired and opt0 before
opt3: preview-call CPU19.602937–21.156155ms vs6.173927–8.263937ms;
watch CPU9.932272–16.976551ms vs6.733419–9.702705ms; Tap-before-row
CPU32.522444–44.302737ms vs17.647186–26.254177ms. Some snapshot/counter/
metadata/validation spans get worse; all rows retained. The fixture is itself
optimized, short clocks and host/layout/cold effects remain, no percentage
speedup or normal-client/physical/thermal/steady-state claim. All six full
streams still1frame thenOVERRUN2. Java-event ordering puts five overruns after
the original lease release with2pending/0leased, one opt3 overrun before release
with1pending/1leased. This does not identify one root cause for all failures.
No120frame/steady30fps/runningHOME qualification; public capture stays gated.

The new failure report catches an actual opt3 color-profile Err(Input), round1:
C conversion1, valid0, completedStages3, firstFailure4/stage1 (kernel validation).
Readings [wallStart881929463800,cpuStart294660885,wallEnd881930541100,
cpuEnd296350694] yield wall1077300ns/CPU1689809ns. The guard correctly rejects
CPU exceeding wall. Underlying clock/accounting/translation cause remains open;
the original older Err(Input) has no such readings and is not retrospectively
attributed. Javaerror0, exact lease release/second refusal/exception clear and
joins pass. One earlier pair exists in the diagnosis, no partial outputs count.
At instrumented-status rejection the lastAttemptRow's eight C columns are
unfilled zero placeholders; the signed cReport is authoritative (-1 unavailable).
They are not valid zero-duration C spans. A later metadata cleanup can make
that availability explicit without accepting this failed attempt.
The opt0 other profile fails sourceOVERRUN2 after lease acquisition/release,
before benchmark (diagnosisnull). Both negatives remain, no guard relaxation.

26freshUUIDs18positive/8negative; all26actualsources/Javaowners/outerworkers/
Activities/devices close. Eight raw lease contracts, prepared stop and actual
HOME-pause in both builds pass; two deliberate panics caught. Earlier readiness/
lifecycle failures are not claimed fixed. Two complete color profiles qualify
16NV12 outputs/22118400bytes against Rust, four preview comparisons qualify
40RGB outputs/2181600bytes. These are separate from six sourceRGB frames.
54private metadatafiles115582B copied/byte-compared before two uninstalls and
rehashed. Initial publicZIP read empty before install, then all3ZIP stat/fullSHA
and both full baselines/cleanups pass. SDK/ownADB generation stop normally,
foreign jobs untouched, no product/physicalcamera/mic/coordinator/encoder/
rawmedia/originalwriter, uploads, attachments, commits or deployments.
Evidence:work/task155-camera2-observer-verification.json.

TASK-0155 turn138: bounded no-camera clock observations (2026-11-07)

clock-forward/clock-reverse call only the feature C clock collector after the
existing software/foreground guard. No Source::spawn, capture owner, camera
open, frame, room clock, media, encoder or writer. Each call has32samples,
alternating0/64/4096/65536 fixed unsigned volatile arithmetic iterations in
forward/reverse order. Wall-start precedes CPU-start; CPU-end precedes wall-end.
The same unchanged rejection rules serve color spans and observations through
one factored C checker. There is no wall-time busy-wait or relaxed validity.

Sixteen header integers report version/capacity/samples/columns, clock IDs,
clock_getres status/nominal nanoseconds/errno for both clocks, order, opaque
work sink, sizeof(timespec),reserved. Ten integers/sample hold sample/work,
wall-start/CPU-start/CPU-end/wall-end, raw deltas, accepted flag/failure code.
The independent Rust consumer verifies shape/order/raw subtraction/rejection
code and flag. Complete collection may include rejected samples; those never
qualify as durations. Reported getres values do not establish empirical clock
precision; valid zero CPU spans do not establish free work. Large integers in
derived host JSON are decimal text to preserve exact values; original private
JSON bytes remain byte-compared before removal.

Color profile diagnosis version2 adds lastAttemptCSpansAvailable, false until
the signed C report passes its status guard, reset each round. False means the
old row's eight C zero placeholders are unavailable; signed cReport remains
authoritative. True alone does not qualify an incomplete benchmark. No change
to output equality, guards or the earlier preserved negative results.

Exact C guard host contract still passes11value/3stage cases after factoring.
Three independent Rust consumer tests cover raw-value faults, zero/unavailable/
reversed reads, int64 boundaries, bounds/order/resolution status and rejection
flags. Initial standalone Rust visibility error retained with failed input/
reproduced compiler diagnostic; corrected fresh-stage tests pass.

Runtime: four calls (both orders twice),128 accepted spans/zero rejected. Five
accepted CPU deltas are zero, including two at65536iterations; neither free
work nor clock precision follows. Both clock_getres calls report1ns/status0
in every call, nominal metadata only. No camera/source/owner/open attempt in
these four calls. The clock-only collector does not reproduce or explain the
color-profile inconsistency: profile-normal again fails instrumented-status,
round1, C converted1/valid0/stages3/firstFailure4/stage1. Raw readings
wall598569560300->598571477800,CPU259591328->261716634 yield1917500ns wall
and2125306ns CPU. The strict guard rejects; availabilityfalse is observed.
One earlier completed pair is not counted. Profile-probe completes four pairs,
eight NV12 outputs/11059200B exact against Rust, availabilitytrue observed.
Underlying clock/accounting/native-translation cause and the older generic
Err(Input) remain unknown. No production clock or guard change.

15freshUUIDs11positive/4negative,11actualsource/Javaowner/device-close joins,
15outerworker/Activity joins. Four raw contracts,preparedstop/actualHOMEpause
pass,one deliberate panic caught. Three full streams still1RGB source frame
each thenOVERRUN2; runningHOME not sent. No120frame/steady30fps/running-pause
qualification. Two opt3 ARM64 packages pass signature/CRC/ELF/exports/16KiB;
normal package never installed. Its Rust library is byte-identical to the
previous opt3 normal library(f0d149b0bd8640f7b2551f14c00e1d398c32838b35e73187bb798142be9a787c),
normal C10664B/623070... and17shared production Java classes match. The generic
class-proof's older Rust comparison is against opt0, so its false field is not
the prior-opt3 comparison; use clock-normal-code-continuity.json for that.
Generic Rust/Java/fullcolor/preview host suites were not rerun.

Full original preservation passes after an initial empty publicZIP read was
retained and all3ZIP path/stat/fullSHA plus fullbaseline/cleanup rechecked.
31private metadatafiles66062B copied/byte-compared before uninstall and rehashed.
SDK/ownADB stopped normally. Crash buffers are not empty:7005B baseline/13686B
final, baseline an exact prefix. Both fatal signals predate baseline and belong
to com.google.android.bluetooth(PIDs1880/2504); final adds37debug lines of the
second tombstone, no new fatal signal or LocalTake entry. The initial analysis
asserted empty buffers and failed; original script, reproduced error and both
raw buffers retained before explicit process attribution. System load/timing
effects are not excluded, Bluetooth root cause not investigated. No broader
clean-system claim. Evidence:work/task155-camera2-clock-verification.json.

TASK-0155 turn139: explicit process prewarm control (2026-11-07)

observe-prewarm and pause-running-prewarm run one bounded synthetic pass on
the outer fixture worker before Source::spawn_live and its time origin exist.
Normal observe is the fresh-process control. This is process code/LUT/allocator
prewarming, not source-thread, CameraCapture bindings, packing, polling or
lease prewarming. OS/native-bridge/page-cache state can persist across process
restarts. Controlled order is control,warm,warm,control,control,warm, with new
UUID/process for every request. Do not infer general steady-state gains.

Owned1280x720 NV12 synthetic bytes are cloned, converted by the existing
NativeCameraCopy.cameraJfif facade and rotated90degrees by its existing rotate
facade. Independent Rust color and coordinate-loop rotation references must
match every byte. The Java fixture endpoint requires the explicit warm mode,
software/foreground guard, worker thread and no camera owner, and forwards only
synchronous local DirectBuffer views. No production Java/C entry is changed.

A separate temporary Tap/PreviewHub consumes the normalized720x1280 result,
checks RGB shape and closes. The real Tap/Hub is created afterwards and must
still have zero frames/no snapshot/no timestamps before actual start. Real
camera frames remain unskipped, 120frame/30fps target and4frame running-HOME
prerequisite unchanged. No room/sensor timestamp rebase, queue growth or quality
change. Temporary synthetic output is never saved as media or counted as real
source output. Seven bounded wall/CPU stage rows and one temporary observer row
retain clock cost; invalid spans reject prewarm rather than qualify durations.

All four synthetic prewarms complete: four native color plus four native
rotation outputs match Rust (8NV12 outputs/11059200B); four temporary RGB frames
pass shape/close checks. These are separate from7real sourceRGB frames and
8actual-frame isolated color outputs/11059200B. The temporary Watch sender has
no awaiting receiver; the real source worker, bindings/poll/leases and actual
Watch wake path remain cold. Reference validation is also part of the warm
condition, so effects cannot be assigned to one individual warmed operation.

All six comparison streams and the prewarmed running-pause stream still give
1real frame thenOVERRUN2; runningHOME notsent. Java ordering:6overruns after
release with2pending/0leased,1(warm-b) before release with1pending/1leased.
No universal cause or absolute Java/Rust time comparison. Three first-frame
CPU samples/condition (all six stage guards valid): control clone1.791354–
6.100719ms vs warm0.327437–1.166829; acquire/release16.717525–21.873305 vs
17.741063–25.129310; color40.358122–47.995816 vs58.192737–71.748181;
iteration95.972413–136.719633 vs138.758895–164.190665. Clone spans shrink here,
other costs do not consistently shrink. All rows retained; fresh processes
and alternating order do not remove hostwork, native-bridge/accounting,
allocation/cache, reference-validation or scheduling effects. Prewarm is not
accepted as a product optimization; no speedup percent/physical/thermal or
steady30fps inference. Preview CPU ranges overlap rather than uniformly improve.

15UUIDs7positive/8negative; all15source/Javaowner/device/outer/Activity joins.
4raw contracts,1caughtpanic,preparedstop/actualHOMEpause pass. Raw-panic also
records JavaOVERRUN2, so the lease contract is not streaming qualification.
The profile-normal negative again rejects CPU>wall, now round2/code4/stage0
(JNI/buffer validation): wall1195800ns vsCPU1269752ns, availabilityfalse.
Two earlier pairs are unqualified, cause still unknown. Other profile completes
8actual NV12 outputs, availabilitytrue. Earlier stage1/oldergeneric errors
remain separate. No120frame/steady30fps/running-lifecycle/public gate acceptance.

Three ARM64 packages pass signature/CRC/ELF/exports/16KiB: initial probe never
installed, final corrected probe tested, normal neverinstalled. Before runtime
the temporary-observer count was corrected to retain actual counts on failed
shape checks; initial source/snapshot/package retained and final probe rebuilt.
NormalRustSO remains byte-identical to previousopt3, normalC10664B623070... and
probeC19768Bce4a... match prior;17shared productionJava exact. Generic host
suites notrerun, previous Java/color/clock-guard input hashes checked. Full
original preservation passes firsttry bothbefore/after.31metadatafiles73938B
copied/bytecompared beforeuninstall/rehashed. Crash buffers0->0. SDK/ownADB
normalstop, SDKports/processesempty; two other compiler processes observed and
left untouched, no globalidleclaim. Evidence:work/task155-camera2-warm-verification.json.

Turn140 adds a separate C/Java-only ABI control in tests/android-abi-control;
this Camera2 fixture and all production application code remain unchanged.
Same Csource/O2/Java/assets, ARMhelper byte-identical, x86-only package verified.
224clock-only samples pass; internalC32reports allvalid. Two complete synthetic
kernel collections reject outer Java CPU>wall, one ARM rotation and one x86
packing; first ARM readiness guard alsofails. Exact128synthetic output byte
comparisons do not qualify those failed benchmark durations;96outputs belong
to6fully qualified collections. x86 Java contradiction needs no ARM64 library,
but earlier internalC errors/actualsourceoverruns are not explained or fixed.
No new actualCamera2/RustSource/physical/throughput evidence from that control.
See work/task155-camera2-abi-verification.json and its separate README.

Turn141,2026-11-07: the complete Rust Camera2 Source fixture now builds for
x86_64/API26 with Slint1.18.1 and Rust1.99.1. The missing Rust target was added
with rustup; normal ARM64 remains the default. Both new packages pass signing,
ZIP-CRC/ELF/dependency/export/16KiB checks. Normal Rust/C libraries remain
byte-identical to previousopt3;17production Java classes match. Fixture classes,
DEX/manifest/resources match the previous ARM64 fixture. Signature metadata
changes with its ABI/library payload; APK byte identity is not claimed.

14fresh software-only requests:11pass/3negative. Four raw-lease contracts,
prepared stop and actual prepared HOME/pause pass; deliberate panic is caught.
Both clock collections validate64samples, including one valid zero CPU delta.
Both actual-frame color profiles pass8rounds/16NV12outputs/22118400comparedbytes
against the production Rust reference, with strict clock guards intact. These
isolated outputs are separate from five normalized Source deliveries.

The three full Source requests still fail, now Timestamp after0/1/4deliveries,
Java error0 and no mailbox-overrun event in these requests. Original logs show
Age at sequence1 with signed age-15372260ns and sequence2 with-16161160ns;
sensor timestamps exceed the unchanged5ms future budget. Sequence5 is rejected
in the other stream; its exact sequence subpredicate is not retained, so the
624134600ns Java publish gap does not prove the sensor-gap predicate. No cross
comparison of absolute Rust/Java/sensor clocks, rebasing, callback-time
replacement or relaxed admission. Underlying emulator/sensor/host cause remains
unknown; earlier ARM overrun/internal-C clock errors are not attributed or fixed.
Running HOME is not sent,120frames/steady30fps/renderedSlint/media/physical/
thermal acceptance remains open, and CAPTURE_SUPPORTED remains false.

All11sources/Javaowners/devices and14outerworkers/Activities join.29metadata
JSONfiles60410B copied/bytecompared beforeuninstall/rehashed; full original and
settings preservation succeeds before/after, crash buffers0->0. SDK/ownADB
normalstop, ports/processes empty; another host Cargo process is observed and
left untouched, no globalidleclaim. Host helper generation/continuity assertions
were corrected before device work, initial scripts/readers/differences retained;
no APK/application repair was involved. Generic host suites were not rerun.
Evidence:work/task155-camera2-x86-verification.json. Next retain bounded actual
clock anchor/last-accepted/rejected inputs and failure subtype before choosing a
code fix or an emulator limitation; continue independent media/lifecycle work.

Turn142, 2026-11-07: the bounded snapshot is implemented. Seventeen host tests
pass (eleven existing Clock contracts and six diagnostic contracts); a second
run passes twenty tests including three saved device-state replays. Each replay
checks the actual production projection error and every captured post-state
field. This is a local Clock replay, not Android/JNI/camera/Source execution.
The first host run retains sixteen passes and one failed test: its artificial
negative reading assumed Windows Instant preserves a one-nanosecond arithmetic
step. The corrected test uses a representable negative millisecond. Production
thresholds and readings are unchanged; all initial inputs/logs remain saved.

Eight fresh software-only requests give three positive and five negative
results. Prepared stop, actual prepared HOME/pause and 32 clock samples pass.
Three observation streams deliver 2/0/1 normalized frames then Age. Their
complete snapshots are 1,487/1,406/1,491 bytes and replay exactly: sensor time is
7,840,760/11,801,860/16,377,060 ns ahead of BOOTTIME, beyond the unchanged 5 ms
budget. Last accepted sequence/sensor/projection and fixed anchor remain intact
on rejection; each rejected lease is released once. No Sequence rejection occurs
in this run, so the older Sequence5 subpredicate remains unknown. A synthetic
host test verifies gap-before-age ordering but does not explain that old event.

Running-pause stops with Java OVERRUN2 before any poll: two pending, no lease,
zero Source frames, no clock projection and a null snapshot. The raw-normal
control loses foreground readiness before Source/owner creation or camera open;
its original negative is retained, not retried or counted as a passing lease
contract. Readiness cause remains unknown; prior HOME is not assigned as cause.
No running HOME, 120-frame or steady-30fps acceptance. No timestamp rebasing,
arrival substitution, dropped-frame or admission/quality/queue relaxation.

All six Sources/Java owners/devices and eight outer workers/Activities join.
Seventeen JSON files/38,440 bytes are copied and byte-compared before uninstall,
then rehashed. Full original/settings preservation passes first try before/after,
crash buffers remain empty, SDK/own ADB stop normally. Normal ARM64 Rust/C binaries
and 17 shared Java classes remain identical; fixture Java/DEX/manifest/resources
also match. Normal Rust does not contain the new snapshot. Both packages pass
signing/CRC/ELF/exports/dependencies/16 KiB; normal package is never installed.
Evidence: `work/task155-camera2-admission-verification.json`.

These software frames do not meet the current timestamp contract; the cause in
HAL/emulator/host/adapter is not established. Preserve the diagnostic for future
actual-camera work; do not keep repeating this unchanged AVD to force an old
Sequence failure. Next address the independent Activity-recreation gap in the
permission-free Source/encoder integration, with real MediaCodec and controlled
synthetic input. Public camera capture and actual-camera media acceptance stay
disabled/open respectively.
