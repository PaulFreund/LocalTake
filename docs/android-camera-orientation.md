The Android source now agrees exact raw/output dimensions before Prepared and
can rotate owned NV12 by 0, 90, 180 or 270 degrees clockwise. Its fixed target
is upright relative to the device's natural orientation, with no mirroring.
Display/UI rotation does not change an active recording's geometry. The public
capture gate remains false pending actual Camera2/source/lifecycle qualification.

[SENSOR_ORIENTATION](https://developer.android.com/reference/android/hardware/camera2/CameraCharacteristics#SENSOR_ORIENTATION)
defines the clockwise correction to natural-device orientation. The same API
warns that logical camera orientation can change with fold state; per-frame
physical-camera identification is needed for such devices. This implementation
rejects logical-multicamera capability or missing capability metadata rather
than caching an unconfirmed logical orientation. Front/back handling follows
the raw unmirrored SENSOR_ORIENTATION contract; no extra selfie mirror is added.
Real front/back camera and device/display behavior remain unqualified.

The requested encoder output width/height/FPS/bitrate remain fixed. Quarter
turns require a camera YUV stream with exactly swapped width and height, plus
the already required exact FPS range/minimum frame duration. Other angles keep
the requested raw size. Both raw and final frames must fit the existing even,
16..3840 by 16..2160 budget. For example, requested1280x720 at90 degrees requires
raw720x1280. A camera advertising only raw1280x720 fails that request; it is not
cropped or resized to fit. Requested3840x2160 at90/270 is unsupported under the
current raw-height budget. This is an explicit limitation, not a lower-quality
fallback or a claim that all common phone configurations are now available.

Java CameraCoordinates publishes one immutable plan after checking metadata.
CameraCapture checks the exact raw stream, constructs ImageReader at that size,
and validates every acquired image against it. API33+ retains explicit mirror
NONE, sensor timestamps and rotate-and-crop NONE. Android's compatibility
[rotate-and-crop](https://developer.android.com/media/camera/camera2/camera-preview)
can crop to the old aspect; this path instead preserves every pixel by an exact
permutation. Logical-camera per-frame support is a later explicit extension.

Rust independently verifies angle, raw/final agreement, fixed orientation and
untransformed coordinates before Prepared. A nonzero rotation allocates one
bounded scratch NV12 frame before Prepared. Each packet is copied into owned
memory and its exact Java lease is released first. The existing camera-specific
JFIF conversion uses the raw geometry; then the C/JNI orientation helper rotates
owned input into owned scratch. The buffers swap so scratch is reused on the
next frame. Angle0 keeps the direct path with no additional scratch or JNI
rotation. Original writer, preview and live paths receive the same normalized
output and unchanged sensor/room timestamp. Stop/tail/clock/queue rules remain.

The C kernel validates dimensions, angle, exact lengths, pointer ranges and
disjoint source/destination before any write. JNI additionally requires direct
buffers and writable output, accepts read-only input, honors positions/limits,
and retains no buffers or pointers. Whole UV pairs are rotated on the half-size
chroma grid, preserving NV12 ordering and the 2x2 luma footprint. No resampling,
quality change, full-size RGB buffer, allocation or callback occurs in C.

`scripts/native-android-camera-orientation-contract-test.ps1` builds the actual
production camera_copy.c for Windows x64 with the installed GCC, then loads all
three native entries through the actual NativeCameraCopy on JDK. Independent
Java destination-to-source mapping compares every byte over all angles, varied
square/landscape/portrait geometry, maximum supported dimensions, offsets,
read-only input and output sentinels. It also rejects malformed/alias/read-only/
heap/null inputs before mutation, checks plan refusal, and exercises the existing
native layout-copy and color entries. This qualifies the shared JNI/kernel on
the host JVM, not Android ART/Camera2, a physical camera or sustained throughput.

The older synthetic SourceProbe orientation fault intentionally reports90 with
unswapped raw1280x720, and still fails before Start for requested1280x720. Its
Java endpoint implements the new metadata/rotation methods. Positive rotated
Source/encoder/archive/decoder cases with spatial markers now have the synthetic
Android runtime qualification recorded below. Actual Camera2 timing, existing
clock-age/bracket/overrun findings, device/fold/UI behavior and all earlier
acceptance gaps remain open. Host byte tests alone do not establish runtime
results, and the replacement endpoint does not qualify a real camera.

Turn124 verification on2026-11-07:212 Rust client tests pass, one existing
ignored;31 Java host groups pass. Actual hostJNI:26 geometry cases and63944280
bytes exactly match the independent reference;14 buffer rejections precede
mutation, five invalid plans reject, old nativePack/nativeColor still work.
The unchanged color kernel again matches3259200 C/Rust output bytes and rejects
twelve malformed cases. Two signed ARM64 builds (normal and SourceProbe) pass
ZIP-CRC/ELF/export/16KiB checks. Ten production Java classes and the new10664-byte
C helper are byte-identical between them. Neither package is installed or run;
no SDK/emulator/ADB/device inventory is started this turn. Runtime gaps above
remain explicit.

Evidence: `work/task155-camera-orientation-verification.json`, independent final
rehash and separate handoff receipt. A previous report had pinned the mutable
Cargo test executable; normal recompilation replaced it. Its old exact binary
is not recovered. The prior report/hash/test logs stay unchanged and this
limitation is recorded; no user recordings are involved. Current executable
evidence is copied and hash-checked into a separate owned work stage, and this
report never treats the mutable Cargo output as immutable evidence.

Turn125 prepares four positive synthetic Source cases with asymmetric raw Y/UV
markers and an independent inverse-geometry decoder expectation, including JFIF
at270 degrees. See [source fixture](../tests/android-video-source/README.md).
At that checkpoint the changes were not compiled or executed because the host
was below the existing2GiB free-space guard. Production adapters were unchanged;
that source-only checkpoint did not establish a passing runtime result.

Turn128 on2026-11-07 resumes after the user reports free space in comment161.
The updated permission-free SourceProbe builds and both Java decoder consumers
compile. Signature/ZIP-CRC/ELF/exports/16KiB checks pass; ten production Java
classes and the10664-byte C/JNI helper match the retained normal build exactly.
The normal product package is not rebuilt or installed.

All15 synthetic source cases pass on the owned AVD with both cameras and host
audio disabled, including rotate-90/180/270 and JFIF-before-rotate-270. The four
new cases store/reopen/decode16 frames and execute768 Y/U/V comparisons against
the independent spatial/transfer expectation. Seven complete-original cases
total28 decoded frames and1344 comparisons. The count follows the successful
checker loops (4 frames x3 planes x4x4 coordinates per case); it is not a separate
serialized counter. Exact PTS0/100000/200000/300000us,400000us media duration,
the410000us synthetic window,10ms sensor phase and4-code tolerance remain.
Both live cases accept actual IDRs and RGB previews, retire and join. All15
outer workers join and NativeActivities publish destruction receipts. All149
private test files/153868bytes are copied and byte-compared before uninstall.
The prior product package,18 rooms,671 archive files,59 private export/journal
files,three public ZIPs,denied permissions,display and IME remain preserved.
The owned emulator and exact ADB generation stop normally. Public capture stays
false; real Camera2,free-running FPS,physical devices and thermal behavior remain
unqualified. Earlier clock findings and mutable-test-binary limitation remain.
Evidence: `work/task155-rotation-runtime-verification.json` and its independent
final rehash/handoff. No package or other file is uploaded.

Turn129 adds the opt-in [actual Camera2 source fixture](../tests/android-camera2-source/README.md),
using the unchanged production Java owner and complete Rust source on the owned
software-camera AVD. Its declared output is720x1280 for raw1280x720 at30fps;
ordinary product profiles stay unchanged. Both virtual cameras advertise raw
1280x720 but not720x1280 and report sensor angles90/270. Thus the fixed landscape
product profile remains unsupported under exact raw/output agreement; explicit
profile negotiation is still needed before enabling capture.

Metadata, rear stop-before-Start and real pause-while-Prepared pass. No120-frame
run or pause-during-running qualification passes. Two rear attempts each deliver
one normalized RGB-preview frame before OVERRUN2. A separate initial rear open
returns Unavailable before a Java owner exists; Activity transition timeout logs
are retained but do not establish the cause. Front reports logical capability11
and refuses before device open, consistent with the fixed-orientation guard.
All eight fresh requests, including four negative outcomes, are preserved;
all workers/Activities and six source threads finish. No original writer or live
encoder is used. Boundaries, clocks, two-slot mailbox and public gate remain
unchanged. Next work is bounded timing/occupancy diagnosis and foreground setup
observation, not masking these findings with skipped frames or lower quality.

Turn130 (2026-11-07): bounded actual-source timing diagnostics now distinguish
packing, owned-buffer copy, color, rotation, observer/preview and exact mailbox
occupancy. Ordinary open calls keep diagnostics disabled. The first diagnostic
fixture's additional window-focus prerequisite prevents six source opens;
those negative results remain preserved. The corrected fixture follows
[top-resumed camera admission](https://developer.android.com/reference/android/app/Activity#onTopResumedActivityChanged(boolean)),
observes focus separately and uses six fresh requests. Prepared stop/pause pass;
three rear runs each produce one RGB-preview frame then OVERRUN2, and the logical
front camera refuses FORMAT4 before open. All source owners join; no120-frame,
running-pause or30fps qualification. First-frame wall times include60.681–119.2603ms
color,15.0606–32.4583ms rotation and30.0023–60.9009ms preview. One overrun occurs
while the first packet is leased; two occur after release with both slots pending.
No CPU or physical-device inference from this translated debug AVD. Split cold
JNI/conversion/initialization/scheduling spans before choosing an optimization;
no profile, quality, queue or clock limit change. The explicit geometry and
logical-camera gaps above remain. Evidence:
`work/task155-camera2-timing-verification.json` and fixture README.

Turn131 (2026-11-07): JNI bindings now resolve once before Prepared, with exact
receiver/defining classes retained through actual join. All format/ownership/
timestamp/release checks remain; the color/orientation C kernel is byte-identical.
Four actual lease success/error/panic/Java-exception regressions pass. A paired
same-packet comparison after producer stop uses32validations per path and shows
67.686192→9.106058ms guest-thread CPU; this is a narrow translated-debug JNI
microbenchmark, not camera/physical CPU or thermal acceptance. Five full streams
(two before,three after) still overrun after1/1 and1/2/1 normalized RGB frames.
Actual dataspace146931712/CameraJfifSrgb is now recorded. No120-frame or running-
pause qualification, profile/queue/clock change or public capture enablement.
Source geometry and logical-camera gaps above remain. Next separate thread-CPU
cost of packing/color/rotation/preview and cold initialization before optimizing
those stages. Evidence: `work/task155-camera2-lease-verification.json`.

Turn132 (2026-11-07): opt-in bounded per-thread CPU/wall diagnostics distinguish
Java-event-thread packing from source-worker clone/color/rotation/preview and
format initialization. All33 Java groups and normal/probe ARM64 packages pass.
Three cold full-stream samples still deliver one RGB frame then OVERRUN2:
color JNI+kernel54.13–66.37 ms source CPU, rotation13.98–21.72 ms,
preview33.05–49.62 ms; wall durations are substantially higher. These include
measurement/JNI/initialization costs in a translated debug AVD, not physical,
steady-state, total process, sole-cause or before/after performance proof.
Two additional foreground-readiness negatives never open a source; guards and
their negative classification remain. Four raw lease contracts pass, but one
records later Java OVERRUN2 after release; no clean-stop/throughput inference.
All resources join, user originals preserved and SDK stopped. No geometry,
logical-camera, queue, clock, quality or CAPTURE_SUPPORTED change. Next isolate
actual-frame native/JNI repeated work and preview cold/fixture overhead before
a measured optimization. Evidence: `work/task155-camera2-cpu-verification.json`.

Turn133 (2026-11-07): preview display-transfer samples are now static, removing
first-frame formula evaluation/table allocation without changing RGB output,
preview size/5fps gate or capture profile. All4097 samples match on host and
actual Android;20 thumbnails from two owned actual normalized frames match
the legacy formula path byte-for-byte after producer stop/original lease release.
Reference initialization4.56–7.03ms guest-thread CPU disappears; combined cold
measurements differ by order and do not establish general or warm throughput
improvement.10host preview tests/two ARM64 packages pass. Full streams still
overrun after2/1/1source frames; one second Tap call is within the unchanged
200ms preview gate, not evidence of another render. No120-frame/30fps/running-
pause/physical acceptance, geometry/logical-camera/public gate change. Original
preservation and normal SDK stop pass. Evidence:
`work/task155-camera2-preview-verification.json`.


TASK-0155 turn134: bounded nested C color timings (2026-11-07)

Feature-only nested C timing on owned actual raw frames after producer stop/
exact lease release separates JNI checks, LUT/kernel validation and pixels.
All16C outputs (two frames,four alternating ordinary/probe pairs each) match
portable Rust reference across22118400bytes. C pixel CPU21.892046–39.516110ms
accounts for90.92–99.30% of measuredC-whole; JNI0.047339–1.209067ms,
validation0.013546–1.569420ms. Translated debug/softwareAVD, reference
warmup/hooks/timers/compiler-layout/host effects; not exact normal-APK costs,
sole-cause/steady-state/physical/thermal or before/after optimization proof.
Normal C binary remains byte-identical,17productionJava classes unchanged.
Targeted C/Rust contracts8000tuples/128layouts/3259200bytes/12rejections and
normal/probe ARM64 packaging pass. Fullstreams still1/1/1frame thenOVERRUN2;
front logicalcap11FORMAT4 beforeopen.12source/owner/outer/Activity joins,
11device callbacks; preparedstop/HOMEpause and4rawcontracts pass. No capture
quality/profile/FPS/geometry/clock/queue/publicgate change; all earlier geometry,
logicalsensor,physical/lifecycle/media/platform gaps remain. Originalpreservation
and normalSDKstop pass. Evidence: work/task155-camera2-kernel-verification.json.


TASK-0155 turn135: reject exact shift/add indexing candidate (2026-11-07)

An exact LUT-index strength-reduction candidate passed the complete clamped
16711681-code domain and all color goldens, but all16 actual-frame paired pixel
CPU spans were worse. Separate helper datasets show+22.66% and
+36.61% aggregate pixel CPU. The normal production header/helper
are restored byte-for-byte; candidate/reference copies are fixture/host-test
only.32 NV12 outputs against Rust are exact across44236800bytes. This is a
translated debug/software-AVD result, not a physical or normal-client speed
claim. The additional old profiling-mode continuity case failed Err(Input);
Javaerror0, exact release and join pass, cause remains unknown and partial
outputs are not counted. Five full streams still1/1/1/1/1 source frames then
OVERRUN2; front logicalcap11/FORMAT4.17source/owner/outer/Activity joins,16device
callbacks; no120frame/30fps/running-pause qualification, geometry/sensor mapping
resolution or public capture enablement. Full original preservation and normal
SDK stop pass. Evidence: work/task155-camera2-arith-verification.json.

TASK-0155 turn136: retain bounded old-color-profile failure facts (2026-11-07)

The fixture now preserves its rejecting stage, last row, signed C status/first
bad clock readings and difference counts without qualifying partial outputs.
Normal C/Java, color/geometry/FPS/preview/clock/lease/queue guards and public
capture gating are unchanged. Two Rust host guard tests and extracted exact C
timer/stage tests (11value/3stage cases with stub clocks) pass. Four actual-frame
old-profile runs and one paired comparison pass:40NV12 outputs/55296000bytes
against Rust. The old Err(Input) remains unexplained and was not reproduced;
an Android failing color call with the new report is not yet observed.

Three full streams still each one RGB source frame thenOVERRUN2. Raw-normal
fails lifecycle before Prepared; raw-error/raw-panic fail foreground readiness,
so those contracts are not requalified.14freshUUIDs8positive/6negative,
14outer/Activity joins,12source/owner joins,11device callbacks. Prepared stop/
actualHOME-pause and raw Java-exception pass. No120frame/steady30fps/runningHOME,
geometry negotiation/logical sensor/physical/thermal/encoder/export acceptance.
Full preservation passes after an initially empty canonical ZIP read (retained,
cause unknown);29private metadata files/58279B copied before uninstall. SDK
stops normally. Evidence:work/task155-camera2-failure-verification.json.

TASK-0155 turn137: observer stages and optional app opt3 (2026-11-07)

Observer timings now separate production preview from fixture snapshot/shape
validation/counters/metadata/watch. Optional Android -OptimizeNative changes
only application/build-script opt0to3;629other Cargo artifact profiles and all
dev assertion/overflow settings stay. Java/DEX/probe C exact between fixtures;
normal C exact before, normal opt3 APK never installed. Six unpaired cold
first-frame samples show smaller preview/Tap CPU spans underopt3, some fixture
spans larger; instrumented translated/softwareAVD and host/layout/cold effects,
not normal-client/physical/thermal/steady-state evidence.

All six streams still1frame thenOVERRUN2. Five Java queue overruns after original
release(2pending/0leased), one opt3 before release(1pending/1leased); no single
root cause inferred. New opt3 color-profile rejection is localized: C validation
wall1077300ns/CPU1689809ns, firstFailure4/stage1. Guard retained, underlying
clock/accounting cause unknown; older Err(Input) not retrospectively attributed.
No partial output counts.26UUIDs18positive/8negative and all26joins/devicecallbacks;
8raw contracts/2caughtpanics/preparedstop/actualHOMEpause pass across both builds.
16isolatedNV12 outputs22118400B and40previewRGB outputs2181600B exact, separate
from6sourceRGB. No120frame/30fps/runningHOME/geometry/sensor/encoder/export
acceptance or public enablement.54metadatafiles115582B copied before uninstalls;
full original preservation and normal SDK stop pass after first empty ZIP read
was retained and rechecked. Evidence:work/task155-camera2-observer-verification.json.

TASK-0155 turn138: clock-only observations and explicit C-span availability (2026-11-07)

Feature-only bounded C clock calls bypass camera/source creation after existing
foreground/software guards. Same exact clock checker,32samples/call with fixed
work and raw readings, independent Rust validation. Four calls128accepted/0
rejected; five accepted zero-CPU deltas and nominal getres1ns do not establish
free work or precision. A real color profile still rejects validation CPU
2125306ns>wall1917500ns at round1/stage1/code4. Cause unknown; clock-only calls
do not explain it. Diagnosisv2 explicitly marks unfilled C columns unavailable
(false observed); the successful other profile marks true,8NV12 outputs/
11059200B exact. No partial outputs qualified or validity relaxation.

15UUIDs11positive/4negative,11actualsource/owner/device and15outer/Activityjoins.
4rawcontracts/1caughtpanic/preparedstop/actualHOMEpause pass. Three fullstreams
still1RGB frame each thenOVERRUN2, runningHOME notsent. No geometry/sensor,
120frame/steady30fps/running-lifecycle/renderedSlint/encoder/export acceptance;
CAPTURE_SUPPORTED=false. Normalopt3 Rust library byte-identical to prioropt3,
normal C/17sharedJava exact; normal APK built neverinstalled. Full preservation,
31metadatafiles66062B copied beforeuninstall and normal SDK stop pass. Nonempty
crash buffers retain two baseline Bluetooth aborts; final only adds the second
tombstone, no new fatal signal or LocalTake entry. Initial empty-buffer analysis
assertion failed and is preserved; system timing effects not excluded.
Evidence:work/task155-camera2-clock-verification.json. Next: explicit fixture
cold/warm acquire/post-release controls at unchanged quality/FPS/clock/queues.

TASK-0155 turn139: explicit synthetic process-prewarm control (2026-11-07)

Warm mode validates one synthetic native color/rotation pass against Rust and
uses a separate temporary Tap/Hub before actual Source/time-origin creation.
Four warm preparations pass,8synthetic NV12 outputs11059200B exact and4temporary
RGB frames checked, never counted as camera frames. Actualhub empty before
start. Source worker/bindings/poll/leases/actualWatch wake are not prewarmed.
Three controls/three warms in alternating order plus warmed running-pause all
still1real frame thenOVERRUN2;6overruns afterrelease,1before(warm-b). No120frame/
steady30fps/runningHOME acceptance. Whole-first-frame CPU95.972413–136.719633ms
control vs138.758895–164.190665ms warm; clone smaller but color/other spans
not consistently smaller. TranslatedsoftwareAVD/host/reference/cache effects;
prewarm not accepted as a product performance fix.

15UUIDs7positive8negative andall15joins/devicecallbacks.4rawcontracts/1caughtpanic/
preparedstop/actualHOMEpause pass; rawpanic recordsJavaOVERRUN2, not streaming
qualification.8actual isolatedNV12 outputs11059200B exact separatefrom7sourceRGB
and8syntheticNV12/4tempRGB. Profile negative CPU1269752ns>wall1195800ns in
stage0JNI/buffer validation/round2/code4; strictguard/availabilityfalse retained,
causeunknown and earlier failures separate.3ARM64packages, intermediate/normal
notinstalled; normalRust/normalC/probeC/17sharedJava exactpriorbytes. Full
preservation/31metadatafiles73938B copiedbeforeuninstall/normalSDKstop/crash0->0.
Geometry/sensor/renderedSlint/encoder/export/physical and all prior gaps remain.
Evidence:work/task155-camera2-warm-verification.json. OverallTodo, publicgatefalse.

TASK-0155 turn140: separate C/Java native-ABI control (2026-11-07)

Same source/Java/manifest/assets/O2flags, ARM64 helper identical to previous,
x86_64 helper without ARM machinecode; actualprimaryCpuAbi verified. No Rust/
CameraCapture/device/media source.16UUIDs13positive3negative; firstARMreadiness
guard fails beforecollection (causeunknown, originalnotreplayed), later3ARM/
4x86clock calls224samples valid. All32internalC reports valid; two synthetic
kernel collections reject Java CPU>wall (ARMrotation8560067>8535200ns,
x86packing2752017>1397800ns). x86 outerJava contradiction needs noARM64C;
earlier internalC error is not identically reproduced or attributed.
128synthetic outputs exact176947200B observed,96outputs132710400B in6qualified
wholecollections; no partialoutput qualification. Different ABI machinecode,
ARMthenx86/cold/JIT/host/cache/checkJNI effects, no physical/performance ratio/
nativeSource/120frame/30fps/geometry/sensor/lifecycle/encoder/export acceptance.
All16Javaworker/Activityjoins,32metadatafiles45445B copied before2uninstalls,
4fullpreservationchecks/crash0/normalSDKstop. Existing client code unchanged,
publicgatefalse. Evidence:work/task155-camera2-abi-verification.json. Next
diagnostic fullRust x86Source route requires currently missing Androidx86std
and explicit bounded build support; independent functional work remains.

2026-11-07, turn141: full Rust Camera2 Source x86_64 diagnostic route is now
implemented, separate from the C/Java-only control. Rust1.99.1 target installed;
diagnostic switch requires Camera2SourceProbe, default ARM64 adapter unchanged.
Normal Rust/C/17shared Java byte-identical, fixture DEX/manifest/resources match
the preceding ARM64 fixture.14UUIDs11positive3negative,11source/Java/device and
14outer/Activityjoins. Both actual-frame color profiles yield16exactNV12outputs
22118400B;64clock-only samples pass, one zeroCPUspan. No physical ratio or
throughput inference from the ABI change.

Actual full Source requests deliver0/1/4frames then Timestamp, Java0/no overrun
event. Two Age rejections independently show sensor ahead of BOOTTIME by
15372260/16161160ns, exceeding the unchanged5ms future budget. Other stream
rejects Sequence5; exact subpredicate lacks the last accepted sensor snapshot.
Its Java publish gap624134600ns is a separate same-clock observation, not proof
of sensor-gap causation. No absolute Rust/Java/sensor-clock cross comparison,
anchor rebasing, frame-arrival substitution or admission relaxation. Earlier
ARM overrun/Cclock negatives remain separate; underlying cause unknown.

RunningHOME notsent/no120frame/steady30fps/renderedSlint/encoder/originaltail/
export/platform/physicalEdge/thermal acceptance. Raw720x1280 landscape product
profile and logical/physical sensor correlation gaps remain, publicgatefalse.
Full originals/settings preserved,29JSON60410B beforeuninstall, crash0->0,
normalSDK/ownADBstop; foreign host Cargo left alone. Source inputs unchanged
except two builders/new diagnostic CMake and docs. Evidence:
work/task155-camera2-x86-verification.json. Next bounded clock-state evidence
and independent functional/media work, no unchanged retry as product fix.

2026-11-07, turn142: the opt-in fixture now captures fixed primitive Clock state
before acquire/the iteration timer and after a failure has released its lease.
One record maximum, serialized only after owner join; no additional OS reads,
rebasing or policy changes. Original Clock tests plus six diagnostic tests pass;
three complete device states replay their production error and post-state exactly
on the host (20 tests in the replay run). Restoration is test-only and does not
replay Android/JNI/Source or establish a physical timing result.

Eight UUIDs: three positive/five negative, six Source/Java/device joins and eight
outer/Activity joins. Three streams deliver 2/0/1 frames then reject Age with
sensor ahead of BOOTTIME by 7,840,760/11,801,860/16,377,060 ns, beyond unchanged
5 ms. Snapshots are 1,487/1,406/1,491 bytes; accepted state/anchor stay intact.
No Sequence rejection this time; the old Sequence5 subtype is still unknown.
Running-pause instead overruns before any poll (two pending/no lease), correctly
without a clock snapshot. Raw-normal loses foreground before Source/open, cause
unknown and not retried. Prepared HOME/pause, prepared stop and 32 clock samples
pass; running HOME/120 frames/steady throughput remain open.

Normal ARM64 Rust/C and 17 shared Java classes remain identical, fixture
Java/DEX/manifest/resources match; snapshot absent from normal Rust. Both packages
pass signing/CRC/ELF/exports/dependencies/16 KiB. Full originals/settings preserved,
17 JSON files/38,440 bytes copied before uninstall, crash0 to0, normal SDK/own ADB
stop. No actual media writer/encoder or physical camera/mic. Evidence:
`work/task155-camera2-admission-verification.json`. Stop unchanged camera-clock
retries and continue the independent synthetic Source/encoder Activity-recreation
gap; geometry/sensor/actual-camera media/physical acceptance and public gate remain
open/disabled. Root timing cause and older failures are not retroactively assigned.
