This opt-in permission-free NativeActivity tests the actual Rust Android
Camera/Factory/Source/Control/Clock/Timeline, preview RGB, optional live encoder
and original encoder/store/tail/archive route. It replaces **only the Java
CameraCapture endpoint** with an explicitly synthetic implementation. The
production CameraMailbox, CameraOwnership and VideoEncoder classes are unchanged in the fixture.
The normal build must include the real CameraCapture and exclude every fixture
entry, endpoint and fault string. Build with `-VideoSourceProbe`.

The synthetic endpoint supplies four precomputed NV12 patterns, real paired
BOOTTIME scheduling and a one-outstanding-frame pull producer. This is not a
free-running Camera2 queue, real sensor, permission, hardware, throughput or
thermal test. Both AVD cameras and host audio must stay off. Fresh UUIDs, owned
AVD identity, separate package org.localtake.sourceprobe, private UUID archives
and bounded results only. Copy and byte-compare every private original, including
synthetic MP4s, before removing the owned installation. Never replay a UUID.

`record` explicitly requests 1280x720/10fps/2Mbit for the bounded contract test.
Four exact 100000-us durations must survive source lookahead, orderly stop tail,
actual codec/file joins, archive reopen and independent MediaExtractor/MediaCodec
decode with 192 YUV checks. `live` uses the existing 720p30 source factory and
small optional live profile, with an actual accepted live IDR and 320x180 RGB
preview. This does not qualify a rendered Slint view or a WebRTC peer.

`unknown`, `changed-color`, `orientation` and `future` require the expected
source fault and exact leased-packet release; no original is declared complete.
The legacy `orientation` fault reports90 with deliberately unswapped raw1280x720,
so the new exact raw/output agreement still rejects it before Start. Positive
rotated-source cases with spatial markers have their own runtime checks below;
host JNI permutation tests are not a substitute for this path.
`stop-prepared` must join without starting the producer. The global Context is
removed after encoder-worker spawn, so Camera/Factory and codec owners must
retain their captured exact Activity. None of these modes accepts the public
camera gate: CAPTURE_SUPPORTED stays false.

Positive cases prepared in turn125: `rotate-90`, `rotate-180`, `rotate-270` and
`jfif-rotate-270`. These request the same1280x720/10fps/2Mbit output; quarter turns
report raw720x1280 and180 reports raw1280x720. Raw input contains asymmetric4x4
Y/UV cells, constant on each2x2 chroma footprint. The fourth case also exercises
raw-geometry JFIF conversion before the actual production orientation JNI call.
The independent decoder maps output coordinates back to raw geometry and checks
cell centers on all three planes against its own marker/transfer calculation.
Old uniform-frame decoder overloads and their edge/stride samples remain.
PTS/durations/four-frame archive/joins and the existing4-code decoder tolerance
are unchanged. The free-space blocker was resolved by comment161. Turn128 builds
the updated SourceProbe and compiles both Java decoder consumers, then passes
all15 source cases on the owned AVD with cameras/audio off. The four new cases
store/reopen/decode16 frames with768 YUV comparisons; seven complete-original
cases total28 frames/1344 comparisons. Counts derive from the successful checker
loops, not a serialized counter. Both live cases accept IDRs/RGB and retire/join;
all15 outer workers and Activities complete. The owned installation is removed
only after all149 private originals/153868bytes are copied and byte-compared.
The product package and earlier rooms/archives/exports remain preserved; own
SDK/ADB stop normally. Evidence: `work/task155-rotation-runtime-verification.json`.
These synthetic cases do not enable public capture or qualify real Camera2,
free-running30fps,physical camera orientation,UI rendering or thermal behavior.

`jfif` supplies default Camera2 JFIF/sRGB pixels, `jfif-switch` alternates direct
BT709 limited and JFIF metadata, and `jfif-live` exercises the same conversion
with the optional live owner. `jfif-unconfirmed` must reject JFIF without the
owner's default-sRGB contract. Stored decoder expectations use an independent
double-precision reference on the original synthetic bytes. The actual optimized
C/JNI helper is included alongside production CameraMailbox/VideoEncoder;
portable Rust conversion is the host test reference. Each final case also checks
the real native YUV layout copy, six JNI buffer rejections before mutation and
acceptance of a read-only native-word LUT.

Turn122 retains the initial two JFIF failures and a separate diagnostic pair.
Unoptimized Rust conversion measured432577..525166us per720p image, followed by
the unchanged1s Clock Age rejection. The same fixed-point kernel in the existing
C/JNI helper passes all eleven final source cases. Measured JNI-inclusive C
conversion is25615..87556us in this software AVD; reliable30fps or physical
performance/thermal acceptance is not established. The final three original
cases decode12 frames with576 YUV samples; both live cases accept actual IDRs.
All24 outer workers and Activities complete. Three owned installations are
removed after copying and byte-checking209 original files/137439bytes.

The initial fixture scheduled before endpoint preparation and retained negative
originals when preparation overran that schedule. The corrected fixture sets
its schedule after Source Prepared, like the coordinator. Record uses an
explicit 10-ms sensor sampling phase after the take Start; its declared window
ends at Start+410ms and its four image durations total400ms. This accommodates
bounded anchor uncertainty without moving production timestamps or changing
any clock/age/future/gap/start limit. Early orientation failure does not require
installing an observer on an already ended source. Both original UUID sets and
their private files must be retained; the fixed fixture never replays an ID.

