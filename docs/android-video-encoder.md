
## Exact profile rejection and preparation completion, TASK-0155 /444

The shared Java open path now returns null only for confirmed exact-profile
unavailability. A named component that is not an encoder or cannot support the
exact format is released before null is returned. Operational selection,
creation, capability-query, configuration and release exceptions still fail
through JNI. The Rust boundary turns null without a pending exception into
`AndroidProfile { width, height, fps, bitrate }`; it retains operational JNI
errors as such. Baseline/CBR/SDR settings and requested quality are unchanged.

The normal A4 run exposed a separate preparation race: a watch receiver saw
Finalizing before the worker had published its final profile error. It returned
a generic State error. The video preparation waiter now waits through both
Preparing and Finalizing and reads the resulting status guard, preserving the
terminal cause. Prepared succeeds; a terminal state without a cause and a lost
channel remain distinct failures. Audio and resource cleanup/join behavior are
unchanged. Two deterministic watch-channel tests cover those transitions.

Normal A5 now visibly retains the exact rejection after cleanup:
720×1280,30 fps,20000000 bit/s, with a prompt to choose another quality.
No media is saved and no fallback is applied. The unchanged production Java
classes are byte-identical in A4/A5. Eight permission-free SDK app_process cases
pass: unsupported20-Mbit/s auto selection in both orientations, exact software
selection rejection, explicit8-Mbit/s open/close in both orientations, repeated
rejection, and empty/nonexistent component exceptions. Exception cases actually
report IllegalArgumentException. Null returns do not prove a runtime release
count; source cleanup and subsequent successful opens are separately observed.
The SDK harness rejects devices outside the owned API36 software-AVD identity.

Current targeted Rust groups pass155 tests (Take8/Recorder12/Encoder78/
Android Owner52/Stream5); all1647 previous names remain plus2 new tests.
Earlier A2 owner timeouts/aborts, including an old439 comparison failure, are
retained. The later successful run does not isolate or prove a fix for their
timing cause; no deadline or assertion was weakened. Modified optional SDK
caller fixtures also compile with the nullable result.

A5 is a normal37003985-byte ARM64 APK, SHA-256
`76e3fee3c7c3807c1dd0a6e2777bad9173ef74cd7a40968a9a4dce16bcd74c19`,
with no probe features and the existing debug signing key. Actual locked/offline
build,16-KiB ELF, ZIP and source pins pass. Opt-level3 was already the build
helper default. Existing Rust/Java/apksigner warnings are retained in logs.

Bounded debug input samples in the normal8-Mbit/s take are33360µs for the
discarded preparation frame and147296/40098µs for the first two actual inputs.
These include wall time and scheduling on the translated ARM64 software AVD,
not isolated CPU cost or a hardware-codec throughput result. The source still
fails at its single ordered handover slot;5,096513s/3 segments survive as a
partial recording. Conversion/copy/pressure measurements and their limits are
in `android-screen-originals.md`. A complete normal Android take remains open.

Evidence: `work/task155-turn444-android-a5-build-proof.json`,
`work/task155-turn444-unit-a3-verification.json`,
`work/task155-turn444-profile-check-result.json` and
`work/task155-turn444-runtime-audit.json`. Historical contract text follows.

The Android encoder boundary is `apps/native/src/video_encoder/android.rs` and
`android/src/org/localtake/studio/VideoEncoder.java`. It implements the existing
NV12/AVC packet contract without opening capture devices, storage or network.
The owning Rust worker holds the exact Java codec GlobalRef and AndroidApp;
the owner is not Send. JNI operations have bounded local frames and clear
pending exceptions before cleanup. Output events, including format changes,
are leased by exact Java object identity and released on errors and unwind.
Encoded data is owned before it reaches the sink. Failures make the encoder
terminal; they do not skip a frame or continue with changed timestamps.

MediaCodec is configured for Baseline AVC, CBR, explicit dimensions, integer
frame-rate hint and bitrate, with limited-range BT.709 SDR metadata. Unsupported
settings are rejected rather than reduced. The selected component name and,
on API29+, its hardware-acceleration flag are observable; software-AVD execution
does not qualify a hardware encoder. No Surface or UI rendering is involved.

The input uses COLOR_FormatYUV420Flexible and getInputImage. The Rust plane
boundary validates every row/pixel stride, remaining direct-buffer bound and
source/destination alias before its first write. Y must be contiguous within a
row; chroma pixel strides one and two are accepted. U/V may share alternating
storage, in either UV or VU order, without simultaneous aliased mutable slices.
Padding remains untouched. The codec Image remains owned until exact queue or
close; its memory is never retained after transfer. An invalid input cannot
be replaced with an empty or fabricated frame.