The `recreate-prepared`, `recreate-running`, `recreate-stopped` and
`recreate-live` modes now call actual Activity.recreate once, restoring UUID and
generation through an Android Bundle. The synthetic endpoint uses the actual
Java CameraOwnership policy and mirrors its create/resume/pause/destroy hooks.
An exact joined owner retires its Java slot; the actual Rust Source then retires
its callback slot. Old Java/native/outer-worker completion precedes generation2
creation in the same process. Readiness observes resumed authority before spawn.

Prepared lifecycle interruption ends with Lifecycle7 and zero media. The running
case observes four Source images but stores only the three durations confirmed
by lookahead: Partial, three frames/300000us. The lifecycle error does not call
the orderly nominal last-tail path. Independent MediaExtractor/MediaCodec checks
all three relative PTS and144YUV samples. Confirmed Stop first joins the orderly
Source tail, then enqueues Stop behind its four images: Saved4/400000us survives
actual Activity recreation. All replacement original generations independently
save/decode four images. Both live generations admit an actual IDR, then close
their source/live owners and preview observers. This is not simultaneous original
and live coverage or a rendered Slint/network-peer test.

At generation2 Prepared, a feature-only inspector reads the actual Rust callback
registry's already-bound current Control. Java invokes the registered native
callback with four stale/mixed old tuples; the current wake generation stays
exact. One valid tuple then increments it once. No lock spans JNI or notification,
no producer runs during the comparison, and Clock admission is unchanged. Old
preview/live taps cannot repopulate their retired destinations. Java receipts
confirm the original source thread, one actual join/retirement, no invalid or
outstanding release. The prepared case has no StartedTake, so its late-Start
predicate is not counted as an executed late-Start call; late original input is
actually rejected in every original case.

Current report: `work/task155-source-recreate-verification.json`. Four fresh
recreation requests/eight generations and all15 legacy Source cases pass; two
encoder consumer requests also pass after extending the shared stored-file
decoder's bounded expected count to1..4. Three decoder byte-test groups pass.
Total21UUIDs/25Activity+outer-worker joins,23actualRustSource joins. Thirteen
stored MP4s independently decode51frames/2448YUV samples, directnormal4/192 more.
All274privatefiles/279122bytes copied/byte-compared before both uninstalls.
Normal Rust/C,31normalJava classes and DEX/manifest/resources match the prior
build; normal never installed, fixture callback/class strings absent normally.

Crash buffers are not empty: baseline and final contain the same8902bytes of
system-process-death messages already recorded before the first fixture install,
with no LocalTake package/fixture PID or new buffer entry. Root cause remains
unknown. Initial checker assumed empty buffers; script/log preserved and corrected
to exact before/after comparison. Initial compile mismatch between bounded u64
worker count and u32 segment receipt is also preserved with all628 inputs.
No product queue/clock/quality/FPS/geometry/lease rule or public gate changed.

Turn145 adds `recreate-original-control` and `recreate-combined`. A single real
Source observes40 controlled720p10 images. The combined fixture wraps the same
`live_camera::Views` used by MediaRecorder, with the independent original owner,
small optional live owner and RGB preview. Source-thread fixture actions disable
preview for images12..14 while live stays active, restore it at15, disable live
for18..20 while preview continues, then enable revision3 at21. Before its first
current frame, an old revision1 bound tap produces no preview/input activation.
Both generations accept two actual live IDRs and join six exact Java codecs,
including prime/reopen and live reset. This exercises Views, not MediaRecorder's
state machine, rendered Slint, actual Camera2 or a network peer.

Both generations match the original-only control segment by segment, byte for
byte and in relative Source time. Lifecycle interruption after40 observations
preserves39 confirmed durations/3900000us as Partial, split20+19. The replacement
joins the orderly tail and saves40/4000000us, split20+20. Every segment is decoded
independently with exact relative PTS, first key and48 YUV samples/image. The
test respects the existing2s key/segment policy; its bounded cycle decoder uses
the correct global four-color offset for each segment. Absolute Source times
from different prepared plans are not compared for equality.

All six recreation requests/twelve generations pass. Fourteen of15 legacy
Source cases and both encoder consumers pass. The separate legacy live UUID
fails after13 logged Direct conversions: sequence14 has Observation with a
5343600ns read bracket over unchanged5000000ns; the cause of the wide bracket
is unknown. Its later fixture Timeout exposes a wait that ignores SourceEnded
once it is waiting for live status. Both codecs close, with no post-prime input;
no live IDR or unrecorded Java Source lease/watch counters are claimed for it.
An earlier original-control UUID separately fails with pre-start Timestamp and
zero frames; exact subtype/cause remain unknown. Both original failures remain,
without UUID replay. Rejected-anchor logging now also compiles in SourceProbe,
using the existing reading and unchanged Clock policy.

Total24 UUIDs:22 pass/two fail,30 Activity/outer-worker completions,28 Source
joins including the legacy error Drop path.64 Source-fixture codec close
receipts have exact owner/Activity and equal output/release counts.21 MP4s
independently decode209 frames/10032 YUV samples; direct normal adds4/192.
269 Source observations come from positive receipts only; the failed live's
13 logged conversions are separate. All366 private files/2102088bytes across
three owned installations are copied/byte-compared before removal and rehashed.
The confirmed Source copy alone is339 files/2079246bytes, close to its2MiB
collection budget; use a separate installation for additional cases.

Eight successful builds retain preliminary/final/diagnostic inputs and proofs.
The immutable preliminary inputs plus small overlays reconstruct all629 current
inputs. A static segment-check correction and a proof-summary EEXIST recovery
retain their originals; neither is a package-build failure. Final three APKs
pass signing/CRC/ELF/exports/dependencies/16KiB. Normal C/31Java/DEX/manifest/
resources match the previous turn; normal Rust is51329352bytes/SHA979d6739...
and differs from2ec3f864..., so normal Rust byteidentity is not claimed. Normal
never installed. Three final decoder byte groups pass; generic Rust suites not
repeated.

Product/settings preservation passes before first install, before confirmed
install and finally. This run's crash buffer is177bytes of a Bluetooth abort
already captured before fixtures, identical before/after; rootcause unknown,
no LocalTake package/fixture PID or new entry. This differs from turn144's
8902byte system-process-death buffer. Own SDK/ADB stop normally; no global host
idle claim. Current report: `work/task155-source-combined-verification.json`.
Overall Todo. Next fix the fixture's SourceEnded/live-status wait with a
deterministic failure, then optional-live codec failure isolation while original
and preview continue. Public capture stays disabled; actual platform/media/
Camera2/physicalEdge/Apple/thermal/web-storage acceptance remains open.

Turn146 corrects both live-status waits to observe SourceEnded as well as camera
status. Source errors retain their actual payload; an orderly end before live
activation is an input failure and a closed watch is a thread failure. Frame
waits also preserve the Source error, with an already ended Source taking
priority. No production Source, clock, codec or admission policy changes.

`live-source-error` holds the real optional live owner without giving it frames,
so no codec or IDR is claimed. After twelve real Source images and RGB preview,
the shared wait first observes Running/inactive and synchronously triggers a
fixture-only Java mailbox failure9. The actual Source publishes Ended(error9);
the wait returns that error in62560us in this run, rather than its10s deadline.
Source close returns the same error, twelve leases balance, the registry retires,
both workers join and an old preview tap cannot repaint. Legacy completion now
also serializes Source stats and ownership, including failure paths.

`recreate-combined-live-error` uses the existing combined phase controller. Its
generation1 Java endpoint deliberately rejects the third live-open attempt,
before allocating a codec, on the second consent epoch. The receipt records
the real optional owner, profile640x360/15fps/750000bps, live attempt3, Source
identity and the still-open original codec. The first epoch's two actual codecs
already closed with equal output/release counts. The failed optional worker is
joined at Source image30 while Source/original remain running and RGB preview
is present; ten further images still arrive. This proves open-failure isolation,
not an encode/drain error after allocating a replacement codec.

Actual Activity.recreate then interrupts the Source with Lifecycle7:39 original
durations/3.9s Partial, split20+19. The replacement has no injection, accepts both
live IDR epochs and saves40/4s, split20+20. Both archives independently decode
and match fresh original-only control in every segment byte and relative time.
Generation1 closes four actual codecs, generation2 six; no fictitious close is
claimed for the rejected allocation. Preview/consent/stale callbacks and taps
retain their prior checks. The same Views are used, not the MediaRecorder state
machine, rendered Slint, actual Camera2 or network peers.

An initial control launch UUID8ffa1aa9-3ef9-4345-84fd-c31f228230ac never supplies
an app receipt. Android exit-info records PID4157 INITIALIZATION FAILURE/start
timeout, before application attachment. Its request, original45s collector
deadline and system logs remain; no Source/codec/join/media result is invented.
Root cause is unknown. A later fresh control starts only after the normal build
finishes; this does not retrospectively explain the initial failure or the two
older failures from turn145. Report: `work/task155-live-failure-verification.json`.


Turn147 adds a source-feature-only checkpoint inside the existing Rust JNI
with_release protection of a real live MediaCodec Output, plus a checkpoint
immediately after its actual Java release and before Codec.close. Production
Java VideoEncoder is unchanged; the Rust additions are three blocks guarded by
android-video-source-probe. Removing exactly those blocks reconstructs the
entire previous encoder source. They are absent from normal/EncoderProbe builds.

recreate-combined-live-encode-error injects a Java exception during JNI output
processing, not an internal MediaCodec/hardware fault or EOS-drain failure.
Generation1 witnesses a real second-epoch live IDR at Source image26. At released
image27, exact codec ordinal6/owner56 has4 inputs,
5 outputs and4 releases, with one nonconfig/nonEOS output lease
held (size1125, flags0, closed=false). After the exception, the
unchanged release protection clears JNI and releases that exact output. The
separate receipt confirms5 outputs/5 releases while closed=false;
the later exact codec-close receipt has the same counts/owner. Close-time cleanup
is therefore not substituted for the earlier required release.

The failed live worker joins at image30; ten further Source images
arrive. RGB preview advances from6171044us to7171044us
after that join, proving a fresh preview rather than a merely retained image.
Actual recreation later interrupts Source with Lifecycle7, retaining39 original
durations/3.9s Partial (20+19). Healthy replacement accepts both live IDR epochs
and saves40/4s (20+20). All original segment bytes/relative times match control:
current generation1 and rehashed previously decoded turn146 generation2. The
historical reference is not counted as a new decoder run. Both new generations
and the changed-controller open-error/healthy-live regressions pass.