Preparation encodes one discarded synthetic frame, drains to real output EOS
and confirms codec release. It then creates the same exact component again,
retaining its configuration as the expected CSD for the new stream. Encoder
flush is not used. Neither the synthetic input nor its output reaches an
original/live sink. The first real frame must be independently decodable IDR.
Changed SPS/PPS or a non-Baseline stream fails the existing Config admission.

The existing 16-entry pending timeline retains each admitted duration. Output
PTS must match the next input exactly; MediaCodec supplies no output duration,
so the duration is taken from that exact pending input. Reordering, missing
frames, unsolicited EOS, partial output, unknown flags and incomplete drains
are errors. An empty final EOS buffer has no media timestamp. Each packet is
converted from declared Annex B into the existing muxer's four-byte AVC NAL
lengths. There is no format guessing or active-track reconfiguration.

Each Java dequeue waits at most10ms. Rust input/drain loops have a10s deadline
and bounded output batches. These policies do not impose a hard cancellation
bound on vendor/Binder operations. Failed cleanup retains the exact codec and
Activity on their worker until Java confirms release; backoff is only for
cleanup failure. No resource is silently abandoned or redirected to a newer
Activity. Source stop/lifecycle integration remains separate required work.

Primary references checked for this implementation:
[MediaCodec images, ownership and EOS](https://developer.android.com/reference/android/media/MediaCodec),
[flexible YUV formats](https://developer.android.com/reference/android/media/MediaCodecInfo.CodecCapabilities#COLOR_FormatYUV420Flexible),
[Image plane contracts](https://developer.android.com/reference/android/media/Image.Plane),
[YUV420 plane guarantees](https://developer.android.com/reference/android/graphics/ImageFormat#YUV_420_888),
[MediaFormat parameters](https://developer.android.com/reference/android/media/MediaFormat).
The pinned Rust/JNI source is checked in the local Cargo cache; no dependency
or lockfile upgrade is needed. `tests/android-video-encoder/README.md` describes
the separate permission-free, synthetic-only NativeActivity fixture. Product
capture factories remain gated by `CAPTURE_SUPPORTED=false`; no complete
source/live/preview/original/start/stop integration is claimed by this boundary.

This checkpoint passes 202 Rust client tests (one existing ignored), including
three new plane/layout tests and exact MediaCodec PTS matching with variable
durations. Three Java byte-test groups cover Annex B emission into both byte
orders, malformed lengths/counts, canaries, limits and source preservation.
The initial Android build found an incorrect crate-root import, corrected
before successful builds; its original failure remains. Normal and opt-in
ARM64 builds pass existing-key signing, complete ZIP CRC, ELF/export and
16-KiB checks. Three production VideoEncoder class files match byte-for-byte
between normal and both probe builds.

On the owned permission-free API36 software AVD, `c2.android.avc.encoder`
reports hardwareAccelerated=false. The normal case encodes four 1280x720
synthetic frames with PTS 5000000/5016667/5066667/5100000 us and durations
16667/50000/33333/33334 us. An independent Java AVC parser and real MediaCodec
decoder confirm all four timestamps and 192 Y/U/V samples across edges, rows
and planes, with a four-level lossy tolerance. The first frame is IDR.

The first decoder fixture incorrectly wrote a start code as an integer into
a codec ByteBuffer. Its retained original encoded four frames but decoded none.
Only that fixture's conversion was repaired to emit literal start bytes; the
final device log confirms LITTLE_ENDIAN input-buffer order. The corrected run
uses byte-identical Rust encoder SO and production Java owner classes. Its UUID
is distinct from the negative original. Four fault cases pass: sink error,
caught sink panic, invalid time and a missing JNI field after an actual output
lease. Output-release counts already match before close, so cleanup cannot
hide a missing release guard. Further push/finish reject failed/completed streams.

All six requests confirm codec release, Rust worker join and NativeActivity
destruction. Twelve original result/destruction JSONs are copied and compared
before removing both owned test installations. No media is saved. One expected
caught sink panic and the initial decoder-fixture error remain in their PID
logs; there is no unexpected fatal/JNI/binding-loop finding. Both current crash
buffers are empty. Emulator cameras and host audio were disabled, and the
fixture declares no permissions. Product APK, media, permissions and archive
choice remain unchanged. The normal new APK is local and uninstalled.

Encoder-only checkpoint: `work/task155-android-encoder-verification.json`. This
boundary assumes limited-range BT.709 NV12; confirm camera color metadata,
orientation and the existing strict clock contract before connecting source
frames. This bounded software test does not qualify physical hardware encoding,
steady throughput, thermal behavior, active Home/recreation or complete
recording. Product capture stays disabled.

The Android encoder is now connected to the existing `video_worker` and
`live_camera` owners. Their small platform factory captures the exact AndroidApp
before thread spawn; it never resolves a later Activity through the global
context during creation, prime/reopen or cleanup. The original path uses the
existing bounded NV12 queue, independent encoded-file owner, MP4/receipt format
and capture lease. Codec release precedes completion publication. Local drop
order also keeps the lease through codec destruction and storage join on unwind.
The optional live path keeps its existing replaceable small image and consent
revision gates, independently of original pixels and file writers.

An initial live run failed correctly: the codec's default output format reported
level 4.1, above the existing live admission limit. A dedicated live open requests
Baseline plus level 3.1 for the existing <=640x360/15-fps/750-kbit profile. Original
quality/configuration is unchanged. This is a hint, not a maximum-level guarantee;
the actual SPS constraint bits and level still pass the unchanged live Source
admission. Prime reopens the same component with the same live/original purpose.
See [Android's KEY_LEVEL contract](https://developer.android.com/reference/android/media/MediaFormat#KEY_LEVEL).

The separate permission-free worker fixture confirms a normal Saved original
and an explicitly interrupted Partial original, both with four synthetic frames,
133334 us of exact varying durations, a terminal input and a reopened archive.
Android [MediaExtractor](https://developer.android.com/reference/android/media/MediaExtractor)
reads each finalized MP4 independently and an actual MediaCodec decoder checks
four exact relative PTS and 192 YUV samples. Both cases also pass after the live
configuration repair: all four MP4s have identical bytes. The final live fixture
admits actual IDRs in two consent epochs, rejects an old tap, exercises a preview
observer and joins its owner. Global Activity context was cleared immediately
after spawn in every worker fixture. These earlier runs did not test Activity recreation.

Six distinct outer workers and NativeActivities finish; the first negative live
result is retained. Each of the two owned installs is removed only after all 28
private original files, including synthetic MP4s and metadata, are copied and
byte-compared. Worker-mode results use the `integration` object. Their legacy
direct-encoder counters remain default values and are not nested-owner measures.
No physical camera/microphone, room, peer or coordinator participates.

Worker-integration report: `work/task155-android-integration-verification.json`. The remaining
step is the actual Android camera Source/Factory/Timeline connection, with known
color/orientation and the strict sensor-to-room clock contract, then complete
preview/original/live/start/stop/tail and lifecycle acceptance. Source overruns
and earlier clock findings remain open. Public capture is still disabled; these
short software fixtures do not qualify hardware, steady throughput or thermals.

The permission-free encoder fixture now additionally calls actual
`Activity.recreate()` at Prepared, during a four-frame original, and after an
ordered confirmed Stop. Android restores the same UUID and incremented generation
through saved-instance state. Receipts confirm the first Activity/native entry
point/outer worker exits before the second Activity is created, in the same
process. Codec identity is tracked on its actual owner: both the discarded prime
and reopened component close with balanced output/release counters on the exact
captured Activity. Global Context remains cleared after owner spawn.

All three final requests pass both generations. Prepared ends with no media and
a closed Failed archive; running ends with four exact frames/133334 us as Partial;
confirmed Stop preserves Saved. Every second generation independently creates
owners and saves a new four-frame original. Archives reopen, old input is terminal,
and independent MediaExtractor/MediaCodec checks preserve PTS, first sync sample
and all 192 YUV samples per nonempty archive.

The first package's two generation-2 timeouts are retained with their archives:
the fixture waited for an encoded packet before queuing Stop, while delayed output
could require EOS drain. That checkpoint now applies only to the old Activity
being recreated. Replacement generation 2 queues Stop normally, then verifies the
complete joined tail. Product encoder/worker/queue/timing policy was not changed.
The initial compile failure from a dev-only JSON import is also retained; bounded
JSON formatting avoids a new dependency or Lock change.

Across two installs: six actual recreation calls, 20 joined Activity/outer-worker
generations, 24 recreation-codec close receipts; all eight prior modes also pass.
Ten original MP4s independently decode 40 frames/1920 YUV samples, plus direct
normal's four frames/192 samples. All twelve stored MP4 files have the same hash;
two initial-negative files are not counted as separate decoder passes. All 234
private files/252778 bytes were copied/byte-compared before removing the owned
packages. Product originals/settings are unchanged, crash buffers empty and SDK
processes/ports normally stopped. No actual camera Source, Camera2, microphone,
rendered Slint preview, network peer or physical performance is qualified here.

All three APKs pass signing, ZIP CRC, ELF/export/dependency and 16-KiB checks.
Normal client was never installed. Its C library, all 31 normal production Java
classes and normal DEX/manifest/resources match the prior package; the minimal
fixture shares three exact VideoEncoder classes. Normal Rust has the same byte
length but a different hash after the feature-only source edit; binary identity
is not claimed. The callback and recreation strings/classes are absent normally.
Two incorrect continuity-checker assumptions (fixture class set, then 17 versus
31 normal classes) were corrected with original scripts/logs retained.

Current report: `work/task155-encoder-recreate-verification.json`. Next extend
actual Activity recreation to the existing synthetic Android Source fixture,
including source generation retirement, leases, preview/live and original tail.
Actual Camera2 clock/geometry/sensor/media issues remain open; unchanged software
camera retries stay stopped. Public capture remains disabled and overall work Todo.

The follow-on synthetic Source recreation now passes four actual recreation
requests/eight generations, all15 previous Source modes and two encoder consumer
checks. In the running lifecycle-error case, four observed Source images yield
only three confirmed original frames/300000us as Partial; the independent stored
decoder accepts the explicit bounded three-sample expectation and checks144YUV
values. Orderly Source close/confirmed Stop still yields Saved4/400000us, and each
replacement independently saves four images. Shared decoder class bytes match in
both fixture packages; direct encoder normal and worker-save remain successful.
See `work/task155-source-recreate-verification.json` and the Source fixture README
for joins, stale native callbacks, retired preview/live taps and preserved initial
compile/checker failures. These tests use synthetic input; actual Camera2 and
simultaneous original/live/preview lifecycle coverage remain open.

Turn145 closes the synthetic simultaneous-Source gap with original-only control
and combined Views through preview/live consent and actual Activity recreation.
Every encoded segment byte and relative Source time matches control in both
generations: interrupted39Partial/3900000us (20+19) and replacement40Saved/
4000000us (20+20). The independent test decoder's new cycle entry accepts an
explicit first/count bounded to40total, so each regular2s segment uses the right
four-color offset; old stored APIs remain bounded1..4. Actual MediaExtractor and
MediaCodec verify all segment PTS/first keys and YUV reference samples. Both
fixture consumers have byte-identical decoder classes; normal and worker-save
pass with three final decoder byte-test groups.

The existing exact-owner codec-close receipt now also compiles under SourceProbe.
SourceProbe's identity map confirms close on the creating Activity/thread with
outputs==releases, including prime/reopen and live reset.64 actual Source codec
closures include preserved initial/legacy failures; both combined generations
close six codecs each. Normal Java VideoEncoder is unchanged. The normal Rust
library is51329352bytes/SHA979d6739..., different from prior2ec3f864...; C,31Java,
DEX/manifest/resources match and normal is never installed. Eight successful
package builds and all629 compiled inputs remain reconstructable in small
immutable stages/overlays. This does not claim APK byteidentity.

Overall runtime is22pass/twofail across24fresh UUIDs. The early prestartTimestamp
cause is unknown. Separate legacyLive rejects a5343600ns Observation bracket at
sequence14; its fixture then waits on live status after SourceEnded and reports
Timeout. Neither failed UUID is replayed; no IDR or missing Java Source lease/
watch counter is invented for the latter.21storedMP4s decode209frames/10032YUV,
directnormal4/192 extra.366privatefiles/2102088bytes copied/byte-compared before
three own uninstalls, rehashed. Product/settings preserved; own SDK/ADB stop
normally.177byte pre-fixture Bluetooth abort buffer unchanged, cause unknown.
Report: `work/task155-source-combined-verification.json`. Actual Camera2,
MediaRecorder state-machine/UI/network, physical/platform/thermal work remains;
next fix the fixture live-wait error path, then optional-codec failure isolation.

Turn146 isolates a real optional live-open failure on the combined Source graph.
Generation1 deliberately throws on live attempt3, before replacement allocation;
its prior two live codecs have exact owner-thread close/release receipts. The
failed optional owner is actually joined at Source image30, while original and
RGB preview continue for ten more images. The Source is subsequently interrupted
by actual Activity.recreate, retaining39/3.9s Partial; replacement saves40/4s and
accepts two live IDR epochs. Every original segment byte and relative Source time
equals fresh original-only control and is independently decoded. Four actual
codecs close in failed generation, six in replacement; no close is invented for
an allocation that never occurred. Encode/drain failure after allocation remains
a different case. Shared DecoderCheck bytes are unchanged from the previously
tested encoder consumer; that package and generic suites are not rerun. Normal
Rust/C/31Java/DEX/manifest/resources are byte-identical to turn145 and never
installed. The source-fixture wait also now preserves actual Source errors.

One initial control launch has Android INITIALIZATION FAILURE/start timeout
before app attachment, no app receipt/media; cause unknown, request/logs retained.
Fresh control after normal build completion passes. No production code or media
policy changed. See `work/task155-live-failure-verification.json`; actual Camera2,
rendered Slint, MediaRecorder state machine and platform/physical acceptance stay
open.


Turn147 tests a Java fixture exception during Rust JNI live-output processing
inside existing with_release, with a real leased nonconfig/nonEOS output. Three
Source-feature-only hook blocks; Java VideoEncoder and normal/EncoderProbe path
unchanged. At fault: exact ordinal6/owner56, inputs4/outputs5/releases4. A separate
receipt after actual Java.release confirms outputs5/releases5 and closed=false,
before actual close retains the same counters. This proves early exact release,
not merely cleanup releasing a leaked output during close. Second live IDR is
already accepted. It does not claim an internal MediaCodec or EOS-drain failure.

Failed optional worker joins at Source image30; ten more images and1000000us of
RGB preview progression follow. Actual Activity recreation yields Partial39/3.9s
and healthy replacement Saved40/4s, segment-by-segment bytes and relative Source
times matching currentG1/historical decodedG2 control. Historical reference is
rehashed, not counted as a new decode. Current controlG2 failsInput before Java
capture, early pause/destroy observed, two codecs closed; cause unknown/no replay.
Other three requests pass;30actual codec closes and10currentMP4s/197decodedframes.

Normal Rust SHAfd6e3e67... differs from prior979d6739..., cause not asserted;
C/31Java/DEX/manifest/resources exact, normal never installed. Removing exactly
three cfg blocks reproduces entire prior encoder source; Source13sharedJava and
DecoderCheck bytes exact. Unchanged Encoder consumer/generic suites not rerun.
Three builds and all629 input snapshots/overlays retained; only test Graph changes
after normal build for stronger preview progression proof, not compiled normally.
Report work/task155-live-encode-failure-verification.json. Actual controller/UI/
Camera2/platform/physical/thermal coverage remains separate; public capture false.


2026-11-07 / TASK-0155 turn148: preparation boundary diagnostics.
Only two Source fixture code files change; production encoder/Java and all Clock,
quality/FPS/geometry/lease/queue/segment rules remain unchanged. Source fixture
records actual original Status and Source watch payload before helper propagation,
with bounded readiness/lifecycle/owner evidence. G2 controlled original reopen
failure follows actual warmup close and prevents Source creation; G2 controlled
Source-open exception follows actual original Prepared, creates no Java capture,
and the real Rust owner joins with the exact watch error. No unallocated codec
or nonexistent capture lease close is claimed. Instrumented healthy control passes
Partial39(20+19)/Saved40(20+20), original hashes/relative times match retained
control,6currentMP4/85frames independently decoded. Previous Input cause unknown,
no retroactive assignment or UUID replay. Actual controller integration next.
Normal Rust exact to prior=true; C/31Java/DEX/resources
exact, normal never installed. DecoderCheck bytes unchanged; consumer not rerun.
Report work/task155-source-stage-verification.json. Public capture stays false.


TASK-0155 turn149: actual Android MediaRecorder/Take ownership tested.
Original-only and original/live/preview controller cases pass both real Activity generations; Lifecycle7 => Partial39(20+19), orderly Stop => Saved40(20+20), original segment bytes/relative times match fresh original control.12MP4/237frames independently decoded,16actual codec closes with balanced outputs. Core room/Recorder wrapper holds real leases; Io/clock are fixture-injected, signaling and same-room persisted resume remain unqualified. Single Source-feature observer hook observes actual Views; no encoder source change, normal/shared Java/DecoderCheck byte-exact, normal Rust hash differs/cause unknown. Normal never installed. Report work/task155-media-controller-verification.json. Public capture gate unchanged/false.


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