The current original-control generation2 instead fails with Input, no Java
capture stats/ownership and zero post-prime codec inputs. Early pause/destroy,
two actual codec closes and outer-worker/Activity completion are recorded. Cause
is unknown; resource-manager messages are observed but not established as cause.
Generation1 control passes. The failed UUID is retained and never replayed.
Four requests total: three successful/one failed, seven positive generations,
eight outer-worker/Activity completions, seven Source joins confirmed from
positive receipts,30 actual codec closes. No unrecorded Source join is claimed
for the failed generation.253 positive Source observations;10 current MP4s decode
197frames/9456YUV checks. Three actual stale-callback tests retain four rejected
tuples and one valid wake each.128 private files/2268822bytes copied/byte-compared
before two uninstalls, rehashed; individual copies1357358/911464bytes each fit2MiB.

Three successful ARM64 builds retain preliminary Source/normal/final Source and
629-input snapshots. Static review adds the preview-time advance check before
any device request. Only the uncompiled fixture Graph differs between normal
and final Source snapshots; three docs change after compilation. Normal C,
31Java, DEX/manifest/resources match the prior build, fixture strings/classes
absent; normal never installed. Normal Rust is51329352bytes/SHAfd6e3e671c6582043a906b2a6ea60ec9f7f84673e8d894e062dd5ef3b4efe7da,
different from979d6739..., so binaryidentity/cause is not asserted. Source13shared
Java and DecoderCheck match; unchanged consumer/generic suites are not rerun.

Product originals/settings survive all three full SHA checkpoints, first tries;
product never started/updated. All three crash buffers are empty in this run,
independently measured rather than inherited from earlier Bluetooth/system-death
findings. Own emulator/exactADB stop normally, SDK processes/ports empty; no
foreign process stopped or global idle claim. Report:
work/task155-live-encode-failure-verification.json. Public capture stays disabled,
clock/quality/FPS/geometry/lease/queue/segment policies unchanged. Actual
MediaRecorder state machine, rendered Slint, Camera2, network peers, physical/
Apple/platform/thermal/web-storage acceptance remains open. Overall Todo.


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


2026-11-08 / TASK-0155 turn156: export actual interrupted Android fixture prefixes on Windows.
The real Archive::export_recording / recording_export CLI now has a bounded
receipt-driven check in scripts/native-aborted-export-check.mjs. It requires a
pinned JSON config (binary, independent parser bundle, active-abort checkpoint,
process-absence receipt and copied-private-files manifest); a fresh work/ directory
prevents blind replay. It copies only synthetic archives into new mirrors and
preserves every captured input. It creates durable intents for first/repeat CLI
invocations; no emulator, product, UI, server or sensor is started.

Two genuine interrupted-source cases from turn155 pass, each through first export
and a second CLI process to the same target:
- c4ea1634-7a80-4c93-a2b1-54aa7423b7cb / recording26a05660-4e9a-4645-85e0-062d86065fe9:
  source12files327370B, one confirmed20-frame/2s prefix, one uncommitted MP4 plus
  pending journal, no completion. This case had failed G2 before Worker allocation.
- 69089670-bd28-4e5d-8ffd-ec313cda7505 / recording5aab8fc2-8561-49b5-8810-64e93b6b0c04:
  source25files782696B includes the other Saved40-frame take. Only the explicitly
  selected old interrupted recording is exported; the sibling remains untouched.

Each export contains one20-packet AVC MP4/2s, five byte-exact known metadata copies,
video timeline and final recording manifest. All output hashes verified. Independent
pinned Mediabunny1.60.0 compares every encoded packet SHA/size/PTS/duration/key and
AVCC codec/geometry/configuration hash to the corresponding committed source.
No new pixel decode; these original prefixes were independently decoded in155.
No uncommitted media, pending journals, locks, sequence reservations or sibling
metadata is copied as original metadata/media into the package. Two empty export
locks are the exporter's own output locks, not copied source locks.

All37sourcefiles1110066B retain exact bytes, mode bits and mtimeNs, including
uncommitted MP4s and journals. Missing completion stays absent; no recovery,
promotion, completion fabrication, cleanup, retirement or transfer ACK. First/
repeat directory, fingerprint, manifest, every output byte and mtime are identical.
Total20packagefiles417748B:2media+10metadata+2timelines+2manifests+4ownemptylocks.
JSON sourceComplete=false,uncommittedCopied=false,retirementAllowed=false and
sessionMembershipVerified=false despite metadataVerified=true.

One successful current native-core Windows CLI build, offline/locked/jobs2, Rust
1.99.1/dev assertions, original feature only. Executable2694144B and parser1479828B
are copied/hash-pinned, not mutable Cargo target evidence. New JS harness only,
no Rust/product/Clock/queue/codec/lease/segment algorithm change.634source inputs
reconstructed via4small copies; docs appended after the run. Generic suites and
prior Android/process-abort/encoder probes are not repeated. Normal152client and
installed product not rebuilt/installed/started. No current on-device preservation
scan or crash-buffer collection; prior155 device evidence remains prior evidence.
Task-specific process/SDK port checks empty; an unrelated/new Cargo observation
is recorded and left untouched, no global quiet claim. Protected files and old
evidence rehashed. No attachments/uploads/commits/deployment/cache deletion/move.

This verifies the Windows API/CLI handling Android-produced synthetic interrupted
files, not actual Android export/SAF or the Slint UI on this exact source, export
process interruption or power loss. Next exercise the existing actual Slint
recording-export callback/owned file job on a fresh mirror with Missing completion,
uncommitted tail and Saved sibling; verify exact selected IDs, partial summary,
source preservation and real join/lease release. OverallTodo; earlier capture/Clock/
physical Edge/thermal/Apple/mixed-session/platform/Web gaps remain separate.
Evidence work/task155-aborted-export-{verification,check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn157: Slint export of an actual synthetic interrupted archive.
New example apps/native/examples/aborted_export_ui_smoke.rs uses the actual
StudioWindow choose-archive and recording-export callbacks, offline core actor,
and existing owned file operation on a fresh copy of turn155 fixture69089670.
No sensor, product profile, room/peer connection or actual folder picker opens.
Build only this example with cargo build -p localtake-native --example
aborted_export_ui_smoke --offline --locked -j 2. Its private JSON config specifies
the fresh owned work/ root, exact recordingId/participantId/siblingRecordingId,
syntheticOnly=true and expectedManifestPath from the pinned prior CLI result.
The bounded preparation/runner/checker and exact config are saved under
work/task155-aborted-export-ui-*. It never reuses a prior attempt directory.

Current successful UI process invokes export twice. Exact old recording5aab8fc2
and participant2639cf42 are selected explicitly after the placeholder survives UI
events; the separate Saved40 recordingabf5e9a3 remains outside the export. Catalog
completion stays Missing for the old take and SourcesSaved for its sibling. UI
renders a partial participant scope, three notices/unsecured remainders, five
known metadata copies, unfinished media excluded and originals retained. One
20-frame/2s AVC MP4 plus five metadata files, timeline, final manifest and two
own empty export locks:10files208874B. All package hashes/bytes match the turn156
CLI package/fingerprint e4fb15bf7c2ad701c1189d5e28d3c4769e62b00bcdfc33754d4b1ae562793987.
First/repeat output directory, every package byte and mtime are identical.

All25sourcefiles782696B and the captured inputs retain bytes/mode bits/mtimeNs,
including pending journal, uncommitted MP4 and Saved sibling. Completion is not
created; sourceComplete/uncommittedCopied/retirementAllowed/sessionMembershipVerified
remain false while metadataVerified=true. Independent pinned Mediabunny1.60.0
compares20encoded packet hashes/sizes/PTS/durations/key flags and AVCC configuration
against the committed source and prior CLI proof. No new pixel decoding. Completed
state is published by the existing production file owner only after its real join.
The fixture explicitly joins the actual controller thread before saving success;
archive/profile leases are then reacquired and the catalog checked again.

Retained attempts: one preparation path error before source copy/child intent,
and one actual UI process failure when the fixture tried to read Windows' locked
empty archive.lock. The outer60s watchdog ended that own failed process; no join
is claimed for it. Its25sourcefiles and already committed10file export package
are independently verified afterward. The corrected inventory accounts for empty
files by zero length plus metadata while the actor holds its byte-range lock;
after join Node reads the complete inventory, including all lockfiles. A fixture
panic now exits101 promptly. No production lock/export rule was changed.

The initial rustfmt invocation recursively formatted10existing source files.
Each change was reproduced as rustfmt(the immutable original), saved for audit,
and restored byte-exactly before frozen builds. All634prior source contents match.
Three successful example build invocations: initial unfrozen attempt (never run),
a cached build after restoration (used by the failed UI attempt), and current
corrected rebuild (used by the successful UI attempt); zero compiler failures.
635source-input inventory, two small reconstruction copies per frozen snapshot;
no claim that every inventory path is compiled on Windows. Two immutable exe
snapshots preserve failed/current runtime binaries, no mutable target pin.

Task-specific UI/export/SDK process and port observations are empty at completion.
No SDK/device scan or crash buffer this turn; prior155 device/Bluetooth evidence
remains prior. Protected files/old product APK/previous evidence are rehashed.
No generic suites, old camera/Clock/encoder/process-kill probes, normal client or
Android builds/installs, uploads, attachments, commits or cache deletion/move.
This is Windows Slint export of Android-produced synthetic files; actual Android
SAF/export, interruption during export, power loss, sensor admission and wider
platform/physical Edge/thermal/Apple/mixed-session/Web gaps remain open. OverallTodo.
Next: bounded deterministic interruption of an owned recording-export subprocess
after a published output but before its final manifest, then a fresh-process retry
and repeat on this synthetic partial input; preserve source and unfinished target.
Use an observable progress checkpoint, exact own process guard and actual exit,
not a timing guess. No change to production atomicity/lease/capture gates.
Evidence work/task155-aborted-export-ui-{verification,recorded-check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn158: guarded process interruption after real media publication.
New bounded packages/native-core/examples/recording_export_checkpoint.rs pauses
at the actual Archive::export_recording MediaPublished callback. Its originals
feature requirement is registered explicitly in native-core/Cargo.toml; no new
dependency or production export/Clock/queue/lease/codec rule. The fixture requires
a fresh synthetic work/export-abort-<uuid>/source and empty destination, emits a
small fsynced checkpoint plus stdout, and has a30s hold limit that fails rather
than continuing normally. Current source-input inventory636 is reconstructed
with3small copies; it includes paths not compiled on Windows.

One successful current case, fresh copy of captured155 fixture69089670 with old
recording5aab8fc2/participant2639cf42 Missing+pending and Saved40 siblingabf5e9a3.
At checkpoint exactly one published AVC MP4/200839B plus two empty export locks;
no video timeline, copied metadata or final recording manifest yet. Parent
verifies all25sourcefiles782696B and the three-file destination before termination.
The Windows guard checks binary SHA/size/path, exact child/parent PID, CIM creation
text, .NET start ticks and full command line against the original observation,
checkpoint PID/source/destination/IDs/stage/hash, media SHA/size/mtimeNs and absent
final manifest. It terminates only that retained process handle.

PID12956 actually exited; WaitForExit and PID absence plus Node child close prove
exit. Node reports4294967295/signalnull; .NET ExitCode is unavailable/null, not
invented. No normal joins claimed. Source and three published files remain byte/
mode/mtimeNs exact after exit. Two new normal CLI processes retry then repeat.
The pre-kill media and locks retain every byte and mtime; no extra package or
media duplicates. Final10files208874B match all156/157package hashes and manifest
fingerprint e4fb15bf7c2ad701c1189d5e28d3c4769e62b00bcdfc33754d4b1ae562793987.
Whole package remains byte/mtime exact on repeat. Missing completion, pending
journal, uncommitted MP4 and Saved sibling remain unchanged. sourceComplete,
uncommittedCopied,retirementAllowed,sessionMembershipVerified remain false while
metadataVerified=true. Independent pinned Mediabunny1.60.0 verifies20encoded
packet hashes/sizes/PTS/duration/key flags/AVCC versus confirmed source and prior
CLI proof; no new pixel decode. No UI, Android exporter/SAF, sensor or product run.

Two failed guard attempts remain separate, not interruption successes. First
GetFullPath call parsed the -replace operands as method arguments; Observe failed
before host termination. Second guard refused creationTimeUtc because default
PowerShell ConvertFrom-Json converts ISO strings to DateTime. Corrected read uses
-DateKind String and retains exact strict identity comparisons; read-only actual
normalizer/JSON-type/media-nanosecond checks pass. Both old fixture processes
exited101 at their bound without host termination. First final child stdout/
stderr were not retained; checkpoint and exit receipt are retained. Second final
stdout/stderr are retained. All75copied sourcefiles2348088B across the three cases
and the captured input remain unchanged; both failed partial three-file outputs
are independently verified. AllRecordedEvidence/current contracts true; all
attempted scenario contracts false because the two unexpected guard failures
are not reclassified. Original and both corrected guards/configs remain pinned.

One successful current Windows native-core build of normal CLI plus checkpoint
example, offline/locked/jobs2/Rust1.99.1,19.69s. Normal CLI executable2694144B/SHA
1329d6484617057880ac43db647a12583e122cc43a36ebee5b5aadcab094509d is byte-identical
to156; checkpoint2657792B/SHAe626739fe569c93179acc53805e43496f19006f24f497209c5bd6ad4bde67f52.
Both immutable copies, no mutable target pin. No compiler failure. Cargo stderr
retains two cached warnings (server fetch_update deprecation and unused lifecycle
subscribe); no server or generic suites started. Normal client/Android not built
or installed. Final task-specific export/SDK process/port observations empty;
a new unrelated Cargo process is observed and left untouched, no global idle claim.
Protected files and previous evidence rehashed; no SDK/device preservation/crash
buffer scan this turn, prior155 device/Bluetooth evidence remains prior. No
attachments/uploads/commits/deployment/cache deletion/move or foreign stops.

This proves interruption between completed media publication and final manifest,
not kill inside write/fsync/rename or power loss. Next use a fresh case at actual
ManifestSynced, preserving the orphaned temporary final-manifest bytes after kill,
then retry/repeat without promoting that orphan or overwriting earlier files.
Pin the exact orphan inventory separately from final package files; do not delete
it to make a fixed file count pass. Earlier sensor/SourceClock/physical Edge/heat/
Apple/platform/mixed-session/Web gaps remain open; CAPTURE_SUPPORTED=false.
OverallTodo. Evidence work/task155-export-abort-{verification,recorded-check,
supplement,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn159: actual ManifestSynced interruption with retained temporary manifest.
The existing recording_export_checkpoint example now selects an explicit real
MediaPublished or ManifestSynced callback (default MediaPublished; sixth argument
ManifestSynced for this run). The same30s bounded hold fails rather than returning
normally. Production original/export/codec/Clock/queue/lease rules and Cargo.lock
are unchanged. Current636source-input inventory frozen before build, reconstructed
with2small copies; not every inventory path is compiled on Windows.

Current successful synthetic case: fresh copy of155 fixture69089670 with old
Missing/pending recording5aab8fc2, participant2639cf42 and Saved40 siblingabf5e9a3.
At the real ManifestSynced callback the exporter has written/synced/hashed its
temporary final manifest and has not published recording-export.json. Parent
observes9published files204376B and one4498B .pending-media-export-* candidate.
Its exact bytes/SHA/parsed body match the prior final manifest, with unchanged
partial/source flags; one captured name only, no broad ignore of arbitrary files.

The guard retains exact binary/PID/parent/creation-text/startticks/commandline/
checkpoint/media checks and additionally hashes the held temporary manifest,
checks its path/size/mtimeNs and expected manifest SHA, then terminates only the
observed process handle. Actual exit/PID absence/Node child close confirmed. No
normal joins claimed. After exit all25sourcefiles782696B,9published outputs and
the candidate retain exact bytes/mode/mtimeNs. Candidate file identity also stays
unchanged. Two new CLI processes retry and repeat: final10file208874B package
exactly matches156/157/158 hashes/fingerprint, plus the same separate4498B orphan.
Destination11files213372B, no extra media/metadata/package duplicates. Whole
destination remains byte/mode/mtime exact on repeat. Stable different NTFS file
IDs prove final manifest and retained orphan are different files; the candidate
is not renamed, adopted or deleted to obtain a fixed ten-file count.

Completion remains Missing; uncommitted MP4, pending journal and Saved sibling
unchanged. sourceComplete/uncommittedCopied/retirementAllowed/sessionMembershipVerified
remain false while metadataVerified=true. Independent pinned Mediabunny1.60.0
compares20encoded AVC packet hashes/sizes/PTS/durations/key flags and AVCC with
the committed source and prior CLI proof; no new pixel decode.

Retained failures: a generated guard failed static parsing before any runtime
config/copy/child because JS replacement-string dollar-apostrophe expanded a
suffix; fixed function replacement, invalid script retained. First actual guard
then refused to hash the writer-held temporary manifest using Get-FileHash's
incompatible default sharing. No host stop occurred; fixture self-exited101 at
its bound. Normal panic unwinding removed that temporary candidate, not an agent
cleanup; its4498B snapshot is retained and all9published files/source remain exact.
Corrected guard opens read-only with ReadWrite|Delete sharing and hashes the full
stream. An actual owned writer/reader check reproduces default denial and proves
the corrected shared reader's SHA, without weakening hash/identity checks.
Two checkpoint processes total, one guarded termination, one failed self exit,
two successful fresh CLI exports; one static failure. AllRecordedEvidence/current
contracts true; allAttemptedScenarioContractsPassed false. No failed root replay.

One successful current core CLI/checkpoint Windows build, offline/locked/jobs2/
Rust1.99.1,19.38s; zero compiler failures,2cachedstderr warnings retained. Normal
CLI2694144B/SHA1329d6484617057880ac43db647a12583e122cc43a36ebee5b5aadcab094509d
identical156. Checkpoint2659328B/SHA152e7163e512e59241e3fa1050731e230340c57a21b0466ac3d2ca6466ece535.
Both immutable snapshots; no mutable target pin. No generic suites or previous
Clock/camera/encoder/abort probes, Slint UI, actual Android export/SAF, sensor,
product, server, normal client or Android builds/installs. Final task-specific
export/SDK processes/ports empty. New Cargo observed and left untouched; no global
idle claim. Protected files, prior evidence and local old product APK rehashed.
No fresh device inventory/crash buffer; prior155 device/Bluetooth evidence stays
prior. No attachments/uploads/commits/deployment/cache deletion/move/foreign stops.

This is Windows interruption after completed manifest write/sync/hash and before
publication; no kill within write/fsync/rename or power-loss guarantee. Next actual
Slint recording-export callback/owned actor on a fresh source+destination copy
containing this verified package and the separately pinned orphan. Require exact
11file inventory and original orphan name/hash/ID scope, preserve it through two UI
exports and actual join/lease release; do not mutate this saved proof. UI must
continue to render participant partial/unsecured scope and avoid false completion.
Wider sensor/SourceClock/physical Edge/thermal/Apple/platform/mixed/Web gaps stay
open; CAPTURE_SUPPORTED=false. OverallTodo. Authoritative runtime config
work/task155-manifest-abort-shared-config.json; evidence work/task155-manifest-abort-
{verification,recorded-check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn160: actual Slint export retains the exact ManifestSynced orphan.
The existing aborted_export_ui_smoke example has an explicit restoredDestination
mode. A fresh copy of159's successful25file782696B source and11file213372B
destination is used; the saved159 proof remains unchanged. Initial exact file
allowlist:10normal208874B package files plus the specifically pinned4498B
.pending-media-export-0VxlAR file. No wildcard exemption, deletion, adoption or
promotion of that orphan. The original empty-destination mode is retained; its
older157 runtime evidence is not presented as a new run.

One actual Windows Slint process invokes the real recording-export callback
twice through the offline core actor and owned file worker. Placeholder remains
unselected until explicit old recording5aab8fc2/participant2639cf42 selection;
Saved40 siblingabf5e9a3 stays separate. UI shows participant partial/unsecured
scope,3warnings or uncommitted remnants,5known metadata files and no retirement
permission. Old source completion stays Missing; pending journal and uncommitted
MP4 remain. sourceComplete/sessionMembershipVerified/uncommittedCopied/
retirementAllowed remain false, metadataVerified=true. One committed20frame/2s
AVC file200839B is included.

Rust compares every source and destination byte, readonly flag and modified time
after each callback. Parent independently reads all files after actual controller
join and compares hashes, bytes, mode bits and nanosecond mtimes to the clone's
own pre-run baseline. NTFS identities of the orphan and final manifest are stable
and different before versus after both callbacks. Original159 source/destination
and their two manifest file IDs also remain unchanged. Copy timestamps are not
assumed equal to original timestamps. Independent pinned Mediabunny1.60.0 checks
20encoded packet hashes/sizes/PTS/durations/key flags and AVCC against source and
156/159 proofs; no new pixel decode. Profile/archive leases are retained while
the actor lives and both are actually reacquired after its real thread join.

One current offline/locked/jobs2 Windows example build with Rust1.99.1,1m26s;
zero compiler errors or warning lines in current logs.636inputs frozen before
build,2reconstruction copies; inventory is a superset, not all paths compile on
Windows. Immutable example58496000B/SHA29b05365b0ea56a9e89437eb9ceda5a695aade09ef2160afb486a533f3e11f8d.
One UI process,2callbacks,exit0; no preparation/build/runtime failure this turn.
Only this example and3documentation appends changed; production Rust/algorithms,
Cargo manifests and lock unchanged. No normal-client/Android build/install, SDK,
sensor, device, product, room, server, peer, network or picker run. Final task
process/SDK/port observations empty; observed unrelated Cargo left untouched. No
global idle claim or fresh device/crash-buffer evidence;155 device/Bluetooth
checks stay prior. Protected files, old product APK and declared prior evidence
checked. No attachments/uploads/commits/deployments/cache cleanup/foreign stops.

This verifies UI re-export of an already published package with a retained orphan.
Next distinct case: actual UI publishes a missing final manifest directly from a
fresh reconstruction of159's recorded pre-publication state (9published normal
files204376B plus the4498B orphan), without a CLI retry first. Copy only the pinned
checkpoint-state files into a fresh destination; do not remove anything from
current evidence. Explicitly report reconstruction rather than a new process
termination. Require exact initial10files208874B, final11files213372B, preserved
nine published files/orphan/source, new separate final file, repeat and actual
join/lease release. Android/SAF, sensor/SourceClock admission, physical Edge/thermal,
Apple/platform/mixed/Web gaps and kill within write/fsync/rename or power loss
remain separate. CAPTURE_SUPPORTED=false. OverallTodo. Evidence:
work/task155-orphan-ui-{verification,recorded-check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn161: actual UI publishes the missing final manifest from recorded checkpoint state.
The same bounded Slint example now has an explicit pendingManifest mode. It
reconstructs159's recorded ManifestSynced state on fresh copies:25sourcefiles
782696B,9published outputs204376B and the named4498B orphan, with no final
recording-export.json. Exact initial10file208874B allowlist matches159 checkpoint
pins, including hashes/modes/mtimeNs at origin. The subset is copied; no file is
removed from159/160 evidence. This is reconstruction, not a new process kill.

Without a CLI retry, the first real StudioWindow recording-export callback goes
through the offline actor/owned file worker and creates only the missing4498B
final manifest. Initial nine files, orphan and whole source remain unchanged.
Before the second callback, fixture writes/syncs a first-result receipt and
waits in its bounded event loop. Parent independently reads all11destination
files213372B, checks hashes/bytes/mode/mtimeNs and different final/orphan NTFS IDs,
then atomically publishes the acknowledgement. Only then does the fixture invoke
the real second callback. Entire destination, including both file identities,
remains identical to that first observation. Source checked inside Rust after
each callback; parent reads the complete source after actual actor join to avoid
reading its held archive byte-range lock. Archive/profile are actually reopened.

Explicit old recording5aab8fc2/participant2639cf42 selection, initially blank
placeholder and separate Saved40 siblingabf5e9a3 are checked. UI remains a
participant partial export with3warnings/uncommitted remnants and5known metadata
files. Source stays Missing; pending/uncommitted media retained. Manifest flags
sourceComplete/sessionMembershipVerified/uncommittedCopied/retirementAllowed are
false, metadataVerified=true. Normal10file208874B package matches156/159 exactly.
Independent pinned Mediabunny1.60.0 checks20AVC packets and AVCC against source
and earlier proof; no new pixel decode. Origin159 source/destination and both
manifest IDs,160 proof and protected files remain unchanged.

One Windows example build, offline/locked/jobs2/Rust1.99.1,1m16s; no current
compiler errors or warnings.636inputs frozen beforehand with2reconstruction
copies; inventory is a superset, not every path compiles on Windows. Immutable
example58542080B/SHAdb4d238ac10ceca14cb449dc710cac25d91b2e1531c2a70f0f1c8aed093e6e3b.
One UI process/two callbacks/exit0, no build/preparation/UI/observer failure. An
initial orchestration-JS syntax error occurred before any nested tool/action and
is recorded separately. Only this example and3documentation appends changed.
Production Rust/Cargo/lock and policies unchanged; old empty/existing-final UI
modes not rerun. No normal-client/Android build/install, SDK/device/sensor, room,
server, peer, network or picker run. Final task processes/SDK ports empty; no
global idle claim, cache cleanup, foreign stops, uploads, attachments or commits.
No fresh on-device inventory/crash scan;155 device/Bluetooth evidence stays prior.

Next use the existing Android document ZIP path (ExportZip/DocumentExport and
provider harness) with this synthetic partial11file package. First establish its
Java ZIP compatibility and exact contents/source preservation, then an isolated
owned-emulator document-provider copy/readback/resume. A confirmed ZIP is a backup
receipt, not proof of complete media/session coverage: retain the manifest's
partial flags and explicitly account for the extra orphan, without deletion or
media promotion. Reuse existing budgets/guards and obtain fresh device-preservation
/crash baselines before any Android run; never update/start the old product. No
Android/SAF verification of this exact case yet. Direct SAF archives, actual
sensors/SourceClock admission, physical Edge/thermal, Apple/platform/mixed/Web and
kill within write/fsync/rename or power loss remain separate. CAPTURE_SUPPORTED=false.
OverallTodo. work/task155-pending-manifest-ui-{verification,recorded-check,final-rehash,next-work}.json.
