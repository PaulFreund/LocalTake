# Windows screen capture input

## Normal B4 originals, network delivery and session export, turn441

2026-11-15 / TASK-0155. The unchanged normal workspace B4 product binary from440
was operated as two separate Windows processes and profiles against one isolated
loopback coordinator. Both explicitly selected their own maximized1920×1032
LocalTake window in the system picker, granted original consent separately and
chose separate empty archives. Camera/microphone and Screen-Live stayed off.

Normal preparation and regular host stop completed13 AVC segments per client:
host27.011887s/1225248 media bytes, guest27.011896s/1552824 bytes, both saved
without source issues. The real data channel delivered31 guest files/1561519 B.
Every source/destination checksum and both complete sender/receiver receipts
match. This is network delivery, separate from440's local original import.

Normal roster-based session export includes both complete participants, two
MP4s (guest1544976 B, host1217360 B) and36 byte-exact metadata files. Independent
Mediabunny demux matches all133 encoded pictures, key flags, presentation times,
durations and Screen provenance markers to the26 original segments. Edge
157.0.4341.46 WebCodecs decodes all133 full1920×1032 frames; only96×52 sampled
RGBA hashes are retained, no decoded images or invitation text.

Both apps exit0, restart with their original profiles and reopen the stored
room using the same identities. Source permissions remain off. Automatic and
explicit transfer rechecks leave all77 host and45 guest files unchanged,
including receipts, hashes and modification times. Both restarted apps exit0.
This covers a completed confirmed transfer, not a mid-transfer interruption.

Session export continues to report timelineAligned=false and retirementAllowed=false.
Its bounded clock projection maps9 segments and leaves17 outside the15-second
window, with no relaxed checks or invented common edit timeline. This short
own-window variable-cadence loopback case makes no30-FPS, arbitrary desktop,
sensor, WAN/TURN, UHD, calibration or sustained-load claim. No build, Rust/Java
change or Apple/Android run was performed in441. Originals, profiles, old
candidates and negative evidence remain; own observer profile and coordinator
temp directory were removed after confirmed process exits. Overall task Todo.

Evidence: `work/task155-turn441-network-transfer-audit.json`,
`work/task155-turn441-session-output-audit.json`,
`work/task155-turn441-pixel-decode-result.json` and
`work/task155-turn441-checkpoint.json`.

## Normal original recording, export and local copy, turn440

2026-11-15 / TASK-0155. Normal product binaries, without probe features, were
operated through the Slint UI and Windows system picker. Only the application's
own window was selected. Camera/microphone and Screen-Live stayed off; original
consent and the empty archive directory were selected separately.

The opt0 B1 application rejected the nonmaximized 862×952 source for actual
transparency before writing media. A separate selection of the maximized
1920×1032 window passed alpha admission but failed with the strict cadence
time-order error. Regular host stop preserved a 1 s / 67637 B partial. Its exact
late-input cause was not instrumented or diagnosed; the two failures remain
distinct evidence. Alpha is not silently discarded and no deadline was widened.

Normal B2 uses the same 1244 pinned input files as B1, with only
`--config profile.dev.package.localtake-native.opt-level=3` added. Four inspected
dependencies remain opt0; assertions and overflow checks are on. It reopened the
same stored room after fresh system selection and separate original consent.
Normal preparation and host stop completed 15.520555 s in seven AVC segments,
652065 media bytes, 1920×1032. Completion state is saved with valid common timing
and no issues. This is a short variable-cadence own-window case, not 30 fps,
arbitrary window/desktop, UHD, color calibration or sustained-load acceptance.

The normal recording export produced one 648129 B MP4 and twelve byte-exact known
metadata files. Mediabunny independently demuxed all 36 presentations: encoded
picture bytes, key flags, timestamps, durations and Screen provenance markers
equal the concatenated originals. Edge 157.0.4341.46 WebCodecs decoded all 36
full-size frames; only 96×52 sampled RGBA hashes were retained, no decoded images
or invitation content. The first decoder helper ran before navigation committed
and failed with VideoDecoder unavailable; its report remains. Waiting for the
secure local document fixes that helper start condition, not a product decoder.

Normal local original import copied 19 files / 657653 B into an empty second archive.
Repeating it copied zero files and rechecked the same 19 with the same receipt.
The independent audit matches all 19 original hashes and all 42 pre-existing
archive files, including failures. Seven internal sequence receipts stay in the
source and are intentionally not copied as public original metadata. The first
audit's19-file assumption counted those internal records too; its guard failed
before output or media mutation and was corrected with explicit receipt checks.
No network transfer, session-wide membership or original-retirement claim.

`pwsh -NoProfile -File scripts/native-build.ps1` now builds default-feature
workspace binaries and uses that per-package application optimization. The Test
branch is byte-exact and dependency profiles are not overridden. Cargo's
[package profile overrides](https://doc.rust-lang.org/cargo/reference/profiles.html#overrides)
leave separate assertion/overflow settings in force; actual artifact profiles
were also checked. The inherited all-features/all-examples build failed on stale
example imports, including an optional Apple-related host example. Its logs are
retained; no examples or assertions were removed, no Apple SDK or targeted iOS
tests were run. The corrected B4 product build exits0. Its fresh artifact query
confirms opt3 / default features/test=false and four opt0 dependencies. Workspace
feature unification changes its binary relative to B2, so B4 has build evidence,
while the actual UI/media evidence belongs to B2. No exact B1 cause or general
performance repair is inferred from one successful optimized comparison.

Normal B2 exits0 through the window close action; B1's exit code was not observed.
Own browser roots exit0, the isolated coordinator and its port are retired, and
temporary observer profiles are removed. Originals, credentials, candidates and
failure evidence remain. Next: B4 GUI comparison, other normal media sources,
network transfer and longer mixed sessions. Overall TASK-0155 remains Todo.

Evidence: `work/task155-turn440-output-audit.json`,
`work/task155-turn440-pixel-decode-a2-result.json`,
`work/task155-turn440-windows-normal-b4-build-proof.json` and
`work/task155-turn440-checkpoint.json`.

## Historical capture-input increment, turn164

2026-11-08 / TASK-0155 turn164: owned Windows Graphics Capture input.

The Windows client compiles a separate input in
`apps/native/src/screen_capture.rs` and `screen_capture/windows.rs`.
The normal async picker API borrows the Slint owner HWND, associates the secure
Windows picker and requests cancellation on future drop. It starts no capture on
selection alone. No public normal constructor accepts an HWND/display ID.
**Normal system selection/local preview are bound. A distinct Screen original
track, exact SDR conversion and QPC boundary are now exercised below. Normal
source/Recorder/live ownership, static cadence and arbitrary color admission
remain pending.** The original
OS input increment is recorded below, followed by the turn165 UI evidence.

The selection caller must own and pump a Windows DispatcherQueue on the
item-creation thread until all captures retire. Missing queue is rejected.
The worker owns its MTA, hardware-requested D3D11 context, two free-threaded WGC
buffers, one staging texture and one replaceable queued CPU frame. SDR BGRA8
rows are tight owned bytes; no GPU surface is handed out. Source time is the
original QPC100ns timestamp, never arrival time or admitted room time.
Explicit bounds:3840x2160 and at most30published raw frames/s. This is not an
Original encoding profile, sustained throughput or HDR claim. Cursor is excluded;
Windows capture border stays enabled. Resize and target-close retire input.
Map polls nonblocking with stop observation and250ms readback deadline; native
Close/join itself is not certified bounded under a hung driver.

Stop clears queued output; late callbacks/publication cannot revive it. A selected
item remains exclusively leased until the actual capture thread joins, including
Drop. Every leased frame is explicitly Close-counted. Session/pool/handlers close,
worker WinRT references release before apartment uninitialization. The activated
GraphicsCapture.dll is intentionally pinned until process termination. Two earlier
own runs crashed with0xc0000005 and WER GraphicsCapture.dll_unloaded after cleanup.
The retention change avoids unloading that callback code; it does not keep an
input/session/worker active. No timing sleep is used as a DLL-shutdown workaround.

The ignored `screen_capture_probe` fixture accepts only an explicit UUID work
output root, creates its own synthetic borderless640x360 window without activation
and verifies the HWND's PID before test-only CreateForWindow. It paints a complete
offscreen image then blits once. The item is created on its own STA/DispatcherQueue
thread, which keeps pumping after target destruction. ShutdownQueueAsync completes
before the creation thread joins. It captures no real desktop or other user's
window; neither camera nor microphone is opened.

Final runtime: `work/screen-capture-runtime-25c5c19acae94818b38b098f485dbc5c`. Six frames published before explicit Stop,
two replaced in the mailbox. Four consumed frames pass every pixel in Rust; a
parent checker verifies every saved BGRA channel independently (921600B, SHA
b2965f144823c1bafbfb6ff7f85d8d9b3852b9defd6f114862cfeb0d683aa571).
Stop/drop/reuse, changed-size rejection, OS target-close callback, actual four
capture joins, all GPU leases/Close counts, both dispatcher shutdowns and UI joins
pass. Frame lease/close counts are8/8,2/2,2/2,2/2; no frame close errors.

Nine example compile attempts: seven pass, two fail and are retained. Initial
wrong namespace for IInitializeWithWindow is corrected against generated bindings;
later AsyncStatus lives in windows-future rather than Foundation. Six actual
window runs: five failed, final passes. Initial two uncover successful null frame
results projected as Error::empty/code0; the next has premature500ms close failure
and a native unload crash, then unbuffered intermediate paint and the second
unload crash. With buffering/module retention, a fifth test reveals missing
item-creation dispatcher pumping; final queue ownership fixes that condition.
Failures are not erased/reclassified; allCurrent=true, allAttempted=false.

Final pure test and compositor test exit0. Normal Windows dev build from the same
642frozen-input inventory exits0 (41.98s, opt0, debug/overflow checks on,3existing
warnings); final frozen EXE55691264B/SHA5cb3f4d5f20289e131f129fa6a7cde08b54daa551773e064503ad539c748178c.
The normal product was built and typechecked but not run. All evidence binaries
are immutable work copies; mutable Cargo outputs are excluded from evidence pins.

No SDK/AVD started this turn, no device-preservation/crash refresh claimed. Prior
Android evidence remains prior evidence; old product/APK/settings/data were not
started or updated. Cargo.lock/.env/debug key remain preserved. No foreign process
stopped, cache cleanup, build attachment, upload, commit or deployment.

Next connect the normal UI's owned dispatcher/system picker and explicit Screen
source identity, retain generation/stop/join ownership and add Screen-specific
Recorder/live/color conversion and strict QPC-to-room-clock admission. Do not
alias Screen as Camera or relax Android CAPTURE_SUPPORTED/Clock gates. Actual
picker cancellation, monitor/real desktop, HDR, min-version coverage, physical
Edge/thermal, Apple and mixed-client acceptance remain open. Overall TASK-0155Todo.

References: [Microsoft capture](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture),
[empty frame pool](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframepool.trygetnextframe),
[queue ownership/shutdown](https://learn.microsoft.com/en-us/windows/win32/api/dispatcherqueue/nf-dispatcherqueue-createdispatcherqueuecontroller),
[module PIN contract](https://learn.microsoft.com/en-us/windows/win32/api/libloaderapi/nf-libloaderapi-getmodulehandleexw).
The [sample maintainer's explanation](https://github.com/robmikh/Win32CaptureSample/issues/17)
clarifies Closed delivery; the local fixture independently confirms it.


## Normal system selection and local preview owner

2026-11-08 / TASK-0155 turn165: actual Windows system picker and normal Slint screen preview owner.

`screen_ui.rs` binds the normal StudioWindow callbacks. The panel clearly offers
local preview only; Screen recording/live remains unavailable. Selection stays
volatile, starts no capture, and never enters a room or writes media. Only an
explicit preview start opens the selected WGC input. Friendly titles/IDs do not
enter metadata or persistence. The normal app's close callback keeps the Slint
loop running until this owner finishes. Other session/source owners keep their
existing shutdown/join paths.

The outer UI owner lazily borrows a framework Windows.System dispatcher or creates
and owns one on its STA thread. Only its own controller is shut down. The picker
future borrows its Slint HWND and stays alive through actual OS completion. An
explicit cancellation token revokes a pending result and requests native cancel.
On this host that request does not close the picker UI. The product text says to
use Windows' Abbrechen; late OK is ignored. Closing the application waits for
actual picker return, capture retirement and ShutdownQueueAsync while pumping.
It does not destroy the picker owner HWND while the operation is pending.

A separate preview worker owns capture start, consumption and actual native join,
so D3D readback/teardown is off the UI thread. The UI only polls bounded state
while a picker/preview/close is active. One replaceable RGB preview image is
limited to480x270 and at most5conversions/s, nearest-neighbour; original raw BGRA
bytes/time and existing original recording quality are unchanged. Stop clears
queued/output frames immediately; no late frame can revive the preview. Reuse
requires actual capture join. Resize/target-close/native errors retire selection.
No new SourceClock, NV12 encoder input, Screen track or room-time claim is made.

Test example `screen_picker_ui_probe` uses the same StudioWindow and production
ScreenUi, with a newly painted own640x360 target and actual system picker. Test
commands invoke normal callbacks; most actions use native UIA Invoke/SelectionItem
on observed controls. The target's exact UUID title/PID is checked; other windows
and display tiles are never selected. No screenshot of the desktop/picker is
taken. The first UIA root observation did not include the brokered picker because
it has no Win32 owner chain; read-only inspection identifies its Explorer-hosted
ApplicationFrameWindow caption and own exact target. Later actions bind that
observed broker plus only the synthetic UUID tile. This is local test automation,
not product picker automation. Computer Use native APIs were unavailable; no
Computer Use action or custom helper protocol was used.

First run `work/screen-picker-runtime-032800fc2c874559b1d209bbbb126d77`:
4picker completions,3cancelled/revoked; a revoked result accepted later through
actual OK opens no source. Actual native Cancel, explicit target selection with
no capture until start, preview/stop/no revival, same-selection restart and target
close pass. Capture joins2;48and12frames leased/closed, no Close error. Closing
with a pending picker stays open until actual native Cancel, then its dispatcher
shutdown completes and the process exits0.

After observing that native cancellation boundary, final source changes only
clarify UI status/button wording and the fixture README; capture/queue/selection
algorithms are unchanged. Final run `work/screen-picker-runtime-39e26c7b10fd48b18c6313f7a3717d91` verifies the new wording and
actual Cancel, then selection/no autostart and preview. A caption-close UIA guard
rejects a changed accessibility tree before intent/input. A newly resolved own
HWND is PID/executable-checked and receives WM_CLOSE. Actual close callback waits
for capture join and dispatcher shutdown;287leases/Close, no error, Exit0.
Both own target threads join. First/final UI image buffers each pass all388800
RGB-channel comparisons against the independent full synthetic oracle. This is
buffer correctness, not a physical display/HDR/codec-color calibration.

The full normal main executable is also launched once with a fresh private
LOCALAPPDATA and profile under its own UUID work root. No source/room action;
preview-start is disabled. Its verified HWND receives WM_CLOSE and normal main
returns Exit0. One private profile file is retained; no media files generated.
This full-main smoke is distinct from the instrumented common-binding picker
probes. Normal session thread exit follows normal process completion; the join
call itself has no new instrumentation.

Four dev builds pass; no compiler/runtime failure in165. A changed UIA target was
safely rejected before input; not every proposed automation action was executed.
All current recorded scenario contracts pass. Own GUI/SDK processes and matching
Windows application crash/hang events are absent at final observation. Existing
Cargo/Lock/.env/key/old APK/data/evidence preserved; no SDK/AVD or Android/device
refresh, user desktop/sensor/room/peer capture, cache cleanup, commit, deployment,
upload or attachments. Prior164native crashes remain prior evidence.

Next implement a separate Screen source/track/Recorder/live contract with exact
BGRA-to-encoder color/geometry semantics and strict QPC-to-room-clock admission.
Inspect current core/quality/protocol/ownership contracts before choosing the
bridge. Share or explicitly retire the preview input so original/live ownership
cannot conflict with the selected item's exclusive lease. Never alias Screen as
Camera, feed arrival time as source time, reduce original quality silently, or
relax Android capture/Clock gates. HDR/monitor/min-version/physical/Apple/mixed
acceptance and earlier platform/export/thermal gaps remain open. OverallTodo.

References: [Windows Cancel request](https://learn.microsoft.com/en-us/windows/win32/api/asyncinfo/nf-asyncinfo-iasyncinfo-cancel),
[current-thread dispatcher ownership](https://learn.microsoft.com/en-us/windows/win32/api/dispatcherqueue/nf-dispatcherqueue-createdispatcherqueuecontroller),
[asynchronous queue shutdown](https://learn.microsoft.com/en-us/uwp/api/windows.system.dispatcherqueuecontroller.shutdownqueueasync),
[Slint local futures](https://docs.slint.dev/latest/docs/rust/slint/fn.spawn_local).


## Screen original format, clock and encoded color boundary

2026-11-08 / TASK-0155 turn166. media_take::TrackSpec::Screen prepares a
distinct original kind=screen through the existing joined video writer. The
camera binding rejects a Screen track and the Screen binding rejects a camera
track. Generic labels and immutable track/clock IDs survive local recording and
video remux. This does not register a source in normal source_choices or enable
the UI's Screen recording/live actions.

screen_frame keeps exact even native dimensions, from16×16 to3840×2160 within
the explicitly selected quality ceiling. It never scales/upscales the thumbnail,
crops odd edges, reduces a profile or discards alpha silently. Only confirmed
opaque SDR sRGB/BT.709 input is accepted. Arbitrary BGRA8 is insufficient evidence
for that contract: [Microsoft documents special HDR handling](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture).
The known own GDI fixture supplies the explicit confirmation in this test.

Conversion first linearizes [sRGB](https://registry.color.org/rgb-registry/srgb),
then applies [BT.709 transfer and matrix/range](https://www.itu.int/rec/R-REC-BT.709-6-201506-I/en).
A16-bit transfer lookup and signed integer ratios produce limited NV12, one
luma value per source pixel and centered2×2 box chroma. The independent Node
oracle uses floating-point component equations. All98304channels of a65536pixel
color corpus and all345600channels of each actual230400pixel WGC input match
exactly. Final actual NV12 SHA256:
d3cff069cffd1cea114e229c70d743375434449abc4032efb6c4a08879b0d63a.
This proves conversion bytes, not lossless RGB preservation through4:2:0/H.264.

The bridge retains original compositor QPC100ns and maps it against the exact
PreparedTake monotonic origin through the unchanged DeviceClock. Bracket≤5ms,
age≤1s and future lead≤5ms remain. Missing/reversed/nonmonotone source time,
unconfirmed color or invalid geometry latches failure; arrival time is never
substituted. A fresh second frame after a two-second static gap is accepted by
this boundary. The separate camera Timeline cadence gate and Android capture/
Clock policy remain unchanged. Both test room exchanges are synthetic.

An actual finding required a correction: Media Foundation accepted requested
709 attributes, but the first produced SPS omitted both color and chroma VUI.
The first writer/export success therefore did not establish encoded color.
The Screen encoder now checks explicit MF input/output709/limited/centered
attributes and signals its known conversion in the advertised Baseline SPS.
The [chroma attribute](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-mt-video-chroma-siting-attribute)
and [sampling flags](https://learn.microsoft.com/en-us/windows/win32/api/mfobjects/ne-mfobjects-mfvideochromasubsampling)
are set explicitly. The bounded SPS pass changes VUI signal/chroma and sets
fixed-frame-rate=false. Coding geometry, POC, remaining VUI and VCL bytes stay
intact. Unsupported geometry/profile, malformed parsed fields or conflicting
explicit color/chroma fail closed. The original native SPS remains the matcher
for stripping in-band headers; camera/Android configurations are unchanged.

Independent parsing of the final actual MP4 confirms709 primaries/transfer/
matrix, limited range, centered chroma top/bottom type1, nominal1/60 timing and
fixed-frame-rate=false. Two targeted SPS tests cover the actual native header,
idempotence, original-header stripping and truncated/wrong-profile/size input.
Eight focused checks in total pass, including the five conversion/clock tests
and the separately opted-in color corpus.

Two actual own-window processes each encode twelve measured intervals. Their
200000–233333µs gaps demonstrate sparse input, not guaranteed30fps. A thirteenth
frame supplies the final duration and is not recorded. Both capture threads
join, each14leases/14Close, no Close error; all handlers/session/pool close.
Both creation queues shut down after item/capture retirement and both target
threads join. Each private synthetic archive and video export reports complete
for that fixture only. Final remux2778B, twelve pictures/2466667µs,
SHA256561c8e5bb6de1abd3db56d03e6ed3d88b2435850b6ff95ee451e08b0ca1879cb.

A small separately frozen wrapper reuses the unchanged production Windows
video_display software decoder. It reads the final remux's exact AVC units,
opens no room/source/UI, and returns all12color frames with exact input/output
associations. A first-frame RGB interior comparison checks42037pixels after
excluding borders, quadrant edges and the moving ticker: maximum channel error3,
mean0.583312, declared tolerance8. No gray fallback. This is a lossy decode check,
not full-frame equality, chroma-edge quality or physical display calibration.
The actual decoder drops before the successful result/process exit.

Two example test builds pass (15.43s/35.66s), following one failed compile with
three module-path/API/field diagnostics. Explicit android_planes path corrects
example-test module resolution; production Android input is unchanged. Two
normal dev builds pass (50.30s/50.90s), each with three existing warnings.
Final frozen normal x64 EXE56366080B,
SHA2562a70fb1d3e4cb22ad47a1c6607a08ed9b3682af420fb508a12a4d329b148630a.
The normal main is built, not relaunched in166; its165smoke remains earlier
evidence. The decoder wrapper first stops on ambiguous host/target dependency
selection, then has a missing windows_core compile error and a malformed linker
argument failure; corrected direct Rust build and sole decoder run succeed.
All initial files/logs remain; not every attempted compiler invocation passed.
No native runtime failure. Final inputs652; the2090Bdecoder wrapper is pinned
separately. Offline/locked/jobs2 Cargo; opt0 and debug/overflow checks enabled.
The first normal build has logs/profile evidence; only the final normal EXE is
retained as an immutable binary. Mutable Cargo dependency outputs are not pins.

Source/protected/evidence baseline4219files/2668025174B is rehashed before edits.
No SDK/AVD, real desktop/camera/mic, room/peer, generic suite, old product, foreign
process stop, cache cleanup, commit, deployment, upload or attachment. Final own
processes/SDK and matching Windows application crash/hang events are absent at
the recorded observation; no global stability claim or Android device refresh.
Earlier native/Android/physical/Apple/export limitations remain qualified.

Next: explicit Screen cadence/stop/segment policy for long static windows.
Existing encoder samples are limited to1s and segments to4s; do not relax them
globally, manufacture source timestamps or claim continuous Screen readiness
from this short fixture. Then add a separate normal source/Recorder/live owner
and Screen transport slot, arbitrary SDR/HDR admission, immutable generation,
preview handover and session-source joins before dispatcher shutdown. Overall
Todo. Evidence: work/task155-screen-track-{verification,recorded-check,
final-rehash,next-work}.json and tests/windows-screen-track/README.md.


## Screen static presentation and durable source provenance (167)

The separate Screen path now supports long unchanged source intervals through
explicit presentation holds. A hold reuses the last admitted original pixels,
QPC100ns and source-local timestamp; its presentation time is separate. The latest
pre-Start frame may seed Start as a hold. Each picture lasts at most500ms;
100ms lookahead delays commitment. Eight source descriptors/64MiB bound this
stage. No pressure eviction: late source/Stop crossing already committed time,
invalid order or capacity failure preserves a partial recording. Lookahead is
a policy, not a Windows source/room-delivery guarantee. A future source owner
must consume through Stop+lookahead and actually join before writer finalization.

Screen input requires provenance and rejects the current camera black-mask gate.
Each AVC access unit persists a versioned user_data_unregistered SEI with UUID
83743855-4d65-4f7c-95d4-0b4a671d0155: captured/held kind, original QPC100ns,
source-local-us, presentation-us and duration-us. These are declarations in the
hashed media, not signatures or a physical synchronization proof. See the exact
bounded schema in tests/windows-screen-cadence/README.md.

The Screen encoder requests/checks an IDR on the first picture at least2s after
its previous request. With contiguous pictures of at most500ms, requests are
2–2.5s apart; a missing requested IDR fails. The actual longest full segment is
2.305990s. The existing1s encoder-sample/4s original-segment limits and
camera/Android clock/cadence gates are unchanged. Windows
[ForceKeyFrame](https://learn.microsoft.com/en-us/windows/win32/medfound/codecapi-avencvideoforcekeyframe)
uses VT_UI4 before the next input. SEI follows
[H.264 Annex D](https://www.itu.int/rec/T-REC-H.264-202408-I/en), not a proprietary
transport extension.

Eighteen focused pure checks pass: five cadence, four provenance and nine
worker admission/queue/mute/ownership cases. A new own640×360 GDI fixture paints
only twice with no repaint timer. Its two real WGC source frames produce27
presentation pictures (one captured/26held), exactly13250001µs. The final
8944011µs has no new source frame. Three segments are sealed before Stop; all
seven start with actual IDR, reopen complete after every old archive owner
retires, and remux complete. An independent AVC parser checks every SEI field
against measured source evidence and all27 exported access units byte-for-byte
against the sealed originals. Final MP4 is9941B,
SHA256c47e289b54b99978dfff1d7587fb9160d8cc2a77af1a81627d75b56c925aa64f.
Two leases/two Close, zero Close errors, capture/session/pool/handler retirement,
creation-queue shutdown and target-thread join are confirmed. No preview used.

The unchanged production Windows software decoder returns27/27color frames with
exact input association and the correct black/white patch phase on every frame.
First/last flat interiors each42037pixels, maximum channel error3 at tolerance8;
no gray fallback. This is a lossy decoded-image check, not complete image equality
or physical display calibration. The decoder drops before process exit0.

Four example builds and two normal Windows dev builds pass offline/locked/jobs2;
opt0, debug/overflow checks enabled. Normal builds53.82s and 1m 02s, three existing warnings.
Frozen x64 normal EXE56385024B,
SHA256c295fcc873be45aca477a51d0c17b33b7b75d776b7cd0b6cd11312f8d2f4d35a.
Normal main was built, not started here. The separately frozen decoder wrapper
also builds. The initial native fixture exits101 only at its reopen assertion:
it still held the archive's exclusive lock. Corrected ownership order passes
with a fresh binary/root. The failed original and logs remain. One PowerShell
preparation quotation failure is corrected before native execution. All current
checks pass; not all attempted scenarios passed. No native crash is observed.
The final660inputs, including the clarified test README, are frozen before
the final builds and remain unchanged afterward. Prior snapshots are retained.

Normal source/Recorder/live and UI recording remain disabled. The actual fixture
uses own-PID test interop, not the normal picker, and a synthetic room clock with
known Stop; it does not establish real-room stop latency. Next: a distinct normal
Screen source/factory/consent/Recorder/live owner and RTC Screen slot, explicit
preview handover, immutable selection generation, and every session source join
before UI dispatcher shutdown. Arbitrary SDR/HDR admission remains unconfirmed.
Earlier physical/mobile/Apple/mixed/Web/export limitations remain. No SDK, real
desktop/sensors/room/peer, cache cleanup, foreign stop, commit, deployment, upload
or attachment. OverallTodo. Evidence:
work/task155-screen-cadence-{durable-proof,decode-proof,recorded-check,
verification,final-rehash,next-work}.json.


Final167bitstream review found an actual order bug: the first SEI insertion put
provenance before the native AUD, and the successful decoder had tolerated it.
The final Mux preserves all native delimiter/timing-SEI prefix NALs and inserts
its SEI immediately before VCL. A new structural test and exact corrected-order
replay of all27initial access units pass with every native byte/in-order VCL
preserved. A fresh actual own-window run/export and a second production decoder
run also pass. Independent parsing confirms AUD first and provenance after the
native prefix in every final AU. Initial nonconforming files and draft report
remain as earlier evidence, not final conformance proof. Eight compiler calls
(6Cargo/2standalone) pass;18pure checks plus one explicit replay. Additional
preparation/audit corrections are retained without hiding failed attempts.
Final evidence uses *-aud.json proofs and source-snapshot-aud.json.


### Windows Screen source, Consent snapshot and Recorder owner (168)

The distinct Windows Screen source now owns the volatile selection and actual
capture thread through preparation, Start and final retirement. It uses original
BGRA/QPC input, the existing strict clock bridge and the Screen cadence/writer;
preview pixels never enter the original. Unconfirmed color, wrong writer kind,
profile geometry, token or origin fail before opening capture. The immutable
Screen object is a separate optional source in the normal Consent snapshot,
with a generic label and the shared eight-source limit. It remains locked while
the room owns the snapshot. No normal UI callback selects/adopts this object yet.

Prepared waiting uses a generation-based condition-variable wake with no polling
timer. Graceful Stop is delivered to the source, which drains pending raw input
and cadence through Stop plus the existing100ms lookahead before closing and
actually joining capture. A missing Stop/interrupt aborts and preserves a partial
original. Raw mailbox overwrite fails conservatively, including preparation;
there is no silent eviction or throughput-admission claim. Take cancellation
retains provider/writer/join ownership. Repeating the same Stop is accepted even
when the source finished during the cancelled await; a conflicting Stop fails.
All providers are joined before the shared original writer finishes.

Four source-ownership, three command-wake, seven existing Recorder, nine writer
and eight source-choice checks pass:31unique targeted tests. Source choices are
also checked in the actual Screen fixture: immutable Consent, separate label,
eight-source limit and rejected camera live/mute use. The existing Recorder
regression set includes one synthetic localhost TCP room; it uses no real peer
or sensor. The new Screen fixture has a synthetic room clock and no transport.
An existing source-choice test parses Android IDs as a pure data test; no Android
platform/device/SDK suite was run.

Three actual own640×360 static-window sets pass, with nine native capture joins,
twelve source-thread joins including Busy attempts,12frame leases/12Close and
zero Close errors in those window sets. Prepared cancellation, exclusive Busy,
normal Take attach/start/finish, cancellation of Stop and delayed resumption
after the source really ended, reopen/export and interrupted partials are covered.
The150ms fixture observation before resuming Stop is not a guaranteed join bound.

Final set: two real source frames produce13pictures (one captured/twelve held)
over exactly6250001µs; the final3941891µs has no source change. Stop is delivered
at the actual boundary,7698µs late in this synthetic case, rather than installed
in advance. This is no real-room delivery-latency admission. Three IDR-led final
segments, complete original/reopen/export, MP4 5069B/SHA256
60c270cb030ef72bf2c0f60e6a34d4182598fd8afce22ee9bef7a5df50b045a0.
An interrupted run preserves two segments (2000000+500000µs), incomplete.
Independent parsing checks every provenance field against measured production
source stamps, contiguous coverage, AUD/native-prefix order and byte-identical
export/original access units. The unchanged production software decoder returns
13/13color pictures with exact input association and correct patch phases.
First/last flat interiors each42037pixels, max channel error3/tolerance8;
no full-image equality, edge/HDR or physical calibration claim.

All current/runtime contracts pass. Six compiler invocations: five succeed;
the initial test root fails with three missing-module diagnostics, corrected
before native execution. The normal Windows dev build passes in1m16s with three
existing warnings, offline/locked/jobs2, opt0/debug/overflow checks enabled.
Frozen normal x64 EXE56525824B/SHA256
a4cc743d5493f7a823fd2963c5ed9b5928c4de3776fddab7cec2b2b95b8e39d5.
The normal main is built, not launched here. All667source inputs are frozen
before the final build and unchanged afterward. An old MP4 evaluator assumed
variable sample sizes; valid constant-size one-picture partials are now parsed.
The original evaluator and failed build logs remain. No native crash observed.

Normal Screen UI recording and RTC live are still disabled. Next, make normal
session close join every active Screen provider while the UI dispatcher pumps,
then retire Consent/Selected clones before dispatcher shutdown. Add explicit
preview-to-session handover, valid color admission, typed UI consent and the
separate RTC Screen slot before enabling recording/live. BGRA8 alone does not
admit arbitrary SDR/HDR. No general desktop, real-room latency, pressure/4K/thermal
or physical output validation is implied. Earlier Web/mobile/Apple/mixed/export
limits remain. OverallTodo; independent implementation work is available.
Evidence: work/task155-screen-source-{durable-proof,decode-proof,recorded-check,
scope-correction,verification,final-rehash,next-work}.json.


### Session joins before Screen dispatcher shutdown (169)

The normal Windows close path now sends the session Stop while Slint still
pumps. The UI-owned SessionClose retains the actual native thread, joins only
after that thread is finished, then clears normal source choices after Consent
and all session-owned selection clones have retired. ScreenUi cannot begin its
queue shutdown until that barrier, the real picker return and its preview join
have all completed. Sending Stop or observing a source-stop flag is insufficient.
An early close before thread attachment waits; setup failure with no worker has
a distinct retirement path. Repeated close sends one Stop and retains the owner.
Worker I/O/panic errors survive the real join and reach the launch result.

Normal model rendering and room-command submission stop once the close begins,
so a queued snapshot cannot clear the closing busy state or reopen a room. Normal
close stays in Slint's event loop. Exceptional backend exit keeps the queue and
pumps native Windows messages while the session finishes, before the final
ownership fallback. No deadline permits detaching a source. The main native
actor JoinError is now propagated rather than discarded. Android and other
platform close ordering was not otherwise changed or newly device-validated.

Five targeted ownership tests pass, including late attachment, held real exit,
failed selection retirement, cached I/O/panic errors, Drop join and failed setup.
I/O and panic share one test. Three actual UI scenarios also pass: two modes of
one Screen test and one normal-launch test, eight selected test executions in
seven Rust test functions. Unchanged earlier source/codec/Android cases were not
repeated. A caught synthetic worker-panic diagnostic is expected in the owner
test and is distinct from a native process crash.

Both Screen modes create a real Slint UI and two new own-PID640×360 targets:
one actual Screen source through the normal Recorder Take and one actual local
preview. The normal Screen Consent snapshot is used; no normal recording UI is
enabled. Own-PID test interop replaces the already checked system picker, and
a held fixture worker replaces the full core actor for these two cases. The
mixed preparation mode adds synthetic microphone/camera factories directly to
the fixture Take, without opening physical sensors. Finalization is cancelled
and resumed. Stop reaches both synthetic threads before either is released.
Three20ms fixture callbacks run while both are held, and three more while only
the camera remains held; selection and queue stay owned and unretired. These
are observations, not native close-time guarantees. After every actual join,
Recorder/Consent drop, runtime drop, then UI selection retirement occur in order.

The active mode interrupts a real static Screen Take after durable media exists.
One measured source frame produces five explicit held pictures; two preserved
segments span2000000+500000µs and remain incomplete. No new export/codec/color
claim is made. Across the two successful Screen modes: four actual native
capture joins, two Screen-source joins, two preview-thread joins, four leases/
four Close, zero Close errors; sessions/pools/handlers closed, creation queues
shut down and all four synthetic target threads joined. Failed-fixture joins
are excluded from these totals.

The third case calls the normal launch_with using the actual native session
thread, core actor, system lifecycle monitor and native WM_CLOSE callback with
a new private profile, no source/room. It returns successfully only after real
worker retirement, and the Store reopens the same profile afterward. It runs
from the frozen native-bin test harness. The normal product EXE is built here,
not started. Its x64 frozen copy is56541696B/SHA256
43cf94bc6874ce3106c8239278e20824ddc74a64aa5a1d47ef5a92a771ee92ce.

Two completed test builds and the normal Windows dev build pass offline/locked/
jobs2,opt0,debug/overflow checks enabled. Normal build56.13s, five warnings:
three existing and the intentionally unused standalone-probe entry points
screen_ui::bind/SessionClose::without_session. An initial legacy PowerShell5
wrapper aborts on native Compiling stderr without a Cargo build-finished/exit
receipt; compiler outcome is unrecorded. PowerShell7 fixes the wrapper. An
initial Screen test exits101 at a premature Slint raw-HWND request; resolving it
inside the resumed UI loop passes. Initial logs/root/binary remain. The warning
evaluator is corrected to read rendered stderr rather than count only structured
messages; no native action repeated for that evaluation. All current contracts
pass; all attempts green=false. No native crash observed.672inputs are frozen
before the final builds and remain unchanged afterward.

This closes the session/dispatcher ordering gap. Next: explicit preview-to-session
handover and typed normal Screen consent, supported SDR/HDR/color admission, then
normal UI recording and the separate RTC Screen live slot. Current BGRA8 alone
still admits no arbitrary color/HDR source. Existing strict quality/clock/cadence/
camera/Android/protocol boundaries and earlier physical/mobile/Apple/mixed/export
limits remain. OverallTodo; independent implementation is available. No real
desktop/sensors/room/peer, SDK/device suite, cache cleanup, foreign process stop,
upload, attachment, commit or deployment. Evidence:
work/task155-session-close-{recorded-check-final,verification,final-rehash,next-work}.json.


### Selected preview handover to normal Screen consent (170)

The normal Screen binding now shares the Recorder's source-choice owner. Its
trusted admission boundary pins an immutable Screen to the exact volatile
Selected lease and current UI generation. A new picker result is a new identity,
even for the same window. No HWND/title or persistent target identity is added.
Ordinary UI callbacks cannot assert SDR or override unknown color. The trusted
ordinary color adapter is still absent, so normal Screen originals and RTC live
remain disabled. BGRA8 storage alone still establishes no SDR/HDR contract.

Explicit authorization stops preview and keeps a cancellable pending handover.
The choice commits only after the actual preview/native capture join, then
rechecks generation, selection identity, the room lock and the eight-source
limit under the shared choice mutex. Room opening and source edits are blocked
while pending; native shutdown remains available. A queued model snapshot cannot
erase the pending busy state. Revoke, selection change and close invalidate the
pending admission. Neither choice, freeze nor reauthorization opens capture.
A reserved source cannot reopen local preview. Generic DeviceUi removal updates
Screen reservation after releasing the choice mutex. Immutable room snapshots
and existing source/quality/clock/cadence/codec rules are retained. Extra Selected
clones retire before the established SessionClose/dispatcher barrier.

Eleven selected test executions in ten Rust functions pass: eight existing
source-choice regressions and three UI scenarios. One source-choice case only
parses Android IDs as data; no Android platform/SDK/device suite is run. Both
Screen modes use new own-PID640×360 synthetic targets, normal Screen bindings
and source rows, and real native capture/preview joins. Own-PID test interop
replaces the system picker; only the known opaque synthetic scene receives test
SDR admission. No real desktop, camera, microphone, room or peer is opened.

The handover mode rejects missing/wrong/stale admission, cancels before join,
rejects a room-freeze race after join, then hands the same Selected lease to
normal source choice after its third actual preview join. It checks DeviceUi
removal, explicit reauthorization without another capture and immutable Screen
Consent. A normal Recorder Take then opens that exact selection. Its held
fixture worker replaces the full core actor and uses synthetic room time. Native
WM_CLOSE interrupts the active Take: five held pictures and two incomplete
segments2000000+500000µs remain. There is no new decode, color, mixed-session or
real-room timing claim.

The pending-close mode dispatches Slint CloseRequested synchronously through the
normal registered close callback. It cancels pending ownership before commit,
opens no original and actually joins preview/session before queue retirement.
Its session is an owned shim, not a full core actor. This event is explicitly
distinguished from native WM_CLOSE. The separate normal launch_with test uses
the actual native session/core actor/system monitor and native WM_CLOSE with a
fresh private profile, no source/room; the Store reopens after retirement. Both
launch and Screen modes run from the frozen native-bin test harness. The normal
product EXE is built, not started.

Current successful Screen modes total five native capture joins, four preview
thread joins, one Screen-source thread join, five frame leases/five Close and
zero Close errors. Pools/sessions/handlers, queues and all four own target
threads retire. Totals exclude prior runs and failed fixtures. Two earlier
pending-close fixtures exit101: asynchronous WM_CLOSE may run after a queued
poll and a valid metadata commit; stopping the timer also leaves queued work.
Neither opens original capture. The checked synchronous close fixture corrects
the test ordering, with no product source change. Both failed roots/logs/binaries
are retained. Current cases pass; all attempted runtime cases green=false.

All three test builds and the normal Windows dev build pass offline/locked/jobs2,
opt0/debug/overflow checks. The test builds each report ten rendered warnings;
the normal build2m18s reports three existing warnings. The frozen normal x64 EXE
is56645120B/SHA256
84ceed51c73c5822fc6831a27cdff75b4f684d6d644da4f249c064df609dc629.
674 source inputs are frozen before the checked builds and remain unchanged:
640b3bf5ceacd9c43904a75c66796d7c7981e3c9c469eaefae937f9b6707a7bd.
No new native crash/hang event or remaining own GUI/SDK process is observed in
the bounded host check; this is not a general driver-stability claim.

Preview handover and typed normal consent plumbing are now implemented. Next:
actual supported color admission for ordinary picked content, then normal Screen
original/live enablement and the distinct RTC Screen slot. Current full-actor
smoke has no source/room; mixed normal-actor/transport acceptance remains open.
OverallTodo, independent implementation available. Protected inputs and earlier
Web/mobile/Apple/physical/export and mutable/transitive evidence limits remain.
No SDK refresh, cache cleanup, foreign stop, commit, deployment, upload or
attachment. Evidence:
work/task155-screen-handover-{recorded-check,verification,final-rehash,next-work}.json.


### Per-frame guarded FP16 SDR original selection (171)

Ordinary picker selection now offers a normal Screen original factory with a
per-used-frame color guard. The UI explicitly advertises8bit SDR. It is a
supported compositor-output subset, not a static declaration that the target
application or physical display has no HDR. Selection/Consent still opens no
capture. Native capture starts only through the normal Recorder Take.

The original path requests WGC RGBA16F and uses a same-format staging texture.
Each used frame must have finite RGB components in[0,1] (signed zero accepted)
and alpha exactly1.0. Linear scRGB/709 is transformed through the sRGB transfer
to tight BGRA8, then the unchanged NV12/709 encoder boundary. Every component is
validated before the frame is published. Negative/extended/NaN/Inf values or
transparency reject the whole frame and end the source with a visible error;
existing interruption handling preserves partial originals. There is no gamut
clamp, exposure change, tone mapping, alpha discard, scale or crop. No raw target
scene/high-bit-depth/HDR-fidelity claim is made for the explicit8bit output.

The interpretation follows the Windows canonical DWM linear scRGB convention;
applying that convention to the requested WGC FP16 compositor surface is the
documented implementation inference. Microsoft recommends FP16 to avoid HDR
capture overclipping and describes extended scRGB values and linear float
formats. References: [screen capture](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture),
[Advanced Color](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range),
[display color conversion](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/converting-data-color-space).
An SDR display may already have transformed/clipped an application's scene
before capture; this adapter validates captured compositor pixels, not that
upstream application scene or physical display calibration.

The preview retains its separate BGRA8 path and supplies no original pixels.
The guarded original has two FP16 pool slots and one FP16 staging texture,
up to66355200bytes per4K texture, excluding driver-private resources. This format
doubles texture storage/bandwidth relative to BGRA8; no thermal/performance
improvement is claimed. CPU output/geometry limits and the existing64MiB cadence
bound stay unchanged. A fixed15361byte transfer table avoids per-pixel powf and
adds no dependency. Unsupported native format/device operation fails explicitly.

The normal picker-result branch binds the guarded factory to Selected identity
and generation. Explicit source consent still waits for actual preview join and
rechecks room lock/capacity. Revoke cancels the old pending generation, then may
offer a fresh guarded policy for the same selection; this neither restores
consent nor starts capture/preview. All selected clones retire before the
established169SessionClose/dispatcher barrier. Camera/Android/clock/cadence/
codec/protocol and immutable source limits are retained. RTC Screen remains open.

Six selected executions in five Rust functions pass. Two pure tests enumerate
all65536binary16 RGB encodings and all65536alpha encodings, independently expand
IEEE values, check transfer/order/geometry, and reject extended values. The two
new own-window UI modes run normal picker-result/Consent/source plumbing without
test SDR confirmation. The actual native FP16 probe compares135200flat own-window
pixels/405600RGB channels, maximum deviation0at tolerance1, with opaque alpha;
no raw image is saved. A gray patch detects missing linear-to-sRGB conversion.

The guarded original reuses the exact selection after three actual preview
joins, through normal Recorder Take, with a held worker replacing the full core
actor and synthetic room time. Native WM_CLOSE preserves5held pictures and two
incomplete segments2s+0.5s. Pending close uses synchronous normal Slint
CloseRequested and a shim session, no original or commit. A legacy known-SDR
handover regression and separate normal launch_with/core actor/system monitor/
native WM_CLOSE/private Store reopen also pass. The legacy fixture's unchanged
170scope labels describe that fixture, not current global product availability.
All4UI scenarios use the native-bin test harness; normal product EXE is built,
not started. Full normal actor mixed/source/transport acceptance remains open.

New guarded cases total6native capture joins (directFP16probe1,preview4,source1).
The legacy regression adds4; all current cases total10native capture joins,
7preview-thread joins,2Screen-source joins,10leases/10Close/0Close errors,all6own
target threads joined and all creation queues retired. Pure rejection tests are
not native HDR-display evidence. Actual physical HDR/WCG/cross-display behavior,
color calibration and upstream scene fidelity remain untested. No new codec/
decode/physical clock/thermal or general driver-stability acceptance is claimed.

Test build1m59s/11warnings and normal Windows dev build51.18s/3existing warnings
pass offline/locked/jobs2,opt0/debug/overflow checks. No current build/runtime
failure. Earlier169/170failures remain recorded as earlier evidence. Frozen x64
normal EXE56676352B/SHA256
538691bb2236396fe2215501b2539c90487ec978555230ada9eeb834ca1f30fe.
678inputs frozen before both builds and unchanged afterward, source hash
14b9251c5018de08a92b9b8dd03a074389ed77766ea2f4a531fb9fb801e8d92b.
Before edits5347prior declared files/3480954477B matched. Protected inputs,
dirty main and earlier immutable/mutable/transitive evidence limits remain.

Next: distinct RTC Screen live permission/slot/owner and full normal actor
mixed source/original/live/Stop/disconnect/replacement checks. Independent work
is available, overallTodo. No real desktop/sensors/external room/peer, SDK/device
refresh, cache cleanup, foreign stop, commit, deployment, upload or attachment.
Evidence: work/task155-screen-color-{research,recorded-check,verification,
final-rehash,next-work}.json.


### Independent encoded RTC Screen sending capability (172)

The core now has distinct Camera and Screen handle types with independent
room-local feed instances. Both reuse the bounded encoded Video mechanics;
Screen is not a Camera instance or Camera slot. Each defaults disabled/unoffered,
requires explicit adapter enablement, invalidates old revisions and predictive
chains on pause, and prevents an old Stop/Drop from retiring a replacement.
The original queue bounds remain1MiB/frame,4MiB/32frames,128NALs; one encoded copy
is shared by peers. Config/frame failures use the matching role's status/error.
This supplies no OS capture, encoder or decoder by itself.

Scope.screen, Snapshot.liveScreen and peer screenError carry the separate
capability/status. Mesh keeps independent camera/screen/audio producers. With
Screen enabled before negotiation, only outgoing slot2 becomes sendonly; camera
and microphone can remain inactive. The existing H.264 AVCC/RFC6184 single-NAL/
FU-A packetizer is shared, with at most1200payload bytes. Each slot retains its
own SSRC/random RTP offset. A separate optional Screen sender-clock track uses
the same room origin/CNAME; only bound matching SSRC reports are rewritten.
The existing audio/camera timing array and semantics remain intact.

Room signaling now sets sharing from actual Screen publication independently
of camMuted/micMuted. livePaused is true only when all three feeds are inactive.
Screen worker failure cannot become camera_error. Existing stale-envelope and
room/profile-lease ownership rules apply. Link close completes before its RTP
worker is aborted/awaited; room retirement disables the Screen feed. The offered
capability remains sticky through pause/reconnect. An initially inactive room
still requires future renegotiation for late enablement. Already transmitted
packets cannot be retracted by pause; stale/queued future publication is rejected.

28selected Rust test executions/functions pass:9feed,1packetizer,9timing,6mesh,
1media-state,1Screen wire and1existing audio/camera wire function. Six functions
are new. Both wire functions run both SDP roles. Actual local ICE/DTLS/SRTP/SRTCP
Screen tests check inactive audio/camera, sending slot2, reassembled complete
key-picture payloads/SPS/PPS, pause/resume/stale revision, old Stop, independent
camera permission and Screen CNAME/SR presence. They observe128/125RTP packets
and1sender report per role. Data is synthetic AVC-shaped payload, not codec/
decode/capture proof. The prior audio/camera wire timing regression also passes;
no physical synchronization or latency guarantee is implied.

Four successful loopback role cases confirm8owned Link/runtime closes. Failed
fixtures are excluded. No native capture join, GUI, device, codec or real room/
external peer is exercised this turn. The first feed fixture wrongly expected
pause/resume to erase old diagnostics; explicit preparing is the existing reset.
The first Screen wire fixture required a trailing CRLF removed by SDP section
splitting; complete line-token checks correct this. Both assertion failures,
logs/binaries/snapshots remain. All production and prior regression source bytes
are identical across both test-only corrections. Current cases pass; all runtime
attempts green=false. No compiler failure or native crash observed.

Three core test builds pass (each1existing server dependency deprecation warning).
Normal Windows dev build1m31s/3existing warnings passes offline/locked/jobs2,
opt0/debug/overflow checks. Product EXE built,not started:56695808B/SHA256
f9f68245835bbe0f807ad8cb535345797b55ee21de43e49b86b01a56c7989bed.
680declared inputs are frozen before checked builds and unchanged afterward;
source hash3db7c5f7ee7f0f13918b12d2464cef32752b914cb7e5b195c36b10a4188f3534.
Baseline5460prior declared files/3603229716B matched before edits.

The normal native live Screen producer, explicit live-permission UI and separate
Screen reception/playback are still absent; the ordinary client's Screen slot
therefore stays inactive. Guarded SDR originals from171are unchanged. Next:
bind native guarded capture/encoder to Screen with one Selected owner, idle live
capture joined before Original Take takeover, then nonblocking admitted original
frame/hold taps during Take. Never use preview RGB as original, duplicate capture
or relabel Camera. Preserve explicit original quality and all color/clock/cadence
gates. Add separate received Screen presentation and full normal actor mixed
original/live/Stop/disconnect/replacement checks after ownership is implemented.
OverallTodo; independent implementation remains. Earlier Web/mobile/physical/
Apple/export and mutable/transitive evidence limits remain. No SDK/device or
broad suite, cache cleanup, foreign stop, commit, deploy, upload or attachment.
Evidence: work/task155-screen-live-{recorded-check,verification,final-rehash,
next-work}.json.


### Native Screen live producer and explicit permission (173)

The normal Windows client now offers a separate Screen-live checkbox after the
guarded SDR source has been admitted. Original consent alone does not enable
live output. Consent.bind_screen runs before initial room/SDP negotiation;
the room binds the distinct core Screen handle. Pause/resume affects only that
feed. Camera identity, camera mute/slot and original quality remain independent.
Changing/removing/reconfirming a disconnected selection clears its live request.
Room close retires this permission with the actual recorder/Consent lifetime.
Late enablement of an initially inactive negotiated slot still needs future
renegotiation and is not offered by this UI.

IdleScreen owns one guarded FP16 capture for the immutable Selected identity.
Original preparation signals its publication/capture stop and awaits actual
source, capture and encoder retirement before opening the same lease. A second
capture is rejected Busy. During Take, the existing strict QPC/color bridge and
original cadence feed admitted NV12/presentation holds into a lossy independent
live tap. No second capture, preview RGB or original geometry/quality rewrite.
The original source also wakes at bounded intervals while prepared so a resumed
live feed can restart on unchanged content. Source retirement closes its tap.
Live encoder failure has no error return into original capture or its writer.

The shared native encoder mechanics now accept separately typed Camera/Screen
constructors. The internal common Video engine does not relabel Screen as Camera.
Screen has explicit SDR/709 encoder media attributes and the existing Screen
SPS/VUI signaling. Its live profile fits within640x360, preserves aspect subject
to even dimensions, never upscales, admits at most15fps and targets750000bit/s.
The queue holds one replaceable small image and a small held image; the encoder
keeps bounded lookahead. With the single admitted producer, at most five small
NV12 image copies can coexist across queue/hold/current/lookahead/conversion
(1728000bytes at640x360), excluding existing codec/native capture buffers.
Original FP16 textures, strict source/cadence buffers and encoder limits are
unchanged. This is not an overall GPU/process memory bound.

Static live presentation repeats a cached small image at500ms intervals on the
room-origin clock, requests IDR at2s presentation-time boundaries and rejects
stale permission revisions before encoding/publication. These are live
presentation timestamps; original captured QPC/source times remain intact and
original holds retain their existing provenance. Pause clears future core
publication immediately; already transmitted packets cannot be recalled.
Actual joins retain all Selected clones before the existing169 session/UI
dispatcher shutdown barrier. No timeout is treated as a successful join.

26targeted test functions pass:6shared encoder/camera,8choice/consent,4source
lifecycle,7recorder and1new own-window integration. Two functions are new.
The actual guarded capture/H.264/original integration uses one new fixed own-PID
window and synthetic session clock, directly driving adapters/Take. It observes
one captured frame per capture, six initial live access units and two IDRs with
2019480us spacing; static idle pause/resume, original takeover, static Take
pause/resume, forced live-only failure and return to idle all pass. Four actual
capture joins/four source-thread joins, four frame leases/four Close/no Close
errors, one target/creation-queue thread joined. Original keeps seven held
pictures in two saved Screen segments (2s+1.372667s,4226bytes total). Saved
metadata, media sizes and hashes are independently checked. No raw image saved.
The new Slint controls compile; this turn does not click them in a normal UI.
No current decoder/transport/full core actor with Screen/mixed peer acceptance
is implied. Existing172 core wire evidence and171 exhaustive color evidence
remain earlier evidence, not repeated tests.

Three native test builds pass (11existing warnings each). The first two were
superseded before any runtime test to add time-driven IDR and explicit Screen
SDR media attributes; their snapshots/binaries/logs remain. The checked test
build and normal Windows dev build use the682frozen inputs, source hash
0f72294095687ebc7863914c5c06903bb215f3127c26fa38d39e007727f304fb. Normal build44.70s/3existing warnings passes
offline/locked/jobs2 with debug/overflow checks. The normal x64 EXE was built,
not started: 56907776bytes, SHA256
92fecf32a6886fd66d756d1ef873e85ebf389680ff4c31ca970f8da3458400f7. No current compiler/runtime failure.
Earlier failed attempts and mutable/transitive evidence limits remain retained.

Report: work/task155-screen-producer-verification.json. Separate Screen receive
direction/decoder/presentation and full normal actor original/live/Stop/
disconnect/replacement sessions remain open, followed by compatible Web/native
peer acceptance. Current normal native Screen negotiation remains sendonly.
Prior physical Edge/thermal/sensor/Apple/signing/HDR/WCG/cross-display/calibration/
Web/export/import/retirement limits and Android capture gates remain. No SDK or
device refresh, real desktop/sensor/external-room capture, foreign process stop,
cleanup, commit, deployment, upload or attachment in this turn. Overall Todo.


### Separate native Screen reception and presentation (174)

The normal Windows room now owns a distinct incoming_screen::Screen capability,
separate from its incoming camera Video instance. It reuses the bounded incoming
video engine, H.264 assembler, software decoder and presentation rules without
sharing source rows, revisions, pause, errors or queue contents. It opens no
capture device or original file. Normal non-Windows builds keep this unavailable.
Windows incoming Screen viewing starts with the room and has its own pause/
resume button and Screen-labeled rows. This does not grant outgoing Screen or
camera capture permission; the173 outgoing checkbox remains separate.

The previous receive classifier accepted the first arriving video as camera.
Link.remote_slot now resolves the actual receiver track handle through the
MID-ordered negotiated transceiver slots. No remote track ID/label or arrival
order supplies its role. Unknown handles/kind mismatches fail the link instead
of becoming camera frames. Mesh routes slot1 to camera and slot2 to Screen,
with separate owned RTP readers. Audio/camera/Screen directions independently
combine send/receive capability into inactive/sendonly/recvonly/sendrecv.
Screen reception alone can offer recvonly, without local Screen capture.

Playback Port owns the additional Screen decoder task. It closes audio, camera
and Screen feeds before awaiting any owner; cancellation retains the tasks and
binding until actual completion. Both video roles use the same owned decoder
mechanics and audio-clock scheduling. Old binding/decoder output cannot retire
or publish into a replacement. Session reconnect clears Screen sources and
retires its reader with the Link. The169 normal session/selection/dispatcher
barrier and173 one-capture live/original owner remain unchanged.

Each role retains at most3peers x3encoded units,1MiB/unit, plus one320x180 RGB
row per peer and the existing bounded pending presentation. Across both roles
the queued encoded-unit budget is18MiB, and at most6software decoder instances
can coexist. Codec/native/UI allocations are additional; this is not a total
process-memory or CPU bound. H.264 Baseline admission remains <=1280x720; UI
conversion/publication <=320x180 and10fps. Missing/unsupported color remains
explicit diagnostic monochrome. No hidden increase of those limits to accept
larger Web Screen streams, and no original quality/resolution change.

38targeted functions pass:3incoming camera queue/lifecycle,2new Screen state/
Port lifetime,1new role-wire,7RTC,6mesh,5H.264,1prior Screen-send wire,
12native decoder/scheduling/lifetime and1new native UI/codec function. Five
functions are new. Both wire functions run both SDP roles over actual local
ICE/DTLS/SRTP. The prior sender regression also verifies SRTCP SR/CNAME. The new test sends Screen first and camera second from the
same peer: each role receives1camera/3Screen units in its own bounded feed.
The earlier Screen-send regression observes126RTP packets/1SR/CNAME per role,
pause/resume and camera_allowed=false. Four successful wire-role cases/eight
awaited owned Link/runtime closes, plus separate RTC lifecycle regressions.
The wire payloads are synthetic AVC-shaped bytes, with valid bounded SPS;
they are not OS-decoded pictures or a full Mesh/core actor/peer acceptance.

The native tests cover an old held Screen decoder, cancelled actual join and
new binding while the old owner returns. Its stale output/drop cannot clear
the replacement; Screen pause leaves the camera image live. The UI/codec case
uses synthetic NV12 -> actual SDR H.264 encoder -> normal Screen decoder owner
and separate shown Slint model, twice through pause/resume. Eight encoded
access units,320x180 output, confirmed color path (not monochrome). Gray mean
99.997552 vs independent inverse709/sRGB expectation100.487212, absolute mean
error0.489661 within the4-code tolerance. This is a mean on a synthetic gray
fixture, not maximum per-pixel error, physical calibration or HDR acceptance.
Direct UI callbacks verify independent camera/Screen pause and relabeling of
both rows after a participant rename/disconnect. Both bindings release after
their actual owners return. The test opens its own Slint window and populates
models; no mouse interaction, event-loop render receipt, scanout or normal
full session is claimed. No captured screen/sensor content or raw image saved.

One initial core test build failed with E0271: sender and receiver join handles
had different result types in one teardown iterator. Separate typed abort/await
loops fix the new test. Product and prior-test bytes are identical across this
correction; failed source/logs remain, no failed-build executable was staged.
The checked core test build, native test build and normal Windows dev build
pass with respectively1existing server deprecation,11existing and3existing
warnings. Recorded completions: Finished `test` profile [unoptimized] target(s) in 57.60s; Finished `test` profile [unoptimized] target(s) in 1m 59s; Finished `dev` profile [unoptimized] target(s) in 1m 18s.
All final builds use685frozen inputs, source hash2713418f380644c5adf1c86d426db4f4df54f39f4335e629ed11c8e05bbb5f78,
offline/locked/jobs2,opt0/debug/overflow checks. The normal x64 EXE was built,
not started: 57207808bytes/SHA256
e3cdde18265c4a2175166ecfc30eee9a2d1317fd225fc6caf52ca04a7814570e. Current final cases pass; all build
attempts green=false because the initial test-only failure is retained.

Report: work/task155-screen-receive-verification.json. Next: normal full core
actor with Screen original/live/receive plus camera/audio, real room state,
Stop/disconnect/replacement/reconnect; UI outgoing consent/close; compatible
Web/native peer acceptance. The lower-level wire and native codec/model cases
do not yet form one full RTC->OS decoder->normal session proof. No SDK/device,
unchanged source/color/capture/broad suite or physical sensor test repeated174.
Earlier173capture/original and172sender evidence remain earlier evidence.
Prior physical Edge/thermal/sensor/Apple/signing/HDR/WCG/cross-display/calibration/
Web/export/import/retirement limits and Android capture gates remain. Foreign
Cargo activity was observed and left untouched; no global host quiet claim.
Dirty main, .env, manifests/Cargo.lock, keys, old APK and prior evidence retained.
No cleanup, external messages/rooms/peers, commit, deployment, upload or attachment.
Overall Todo; independent implementation and acceptance work remains.


### Normal native Screen/camera/audio session integration (175)

One new explicit Windows integration function drives two normal run_with_media
actors, the normal media_recorder factory and source_choices Consent, real local
coordinator HTTP/WebSocket state, Mesh and actual ICE/DTLS/SRTP media. The host
uses guarded FP16 capture of a newly created own fixed window plus synthetic
camera/microphone adapters; the second native participant uses synthetic camera/
microphone adapters and its own archive. No physical camera, microphone, desktop
or speaker is opened. Audio passes through the normal Opus encoder/decoder/mixer
to an explicitly silent test output. Camera and Screen use actual native H.264
encoders and normal software decoder owners. These are two Windows native peers,
not a Web/native, mobile, Apple or physical-device interoperability acceptance.

The regular all-participants source/archive readiness and common record.prepare,
record.start, record.stop paths are exercised. The first normal Stop finishes
three host sources and two guest sources as Saved. After both application actors end, reopening and scanning the
host archive verifies complete coverage and media checksums for all three kinds.
The test then pauses/resumes Screen independently of ongoing camera/audio,
pauses only the remote Screen view, disconnects through the actual room owners,
waits for both old video rows to retire, changes the guarded own-window selection,
explicitly grants Screen live again and reconnects the same saved room/participant.
Both camera and Screen obtain new stream identities. A second take is interrupted
by normal disconnect; saved partial segments remain, and every first-take segment
descriptor/checksum remains unchanged. Selection is unlocked only after room
closure; both selected items are idle before release and both own target/creation-
queue threads are joined. This observes the normal lifetime boundary, not a new
numeric count of internal capture/codec/link joins or a cancelled-close stress
test; earlier169-174 cancellation/generation proofs remain separate evidence.

Decoded Screen images have actual RTP timestamps, a fresh output association
and a received sender clock at initial and reconnected reception. Observed
thumbnails: 320x180 and
320x180;
monochrome=false in both. Non-silent samples reached the synthetic output:
87360 initially and
552000 after reconnect. These are
software publication/output observations, not DAC position, scanout receipt,
physical AV synchronization, calibrated color/HDR or latency measurements.
The fixture camera is explicitly320x180/10fps; production selected camera
profiles and original Screen geometry/quality/color/clock/cadence remain intact.

Nine targeted functions pass: the new full session function and eight existing
source-choice/consent regressions. The regressions used the earlier final test
binary; only the new function changed for the selected run. The first compile
attempt failed with three E0603 diagnostics (private session module instead of
public exports) and one E0624 (private store helper). The test now uses public
exports and the ordinary Archive command. A successful checked build was
superseded before execution to follow actual receive defaults and coordinator
readiness, require a fresh sender-clock association and await both Stop results.
The first executed session failed in fixture archive selection: the selected
test directories did not exist. Creating those fresh fixture directories matches
the ordinary picker contract. The next run passed first Stop/live pause but
correctly received Busy when the test tried to reopen the still-owned archive
while the application actor was disconnected. The fixture now compares its own
finalized files read-only and waits for both actual actor shutdowns before
acquiring a new Archive for full scan. The exclusive lease remains unchanged.
Both failed source snapshots, binaries, runtime roots and
logs are retained. Product and previous tests did not change in these corrections.
All selected final runtime cases pass; not all attempts were green.

686 inputs frozen, source hash 84393d7fff52816dc70540f62ddafff93ee1ae239e29af08ce306fb1a992b960.
Frozen selected native test and local coordinator binaries were run; the normal
x64 product EXE was built but not started: 57207808
bytes / SHA256 c2ab782aa64ebf259e08be422a9453679c12b013ac6c7a418ec5dcac040c5e1f. Builds are offline/locked/
jobs2, opt0 with debug assertions and overflow checks. Existing warning counts
and actual durations are in the recorded build receipts. The server's production
inputs are byte-identical across the test-only refinements. The isolated own
coordinator is terminated only after the native test process has ended; that
server-process stop is not claimed as a graceful server shutdown.

Report: work/task155-screen-session-verification.json. All declared current and
carried pins are rehashed separately; historical transitive evidence is not fully
rehashed and the earlier124 mutable-binary limit remains. Three existing docs
retain before-copies and historical sections. No broad/SDK/device suite, physical
Edge/thermal/HDR/color calibration, sensor, Web or Apple acceptance is inferred.
Android capture gate remains false. Dirty main, manifests/Cargo.lock, .env, keys,
old APK, user/private data and previous immutable evidence are preserved. No
foreign process stop, cache cleanup, external room/peer, upload, commit, deployment
or attachment. Overall Todo: ordinary outgoing Screen consent/close UI acceptance,
compatible Web peers and the remaining original task phases still need work.


### Production Screen consent input and normal active close (176)

ScreenLiveControls is now one shared Slint component for the Studio screen section
and a small programmed input fixture. It retains the separate live checkbox,
bounded profile explanation, status/error and pause/resume button. The Studio
forwards the same properties and callbacks. Both enabled state and callback
forwarding now use the same private choose/toggle permission conditions. A
programmed Space event to retained focus had emitted a fifth toggle callback
after the widget was disabled during close. The existing DeviceUi closing guard
already rejected that action; no resumed capture was demonstrated. The component
boundary now rejects it as well. No core source permission, room, capture, color,
clock, quality, original format, queue or Android capture gate was loosened.
The empty-recorder label now says no source is authorized instead of incorrectly
listing only camera/microphone. A cfg(test,windows) launch hook does nothing
unless the explicit fixture installs its own scenario.

The selected new function runs the actual normal launch_with UI, normal
run_with_lifecycle actor, media_recorder factory, volatile Consent and169
SessionClose/ScreenUi dispatcher boundary. One newly created own fixed window is
admitted through test-only own-PID interop and the normal guarded SDR policy.
Original authorization uses the normal Studio callback. Programmed Slint pointer
and keyboard events target the same production control component in a separate
small fixture window, whose properties/callbacks bridge to the real Studio.
This verifies the shared widget input path plus actual normal bindings/owners;
it is not an external OS-mouse click through the Studio ScrollView, a repeated
system picker, physical display scanout or normal standalone product-EXE launch.

Checkbox is disabled before Original consent; on/off/on yields exactly
3 choices and stays locked in the room. Original
consent alone does not grant live send. Four Space activations pause/resume live
before and during Original capture; the first Original still finishes complete.
A second active take is closed through Slint CloseRequested and the actual normal
close callback. Closing inputs forward no additional choose/toggle events.
380 scenario timer ticks, 2 after close, and the
existing UI loop continue until the normal session thread joins. Selection is
retired once, then the creation dispatcher shuts down. The private profile and
archive reopen only after launch returns; the own target thread joins. First
Screen take: 2 segments, complete verified coverage,
zero scan issues. Interrupted take: 1 saved
segment(s), explicitly incomplete. Durable final tails are not invented.

15 selected functions pass: new input/active-close function,8 existing consent
regressions,5 SessionClose lifetime/error tests, and1 existing normal launch
smoke. The smoke separately posts native WM_CLOSE to its own window with no room
or source, awaits the actual normal actor/thread, and reopens the private profile.
It verifies the no-scenario hook path; it does not turn the active-close input
case into an OS-mouse or active native WM_CLOSE acceptance. No physical sensors,
desktop capture, audio output device, external room/peer or Web interop are used.
Earlier175 mixed native transport/codec/original and169-174 cancellation/capture/
color evidence remain earlier evidence, not repeated broad suites.

The external Computer Use runtime failed three getState initializations with
"failed to write kernel assets: path not found (os error3)", including a retry
after one reset. Skill/guidance/API/confirmation instructions were read; no app
input was issued through that runtime. External mouse/picker acceptance remains
open. The first compile attempt failed because the new macro imported the shared
Slint file relative to the wrong directory; the import now resolves relative to
the test file. Product inputs stayed unchanged for that correction. The first
executed input fixture reached closing then failed its fifth-toggle assertion
and did not end. Only its exact pinned own process was terminated; failed-run
capture/codec/owner joins are not claimed. Native wrapper then ended its owned
local coordinator. Failed binary, root, snapshot, logs and stop receipt remain.
The selected test now catches its timer assertions, requests normal close and
fails outside the event loop after actual owners retire. Product fix is the
shared callback condition above. All selected final cases pass; all attempts
were not green. No foreign process was stopped.

688 frozen inputs; source hash 9c81cbe2f67b87bf56b897159a7fa6a5a1d24dda070233cf4afb234b4c305508.
Successful native test builds and the normal Windows build are offline/locked/
jobs2, opt0 with debug assertions and overflow checks. The already pinned175
local coordinator binary is reused after checking every declared server/core/
manifest/lock input remains byte-identical. No server/SDK/device rebuild was
needed. Normal x64 product EXE built, not started: 57236992
bytes/SHA256 1ff5c6ec5f66279dc2f42f05b8aac3c47140655f31cbff88aa5c672c68ad3ea7. Own coordinator process is
terminated after the native test exits, without claiming graceful server shutdown.

Report work/task155-screen-consent-verification.json carries exact builds, cases,
profile, saved media hashes and lifecycle evidence. Three docs retain before-
copies. Dirty main,.env,manifests/Cargo.lock,key,old APK/user/private data and
previous evidence are preserved. All declared final pins are rehashed separately;
historical transitive evidence and earlier124 mutable-test-binary limits remain.
No cache cleanup, upload, commit, deployment or attachment. Overall Todo: compatible
Web/native Screen peers and remaining platform/physical task work continue;
external mouse/picker and physical AV/color/HDR/Edge thermal/sensor/Apple evidence
are still open, with Android capture gate=false.


### Explicit compatible Web Screen live and normal mixed peers (177)

The Web Studio exposes an explicit, initially off "Screen-Live für Native ·
max. 1280×720" choice alongside the live-camera economy choice. Only the sent
Screen encoder is scaled; both source dimensions are considered, including
portrait/ultrawide sources, with the existing maximum15fps/1.5Mbit/s profile.
Original capture tracks are never constrained or replaced for this choice.
The existing default Web Screen profile remains available when it is off.
Native H.264 Baseline admission, bounded queues, geometry/color/clock/original
policies, source ownership and Android capture gate remain unchanged.

Screen attachment and profile work share the existing per-link parameter queue.
In compatible mode the source is detached while parameters are applied, and is
attached only after a successful profile update, for the still-current source,
unpaused state and active link. Before negotiation supplies encodings it stays
detached; after the local answer or remote answer the queued Screen work is
retried. Rejected parameters leave it detached with a visible live-profile error.
Changing sources or mode while a profile awaits cannot attach the obsolete source.
Already transmitted network packets cannot be retracted by a later choice.

20 selected Web mesh cases pass (13 previous and7 new parameterized cases):
4K/portrait/ultrawide bounds before attachment, pause/resume, pending negotiation,
rejected profile, retired link and replacement during an awaited profile. Tests
verify no applyConstraints on the shared originals. Typecheck and an isolated
production Web bundle plus existing offline-cache source generation pass;
7 output files stay in a new work directory, existing dist/client is untouched.
The production bundle is built, not served or published in this test.

One new native test function executes two SDP-role cases against the actual
production Web RoomClient/LiveMesh/Studio in headless desktop Edge157.0.4341.42.
It reuses175's normal run_with_media/recorder/Consent test actor, actual guarded
FP16 capture of a new own fixed HWND, native H.264/Opus encoders, actual normal
RTC/ICE/DTLS/SRTP and software camera/Screen decoders. Generated native camera/
microphone and generated Web canvases/oscillator replace real devices. Native
audio writes only to the explicit silent test output; the browser is muted.
Only a new own loopback coordinator and fresh private profiles are used.
The production Web compatibility button receives a programmed DOM click.
This is no external native mouse/system-picker, physical audio/scanout or
normal standalone native product-EXE acceptance.

In each role, Web Screen arrives before its camera exists and decodes natively
to320×180; camera and audio then arrive separately, with non-silent software
samples. Native Screen receive pause clears its frames while camera/audio
remain enabled. Web source3840×2160 remains unchanged with live scale3; replacement
1080×1920 remains unchanged with scale8/3 and decodes natively to101×180.
Actual reliable-channel closure rebuilds the mixed link; both reliable channels
reopen and new camera/Screen stream IDs decode. Web decodes native H.264 camera
and Screen plus nonzero Opus samples/energy before and after rebuild. Both normal
native actors retire media before selection release, reopen the private archive
after actor shutdown and join their own target/creation-queue thread. No numeric
internal capture/codec/link join counts are inferred. Selected mixed run45.758s,
no forced native stop, zero remaining owned child processes and zero Web
unhandled/CSP exceptions. Coordinator/Vite are ended after native completion;
graceful coordinator shutdown is not claimed.

Web-to-native pictures use the existing diagnostic monochrome path, preserving
the receiver's refusal to guess unsupported/unspecified color metadata. This
proves bounded H.264 reception and role/lifetime routing, not faithful Web color,
HDR/WCG, calibration, physical AV sync or full mixed parity. No Original take,
mixed Original ACK/transfer/export or crash-recovery case is run here;175/176
Original evidence remains earlier evidence. The original source settings and
unit contracts are retained, not a new end-to-end original-quality acceptance.

Two earlier failures remain: initial typecheck TS2367 kept a closed-state
narrowing across await; a shared current-link runtime predicate fixes it.
The first mixed setup supplied a native backend Origin different from the own
coordinator PUBLIC_ORIGIN and was correctly rejected before room/capture start.
Only the new runner now sends native HTTP/WS through its own Vite origin.
That failed native test performs ordinary owner/selection/target cleanup before
reporting its error; no forced native stop. Product Web/native bytes did not
change for the runner correction. All selected final cases pass; all attempts
were not green. Failed logs, binaries, snapshots and roots are preserved.

690 frozen inputs, source hash ce63c69f3469e62c4c03d909637e9f2f050555cd5e0424b739d8355fe0fc1e90. Native test build
offline/locked/jobs2/opt0/debug+overflow:2m11s,12 existing test warnings. The
native compilation inputs were byte-compared after the TS/runner corrections;
the exact frozen binary is reused.175 coordinator and176 normal native EXE
are reused only after declared compiled inputs match; no new normal native,
SDK or device build. Normal native EXE is not started. New production changes
are Web mesh + Web Studio; other changed/new repo files are explicit test code.

Report work/task155-screen-interop-verification.json, before-copies of these
three docs and independent final hashes retain the evidence. Dirty main,.env,
manifests/lock,key,old APK/private data and historical evidence remain. Foreign
Cargo work is observed and untouched. All declared pins are checked, without
claiming every historical transitive byte or recovering the earlier124 mutable
test binary. No real desktop/sensors, external peer, cleanup, commit, deployment,
upload or attachment. Overall Todo: next normal mixed Screen Original recording,
ACK/transfer/export and remaining platform work. Web color, native external
mouse/picker, physical Edge/thermal/sensor/Apple/HDR and previous limits remain.

## TASK-0155 / 178: Gemischte Screen-Originale, bestätigter Transfer und Export (08.11.2026)

Der normale native MP4-Exporter verarbeitet jetzt auch die begrenzten flachen
AVC-Originalsegmente des Webrecorders. Der neue durchgehende Mischtest verwendet
den normalen run_with_media-Actor mit Recorder-/Consent-Factory und den
Produktions-Webclient. Native Slint- und Web-Produktoberflächen änderten sich
in diesem Schritt nicht;176 bleibt der frühere Beleg der normalen Slint-Steuerung.

Der erste Produktfehler war Unsupported beim nativen Export empfangener Web-
Originale: deren Zeitbasis ist 57600Hz, ihre avc1-Konfiguration enthält zusätzlich
colr/nclx und btrt. Ein weiterer tatsächlicher Datensatz hat120976Header-Ticks
gegen120975STTS-Ticks bei2100272us zugesicherter Segmentdauer. Der installierte
Webmuxer rundet Endposition und letzte Sampledauer unabhängig voneinander.

Der eigene Index akzeptiert1000..1000000Ticks/s. Bei nativen1000000Ticks/s
bleiben Header, STTS und zugesicherte Dauer exakt. Bei anderen akzeptierten
Zeitbasen dürfen Header und STTS höchstens einen Tick differieren; beide müssen
zusätzlich innerhalb ceil(1000000/scale)+1us zur zugesicherten Dauer liegen,
also höchstens1001us. Kumulative Positionen werden mit geprüfter u128-Arithmetik
in Mikrosekunden umgerechnet; nur die letzte Dauer gleicht diese begrenzte
Quantisierung an das zugesicherte Segmentende an. Keine erfundene Genauigkeit
unterhalb eines Quellticks. Hashprüfung, Mengen-/Speichergrenzen, flaches
Einspur-AVC, Verzicht auf B-Frame-Umsortierung, Leases, Abbruch und atomare
Veröffentlichung bleiben bestehen. Unbekannte Strukturen werden abgewiesen.

Eine strukturell geprüfte11-Byte-nclx-Nutzlast wird einschließlich Full-Range-Bit
erhalten; reservierte Bits müssen Null sein. btrt ist auf12Nutzbytes begrenzt.
Farbkonfiguration gehört zur Gruppengleichheit und zum Konfigurationshash;
ohne colr bleibt der bisherige Hash unverändert. Weil mp4-0.14.0 kein colr-Feld
schreibt, ergänzt ein begrenzter Writer ausschließlich den letzten moov der
eigenen neuen temporären Exportdatei. mdat und AU-Offsets ändern sich dabei
nicht. Fsync, erneuter Index und sämtliche AU-Hashes werden vor Publikation
geprüft. Quelldateien, Abhängigkeiten, Manifeste und Lockdatei bleiben erhalten.

Der finale Mischlauf dauerte87,050s. Beide Hostrollen zeichnen Kamera, Screen
und Audio auf beiden Teilnehmern auf. Native: eigenes guarded FP16-SDR-HWND
640×360, synthetische Kamera320×180 und48kHz-Mikrofon; Web: generierte Kamera
640×360, Screen1920×1080 und Oszillator. Separates Web-Screen-Original-Consent
wird ausdrücklich über den normalen Setup-Schalter aktiviert. Das vorhandene
kompatible Liveprofil verändert die Originalquellen nicht. Headless-Desktop-
Edge157.0.4341.42, eigener Koordinator, isolierte Profile, Loopback, stumme
native Ausgabe und stummgeschalteter Browser; keine fremden Räume/Teilnehmer,
echten Desktop-/Sensorinhalte oder Lautsprecher.

| Host | RTC-Neuaufbau | Transfer nach bestätigtem Teilbestand | Endexport |
| --- | --- | --- | --- |
| Native | während Aufnahme und nach erstem bestätigten Mediensegment |17von30Dateien neu angefordert,13bereits geprüfte wiederverwendet; genau ein endgültiges ACK | sechs Medien aus zwei vollständigen Teilnehmerpaketen; normaler nativer Sitzungsexport und Wiederholung bytegleich |
| Web | während Aufnahme und nach erstem bestätigten Mediensegment |17von27Dateien neu angefordert,10bereits geprüfte wiederverwendet; genau ein endgültiges ACK | sechs Medien im normalen Web-Sitzungsexport; Kataloge/Chunkhashes und wiederholte Medienhashes geprüft |

Jeder Fall behält dieselbe Take-ID über den ersten Neuaufbau. Vor dem letzten
ACK sind weder fertiger Transfer noch endgültiger JSON-Empfangsbeleg vorhanden.
Die empfangenen öffentlichen Originaldateien stimmen nach Größe und Hash
überein. Native interne .sequence-Reservierungen gehören zur Wiederaufnahme
am Ursprung; der neue Test vergleicht das öffentliche Wiremanifest separat
und kontrolliert zugleich alle nativen Quelldateien vor/nach ACK/Export.
Webgast-Rohdaten werden nach dauerhaftem Empfangsbeleg gemäß vorhandener
Regel entfernt; der Transferkatalog bleibt erhalten. Webhost exportiert über
die normale gebundene exportAll-Funktion samt vorhandener Katalog-/Retirement-
Regel. Nur der automatische Aufruf ist während der Beobachtung zurückgestellt.

Alle zwölf Medien werden unabhängig mit Browser/Mediabunny gelesen: AVC,
Originalmaße, Frame-/Samplezahlen, Dauer, F32-WAV, endliche nichtstumme Samples
und bekannte Fixturepixel. Je Fall schließen die tatsächlichen normalen
Medienbesitzer vor Auswahlfreigabe; nach Actor-Shutdown wird das Archiv erneut
geöffnet und auf Vollständigkeit, Coverage und null Issues geprüft. Eigenes
Zielfenster und Erzeugerqueue werden beendet. Kein numerischer interner
Capture-/Codec-/Link-Join-Zähler abgeleitet. Null Web-Unhandled-/CSP-Fehler,
kein erzwungener nativer Prozessstopp, null verbliebene eigene Kindprozesse.

38 abschließend ausgewählte Testfunktionen bestehen:15Videoexport-,10Aufnahme-
export- und11Sitzungsexport-Fälle, ein expliziter Replay eines unveränderten
eigenen früheren Fehlerbestands sowie eine Mischfunktion mit beiden Rollen,
vier tatsächlichen RTC-Neuaufbauten und zwölf dekodierten Endmedien. Die neue
Videoabdeckung prüft Zeitbasis/Farbe/AU-Erhalt, unzulässige Zeiten/Farbstruktur
und die eng begrenzte unabhängige Header-/STTS-Rundung. Drei neue reguläre
Videoexport-Fälle; frühere Tests bleiben Bestandteil der15. Replay kopiert
68Dateien/3542369Bytes lesend in ein neues Archiv und prüft zwei vollständige
Teilnehmer, sechs Medien und stabile Wiederholung; die Quelle bleibt hashgleich.

Sieben frühere Mischversuche bleiben mit Logs, Binaries, Ablagen und Eingaben
erhalten: fehlendes separates Web-Original-Consent; im schmalen Headless-Layout
nicht montierter Setup-Schalter; falsche Erwartung einer verschwundenen
Katalogzeile nach Raw-Retirement; tatsächliche native Zeitbasis-/colr-Ablehnung;
tatsächliche1Tick-Header-/STTS-Abweichung; falsche Vite-Adresse aus Windows-
Extended-Pfad; falsche Gleichsetzung privater nativer Reservierungen mit dem
öffentlichen Transfermanifest. Die letzten beiden korrigieren ausschließlich
den neuen Prüfrunner. Kein Versuch erforderte einen nativen Force-Stop;
Fehlerfälle erledigten den normalen Besitzerabschluss. Alle final ausgewählten
Fälle bestehen; nicht alle Versuche waren erfolgreich.

693 eingefrorene Eingaben, Quellenhash 8d649449976ad3c84773794edcf1994c71e3d6e7954ceae91798e4e2814d2591.
Core-Testbuild1m13s/eine bisherige Server-Devdependency-Warnung; nativer
Testbuild2m05s/zwölf bisherige Warnungen; regulärer Windows-AMD64-Build1m37s/
drei bisherige Warnungen. Offline/locked/jobs2, opt0, Debug-/Overflow-Prüfungen,
kein Inkrementalbuild/keine Debuginfos. Exakte native/core-Testprogramme ausa5
nach vollständigem Eingabenvergleich weiterverwendet, als nura6/a7-Prüfrunner
angepasst wurde. Koordinator aus175 nach direktem Server-/Manifest-/Lockabgleich
wiederverwendet; der normale Server hängt nicht von native-core ab. Kein neuer
Web-Produktbuild bei unveränderten Web-Produktquellen. Rustfmt der sechs
betroffenen Rustdateien, Prettier des neuen Runners und git diff --check bestehen.
Neue reguläre EXE gebaut und unveränderlich kopiert, nicht gestartet oder verteilt.

Bericht work/task155-screen-original-mixed-verification.json, Vorherkopien der
drei Dokumente und separater Abschlussabgleich halten die Belege fest. Dirty
main, .env, Manifeste/Lock, Schlüssel, alte APK, private Daten und historische
Belege bleiben erhalten. Jeder deklarierte finale Pin wird geprüft; keine
vollständige Nachprüfung aller historischen transitiven Bytes und keine
Wiederherstellung des früheren124-mutable-Testbinary-Belegs behauptet.

Web→Native-Live bleibt diagnostisch monochrom. Erhaltene Exportfarbmetadaten
und Fixturepixel belegen keine physische Farb-/HDR-/WCG-/AV-/Scanout-Kalibrierung.
Dieser Schritt prüft RTC-Verbindungswechsel, keinen Prozesscrash oder echten
OS-Suspend. Externe native Maus/Systempicker, physische Edge-/Thermik-/Sensor-
und Apple-Abnahmen sowie weitere Plattformadapter bleiben offen. Android-
Capture-Gate unverändert, kein SDK-/Gerätebuild oder Gerätezustandsrefresh.
Keine Bereinigung, fremden Prozessstopps, Commits, PRs, Deployments, Uploads
oder Anhänge. Gesamtticket weiter Todo: als Nächstes Wiederöffnung der gemischten
Bestände nach beiden Prozessneustarts mit stabilem Teiltransfer-/Exportfortschritt,
danach weitere unabhängige Plattformarbeit. Die vollständige Abnahme bleibt offen.

## TASK-0155 / 179: Originale nach Prozessneustart (08.11.2026)

Neue explizite Prüfung in tests/windows-screen-live/restart_tests.rs und
scripts/native-screen-originals-smoke.mjs: beide Hostrollen, je drei native
Testprozesse mit normalen Medien-/Store-/Archivpfaden und drei Browserprozesse
mit demselben gespeicherten Profil. Nach bestätigtem Teiltransfer regulär beendet,
gespeicherte Identitäten und Ablage wiederhergestellt, Transfer fortgesetzt und
nach einem weiteren Neustart Export/Kataloge erneut geprüft. Zwölf Endmedien,
keine veränderten nativen Originaldateien, sechs native und sechs Browser-Exit0.
Bisherige Mischprüfung mit beiden Rollen bleibt erfolgreich; zusammen zwei
Testfunktionen in sieben nativen Testprozessaufrufen und24dekodierte Medien.
Nur Testcode geändert;467Produkt-/Manifest-Eingaben unverändert, reguläre
Produkt-EXE nicht gestartet. Details einschließlich geordneter Abschlüsse,
DEV-Diagnoseablage, ausgebliebener harter Crash-/OS-/Picker-/Gerätenachweise und
Vorbereitungsfehler stehen im Abschnitt179 von docs/verification.md und in
work/task155-screen-process-restart-verification.json. Gesamt weiter Todo.

## TASK-0155 / 180: Raumzugang nach hartem Abbruch (08.11.2026)

Ein gezielter harter Abbruch zeigte vorhandene Originale, aber fehlenden
localStorage-Raumzugang. Web-Zugänge werden nun vor dem Socketaufbau mit einer
abgeschlossenen strict-IndexedDB-Transaktion gesichert und beim Raum-ID-Link daraus
wiederhergestellt. Cache/Altdatenmigration bleibt möglich; Speicherfehler ersetzen
keine bestehende Identität. Beide Hostrollen nach harten Abbrüchen und als Regression
nach geordnetem Neustart bestanden: vier Fälle/24 dekodierte Medien, zwölf native
Prozessaufrufe mit zehn normalen Testabschlüssen und zwei absichtlichen Abbrüchen.
23 Unit-Tests, Web-Typprüfung und isolierter Produktionsbuild bestanden. Drei frühere
Fehlerläufe erhalten: verlorener Raumzugang behoben;17 µs-MP4-Grenze bei57.600 Hz im
Test auf Containerauflösung korrigiert,202 Bilder/acht Gegenproben geprüft. Der
Livezustand nach Kanalneuaufbau wird im Test nun gemeinsam und begrenzt erwartet,
der erste Zustand protokolliert. Native-/
Core-/Server-Produkt unverändert. Kein normaler Slint-UI-, laufender Aufnahmecrash-,
OS-/Powerloss-, Picker-/Sensor-/Thermik-/Apple-Nachweis. Details, Abbruchbesitz,
Grenzen und Bericht im Abschnitt180 von docs/verification.md und
work/task155-screen-hard-abort-verification.json. Gesamt weiter Todo.

## TASK-0155 / 181: Browserabbruch bei laufender Aufnahme (08.11.2026)

Eigene Web-Dreiquellenaufnahme als Host und Gast nach bestätigten Segmenten hart
beendet und über dasselbe Profil/Identität/Handle wieder geöffnet. Gesicherte
Segmente und Rohdateien erhalten, Unterbrechung/Teilbestand sichtbar, kein
automatischer Neustart und keine falsche Aufnahmevollständigkeit durch Transfer-ACK.
Coverage-Issues bleiben jetzt auch nach Export im Runtime-Inventar; damit werden
unveränderte Teilmedien bei Wiederholung nicht erneut gemuxt. Zwei Abbruchfälle und
zwei normale Regressionen:30 unabhängig dekodierte Medien;61 Unit-Tests, Typprüfung,
Produktions-Webbuild und Formatprüfungen bestanden. Vier Fehlerläufe mit drei
korrigierten Testannahmen und einem Produktfehler erhalten. Native Gast exportiert
nur eigenen Teilnehmerbestand, Host prüft die teilweise Sitzung. Kein nativer
Hard-Abort während Aufnahme, Slint-UI-, OS-/Powerloss-, physischer Geräte-/Thermik-/
Apple-Nachweis. Details/Grenzen in docs/verification.md Abschnitt181 und
work/task155-screen-recording-abort-verification.json. Gesamtticket weiter Todo.

## TASK-0155 / 182: Nativer Aufnahmeabbruch und ehrlicher Resume-Status (08.11.2026)

Eigenen nativen Dreiquellenrecorder während laufender Aufnahme als Host und Gast
hart beendet, Webbegleiter weiterlaufen lassen und dieselbe Identität/Archivwahl
regulär wieder geöffnet. Verifizierte Segmente und private Schreibreste erhalten;
kein automatischer Aufnahmestart. Veraltete recording-Meldung blockierte im ersten
Versuch done und Transfer. Core behält jetzt die Aufnahme-ID und meldet diesen
exakt gebundenen fehlenden Recorderauftrag als partial, ohne Archivabschluss oder
Quellzahlen zu erfinden. Native partial + Web saved wird vor Transfer regulär done.
44 Core-Tests, beide Abbruchrollen und normale Mischregression bestehen: vier Fälle/
30 dekodierte Medien, wiederholte Exporte stabil. Windows-Produkt und Tests gebaut,
normale Slint-UI nicht gestartet. Zwei Laufzeit- und ein Compilefehler erhalten;
keine OS-/Powerloss-/exakte Schreibgrenzen-/physische Plattformabnahme. Details in
docs/verification.md Abschnitt182 und work/task155-native-recording-abort-verification.json.
Gesamt weiter Todo.


## TASK-0155 / 183: Prozessabbrüche an nativen Segment-Commitgrenzen (08.11.2026)

Zehn eigene synthetische Fälle prüfen tatsächliche Prozessabbrüche: Audio, Kamera
und Screen jeweils bei MediaSynced und MediaPublished vor ReceiptPublished, dazu
Audio nach ReceiptPublished, ohne Finalisierung, mit beschädigtem Staging und mit
einer kollidierenden Zieldatei. Sechs verifizierbare Kandidaten regulär repariert;
alle zehn älteren bestätigten Segmente bytegleich erhalten. Unfinalisierte oder
widersprüchliche Reste bleiben unbestätigt und erhalten. Aufnahme bleibt partial;
kein completion.json erfunden. Teiltransfer und wiederholter Export sowie dritter
Prozessstart geprüft. 199 bestehende Originaldaten-Tests bestanden, zwei ignoriert;
20 normale Prozessabschlüsse und zehn geplante Abbrüche im finalen Integrationslauf.
Produktlogik unverändert. Explizite Archive::recover-API im Test verwendet; der
Reparaturaufruf ist noch nicht über einen normalen nativen Session-/Slint-Bedienpfad
angebunden. Keine neue RTC-/Slint-/Capture-/Web-/Geräteabnahme. Zwei frühere
Testannahmen korrigiert, Fehlerbestände erhalten. Details in docs/verification.md
Abschnitt183 und work/task155-native-segment-crash-verification.json. Gesamt Todo.


## TASK-0155 / 184: Native Archiv-Reparatur über die normale Oberfläche (08.11.2026)

Die bisher nur explizit im Test verwendete Segment-Reparatur ist jetzt nach dem
Trennen über die normale Originalauswahl erreichbar, ohne zusätzlichen Zielordner.
Normaler Sessionbefehl und gemeinsamer Dateiworker halten Profil/Archiv sowie eine
exklusive Bestandssperre bis zum tatsächlichen Ende. Prüfung, wiederhergestellte
Belege, verifizierte Segmente, unbestätigte Reste und Hinweise werden getrennt von
der Aufnahmevollständigkeit angezeigt. Abbruch wartet I/O ab; bereits bestätigte
Reparaturen bleiben bestehen. Kein neuer Aufnahmeabschluss oder Löschfreigabe.

355 Core-Tests bestanden, zwei ignoriert. Zehn frische synthetische Prozessabbrüche
mit20 normalen Slint-Prozessabschlüssen: normale Reparatur-/Exportcallbacks,
Wiederholung und erneute Öffnung mit gespeicherter Archivwahl geprüft. Sechs
Kandidaten repariert; alle zehn vorher bestätigten Segmente bleiben bytegleich.
Unfertige, beschädigte und kollidierende Dateien bleiben erhalten und unbestätigt.
Vollständige Kopien der unterbrochenen Testablagen vor Reparatur gesichert.
Ein anfänglicher Example-Buildfehler durch einen bisherigen absoluten Screen-Import
korrigiert; normale Produkt- und UI-Testbuilds bestehen. Normale Produkt-EXE gebaut,
nicht gestartet. Kein realer Sensor/Screen/Audio, Netzwerk/RTC, OS-Suspend oder
physischer Plattformnachweis. Details in docs/verification.md Abschnitt184 und
work/task155-native-archive-repair-verification.json. Gesamt weiter Todo.

## TASK-0155 / 460: BT.709-Daten und Browserdarstellung getrennt prüfen (16.11.2026)

Die partielle normale Windows-B7-Aufnahme aus459 wurde unverändert in Edge
157.0.4341.60, Revision `fbcb2989a6c61b72a4919fe1028e58e70131cd46`, gelesen.
Zwei frische, stumme Headless-Profile verglichen aktivierte GPU-Funktionen mit
Softwarebetrieb. Je fünf Bilder aus Mediabunny und direktem WebCodecs-Decoder
sowie das tatsächlich präsentierte HTML-Videobild wurden untersucht. Das ist
eine gespeicherte Dateiprüfung, kein neuer Aufnahme- oder Bildschirmnachweis.

Am ruhigen Hintergrund bleiben Y/U/V36/143/120 und Limited-BT.709-Metadaten
erhalten. Inverse BT.709-OETF und anschließende sRGB-Kodierung ergeben22/40/70
gegen die synthetische Quelle20/40/70. Die Browserpfade liefern9/24/53 im
Softwarebetrieb bzw.9/24/55 mit GPU: HTML-Video→Canvas, VideoFrame→Canvas,
explizites `copyTo({format:'RGBA',colorSpace:'srgb'})` und ImageBitmap mit beiden
Konvertierungsoptionen. Alpha ist jeweils255. GPU-Abschaltung beseitigt die
Abweichung hier nicht; der erzeugte YUV-/MP4-Inhalt ist dadurch nicht widerlegt.

Dieselbe Transferabweichung tritt auch an direkt erzeugten I420-Testbildern auf,
ohne LocalTake-Encoder, MP4 oder Mediabunny. Eine aus sRGB128 erzeugte und als
BT.709 deklarierte Graureferenz liefert115; eine separat mit sRGB-Transfer
erzeugte und passend deklarierte Referenz liefert128. Das sind unterschiedliche
Testdaten, keine Umkennzeichnung der nativen Originale. Gesättigte Testfarben
zeigen zusätzliche Rundungs-/Konvertierungsabweichungen; allgemeine Farbtreue
ist damit nicht bestätigt.

[Chromiums veröffentlichte GetTransferFunction-Implementierung](https://chromium.googlesource.com/chromium/src/+/8462c68e43b8d2be41f457f44206aa3d14c907a3/ui/gfx/color_space.cc#920)
ordnet BT.709 beim Rendern der sRGB-Transferfunktion zu. Der beobachtete
Grautest ist damit konsistent; der Quellenstand der installierten Edge-Revision
konnte nicht bestätigt werden. Die [WebCodecs-Renderingbeschreibung](https://www.w3.org/TR/2026/WD-webcodecs-20261109/#videoframe-rendering)
verlangt eine kompatible Zielfarbraumkonvertierung. Ein mathematischer
OETF-Rundlauf ist deshalb separat von der tatsächlichen Playerdarstellung zu
bewerten und belegt keine plattformübergreifende Darstellungsgleichheit.

Für weitere Abnahme Rohplanes und Metadaten, mathematischen Farbrundlauf und
Browserdarstellung getrennt erfassen. Die fehlgeschlagene Canvas-Farbabnahme
aus459 bleibt offen; keine erhöhte Toleranz oder Änderung der korrekten nativen
BT.709-Kennzeichnung. Produktcode und Builds wurden in460 nicht geändert.
Lokale Reproduktion: `work/task155-turn460-run-canvas-a3.mjs` und
`work/task155-turn460-canvas-page-a3.mjs`; beide Läufe, Browserrevision,
GPU-Status, korrigierte erste Hilfsversuche und Grenzen stehen in
`work/task155-turn460-color-diagnosis.json`.

## TASK-0155 / 461: Normale Vorschau, Web-Livebild und Original (16.11.2026)

Der unveränderte normale Windows-B7-Client wählte ein eigenes erzeugtes
1280×720-Fenster im Windows-Picker. Seine normale lokale Bildschirmvorschau
wurde vor dem Raumöffnen gemessen. Eine ausschließlich auf die eigene
320×180-Vorschaukachel begrenzte JPEG-Screenshotauswertung ergibt:

| Erzeugtes sRGB | Native lokale Vorschau¹ | Normale Web-Eigenvorschau | Native Screen-Live im Web² | Gespeichertes natives Segment² |
| --- | --- | --- | --- | --- |
| 128/128/128 | 128/128/128 | 128/128/128 | 115/115/115 | 115/115/115 |
| 20/40/70 | 20/39/69 | 20/40/70 | 9/24/53 | 9/24/53 |
| 34/153/68 | 34/153/69 | 34/153/68 | 18/142/55 | 18/142/55 |
| 64/128/192 | 64/128/192 | 64/128/192 | 48/115/180 | 48/115/180 |

¹ Screenshot-Rücklesen, kein direkter nativer RGB-Puffer, nativer H.264-Empfang
oder physischer Monitor-/ICC-Nachweis. Nur die kleine eigene Farbkachel und
Messwerte sind lokal gesichert; keine vollständigen Desktopaufnahmen abgelegt.
² Unverändertes Edge157.0.4341.60 im Softwarebetrieb. Im Web wurden die
tatsächlichen normalen StreamVideo-Elemente beobachtet, kein Ersatzplayer.
Native Liveausgabe640×360, gespeicherte Ausgabe1280×720. Alle fünf untersuchten
Dateibilder liefern an vier Punkten dieselben YUV-Proben wie das Livebild:
115/128/128,36/143/120,110/101/77 und107/165/96. Limited-BT.709 bleibt explizit.
Inverse709/sRGB ergibt128/128/128,22/40/70,34/153/68 und64/128/191.

Die anschließende normale720p-Aufnahme endet nativ vollständig:38 Segmente,
708 kodierte Bilder,77,412726 Sekunden und758222 Medienbytes. Alle Hashes,
Paketanzahlen, Anfangs-Keyframes, Abmessungen und SPS-Farbfelder geprüft.
Für Farbe wurden nur die ersten fünf Bilder des ersten Segments dekodiert;
keine Behauptung einer vollständigen Dekodierung aller708 Bilder.

Der erste Stoppklick verwendete eine alte Position, nachdem die Statuszeile
den Knopf verschoben hatte. Der anhand einer frischen Aufnahme korrigierte
normale Stopp funktionierte. Die bereits vorher eingereihte Web-Prüfhilfe
überschritt dabei ihre45-Sekunden-Wartefrist und schloss den Browser normal.
Web-Abschluss, Inventar, Transfer und Export sind für diesen Lauf nicht belegt;
das geschlossene Originalprofil samt OPFS bleibt vollständig erhalten. Vor
weiterer Untersuchung ausschließlich eine verifizierte Profilkopie verwenden.
Dies ist kein neuer Produkt-Stoppfehler und erklärt die alten457-Fehler nicht.

Die gemessene Differenz betrifft damit auch normale Web-Livewiedergabe;
Farbparität bleibt offen. Nächster Schritt: normalen nativen H.264-Empfang mit
derselben709-Referenz getrennt von der lokalen BGRA-Vorschau prüfen, bevor eine
Interoperabilitätsänderung gewählt wird. Originalbytes, Farbtags und Wächter
bleiben unverändert. Keine neue Produktversion oder Geräte-/Handy-/Wärmeabnahme.
Belege: `work/task155-turn461-color-diagnosis.json`,
`work/task155-turn461-native-media-verification.json` und
`work/task155-turn461-checkpoint.json`.


### Normal Windows receive and scoped sRGB live interoperability (turn462)

Two unchanged normal B7 clients first sent/received the retained own generated
1280x720 four-patch window in a fresh isolated room. The actual Slint remote
H.264 thumbnail (including normal receive pause/resume) gave gray128 and
[23,40,70], [34,153,69], [64,128,190]. These are small JPEG screenshot crops,
not direct native RGB buffers or a physical monitor calibration. The preceding
normal Web live gray115 was therefore not reproduced by native H.264 receive.

Windows Screen live now converts only its already bounded 640x360 NV12 tap
from the known limited BT.709 transfer to sRGB before encoding new live pixels.
This runs on the existing codec owner, with a fixed LUT, one bounded output
buffer and centered 2x2 chroma. The encoder checks matching sRGB input/output
attributes and advertises the corresponding SPS transfer13, primaries1, matrix1,
limited range. Explicit conflicting tags still fail. Neither camera inputs nor
BT.709 original conversion/recording bytes are relabeled or rewritten.
[Media Foundation transfer attributes](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-mt-transfer-function-attribute)
use the [MFVideoTransferFunction enum](https://learn.microsoft.com/en-us/windows/win32/api/mfobjects/ne-mfobjects-mfvideotransferfunction); its API values are distinct from H.264 transfer identifiers.

52 targeted tests passed: live lifecycle/color equations, strict SPS contracts,
original frame conversion and receiver color metadata. The native bin test build
and normal B8 build both completed with actual exit0, default features and
unchanged dependency profiles; B8 retains application opt3, assertions and overflow
checks. Older candidates remain available. No builds were attached or delivered.

Normal B8 sender -> unchanged B7 receiver plus normal Web StreamVideo was then
checked with the same source, without starting a recording. Web decoded I420
reports BT.709 primaries/matrix, limited range and IEC61966-2-1 transfer. Gray is
128; other sampled RGBs are [22,40,68], [33,153,71], [63,128,187]. Across the four
points, maximum source-channel error falls from17 to5. B7's rendered JPEG crop
is [128,128,128], [23,40,70], [33,152,68], [63,129,190]. Both repeat after normal
B8 live pause/resume; browser decoded-frame count advances. These are bounded
observations, not acceptance of all colors, all players or all platforms.

The first observational Web color helper had an extra closing brace; it exited1
and its browser exited0. A corrected helper used a separate fresh profile and
completed with actual exit0. Both closed profiles and the negative evidence are
preserved. All own clients, fixtures and browsers exited0; own services ended.

Old BT.709 saved-file rendering remains open. No B8 recording, recording/live
handover, resume, original transfer or export runtime proof was produced here.
The uncertain461Web completion also remains open. Evidence and next steps are
in work/task155-turn462-color-diagnosis.json and its checkpoint.


### Normal B8 recording handover, restart and exports (turn463)

The existing normal B8 binary (no source change or rebuild) was exercised with
a fresh local archive/profile and production Web guest. Only the retained own
generated four-patch window and a generated muted Web camera were used. Source
selection, SDR/live consent, 720p recording preparation and Stop used the normal
Windows UI; archive choice and room credentials were preseeded.

Web StreamVideo before, during and after the first complete original recording
showed identical sampled sRGB-live pixels: [128,128,128], [22,40,68],
[33,153,71], [63,128,187], with BT.709 primaries/matrix and limited range.
The same product stream/track continued; decoded-frame observations advanced
5 -> 595 -> 849 -> 1191. This does not assert gapless capture or all-color parity.

First native recording: 14 segments, 254 encoded frames, 28.105631 seconds,
270637 media bytes, valid completion. Web: 14 segments, 281 frames, complete.
Second recording was intentionally terminated through its owned child handle
after five hash-verified committed segments. Same-profile normal reopen kept
the host/room identity, reported interrupted local capture and advertised no
new source. Normal shared Stop ended the continuing Web recording. Native
retained 15 segments / 283 frames / 30.966169 seconds, missing completion and
one uncommitted file; Web retained 57 segments / 1160 frames, complete.

The initial process monitor incorrectly expected numeric exit1 for its own
child.kill(). Node actually reported code=null, signal=SIGTERM. The helper
assertion failed; its source and negative result are preserved. The corrected
restart helper verified the exact owned termination. Restarted native client,
fixture and both browsers subsequently exited0; all own services ended.

Both Web original inventories transferred byte-exactly (36 and 131 files),
with one final ACK each, durable receipts and catalog retention. Their raw Web
segments retired only after the ACK. Both native participant exports used the
normal folder dialog and recording-export action. Complete/partial flags,
metadata and missing-completion/uncommitted warnings were verified. The
uncommitted original was preserved and excluded, with no repair or fabricated
completion. Exported encoded packet bytes/order equal the committed originals.
All original bytes and mtimes, including the first complete take, remained exact.

All 254 + 283 native exported frames decoded with exact count/duration, strictly
increasing presentation times and zero frame-end overlap (existing 3us
container-clock tolerance). Every native segment and export retains truthful
limited-BT.709 SPS. Browser file pixels remain [115,115,115], [9,24,53],
[18,142,55], [48,115,180], maximum source-channel error17. The live fix does
not resolve stored-file color rendering, residual live error5, or the older
461 Web-completion uncertainty. Web original packet counts were verified,
not a full decode of every Web-original frame.

Evidence: work/task155-turn463-result.json, task155-turn463-media-verification.json,
task155-turn463-decoded-export.json and task155-turn463-checkpoint.json.


### Bounded Web Library preview for known native screen originals (turn464)

The normal Web Library now recognizes an exact screen AVC track/epoch from its
canonical export timeline only when all existing native SDR-sRGB-to-BT.709,
exact-even-geometry and centered-limited-SPS provenance settings match. Unknown
metadata follows the existing player path. Original/export bytes and truthful
BT.709 tags are unchanged; there is no global gamma override or file retagging.

For this known source, the in-app preview reads raw I420/NV12 from a VideoFrame,
checks its actual geometry and explicit limited-BT.709 color space, and converts
709 transfer/matrix samples to opaque sRGB Canvas pixels. Presentation is bounded
to 640x360 and five paints/s, visibly labeled; full-quality download remains
available. One preview plays at once. Each view holds at most one pending copy,
reuses bounded raw/RGBA buffers, closes owned frames and invalidates stale work.
Pause, hidden/offscreen state, the existing App lock and unmount stop playback;
unknown actual transfer/geometry/layout refuses correction. No sound is played.

Fifty targeted tests passed (nine new preview cases and 41 existing export
cases), including 1024 independent floating-point YUV reference tuples in both
layouts, all neutral values, malformed metadata/planes, busy/stale copies and
owner handoff. Client typecheck, production Web build, scoped Prettier check
and git diff --check passed. Existing bundler size/timing and Git line-ending
warnings were retained; no native build or real-device capture was performed.

Actual product Library controls and export runtime were exercised in fresh
muted headless Edge profiles, with GPU disabled and enabled (the latter with
ordinary browser timers). Read-only retained generated turn463 native files
were hash-verified into new diagnostic OPFS stores; no real sensors were used.
Complete and interrupted cases retained their completion/warning distinction.
All 537 native packet payloads/order match the committed originals, both export
configs remain limited709, and each exported file hash is unchanged after
playback. This is not another full-frame decode, native capture or transfer run.

Actual preview patch samples are [128,128,128], [22,40,70], [34,153,68],
[64,128,191], maximum source-channel error2 versus plain-video error17. Both
complete and partial files were sampled with GPU enabled. Pausing freezes
paint/copy/decoded-frame counts; seeking while paused refreshes at10.5s.
Owner switch, the injected existing storage-choice lock, injected unknown
transfer, and unmount with an actual VideoFrame held at an injected async copy
gate were checked. The gate precedes the underlying raw copyTo call; this does
not prove cancellation inside a browser-native copy already in progress.
No late unmounted paint occurred; all owned frames closed exactly once. The
largest observed raw copy is1382400 bytes for1280x720. This is no physical
display/ICC, all-color, cross-browser, 4K-runtime or global-memory-budget proof.

Negative evidence is retained: the first diagnostic import used an unresolved
bare module; the second timed out after a same-event scroll/click without
synchronizing IntersectionObserver visibility.
A third synchronized run exposed premature VideoFrame construction before any
decoded frame. The product now checks decoded-frame availability and nonzero
video dimensions; separate fresh final profiles pass. All five browsers exited0,
three negative helpers failed, and both own services ended. Initial new DOM
typing errors were corrected before the passing final typecheck/build.

Standalone downloaded-file plain-video rendering still depends on the player.
This bounded in-app preview does not resolve the residual live error5, the older
461 Web-completion uncertainty or remaining native platform acceptance.
Evidence: work/task155-turn464-result.json, task155-turn464-checks.json,
task155-turn464-a4-browser-result.json and task155-turn464-a5-browser-result.json.


### Isolating the remaining Web live rendering difference (turn465)

No product-code change or native build. A separate loopback browser diagnostic
constructs exact640x360 I420 and NV12 frames from the four raw YUV values
observed in462 B8 live reception. Explicit limited range, BT.709 matrix/primaries
and sRGB transfer are retained. No encoder, decoder, capture API, WebRTC/media
network, old source profile, product session or real sensor participates.

Both fresh headless Edge157.0.4341.60 profiles preserve raw plane bytes exactly.
With GPU disabled, Canvas draws and explicit copyTo(RGBA,sRGB) reproduce the
previous normal live samples: [128,128,128], [22,40,68], [33,153,71],
[63,128,187]. With GPU permitted, I420 Canvas gives the independent matrix
reference [128,128,128], [22,40,70], [33,153,68], [63,128,191]; NV12 Canvas
and both RGBA copy paths still give the earlier values. Canvas draws with and
without willReadFrequently agree within each path. Independent sRGB ImageData
upload/readback preserves all reference bytes. Two owned frames per run close;
both browsers exit0 and the loopback server closes. GPU permission is a launch
option, not a physical-GPU/driver performance or display-calibration claim.

The observed source error5 includes a rendering contribution up to4; the ideal
matrix on the same raw inputs is within2 of source. Thus native encoding or
network loss is not required to reproduce this measured four-patch residual.
This does not rule out other codec errors or establish general color parity.

The published [libyuv integer conversion](https://chromium.googlesource.com/libyuv/libyuv/+/61354d2671d9b5c73cc964415fe25bc76cea051a/source/row_common.cc)
has a bounded BT.709 blue coefficient128, with135 under its unlimited option.
A small integer model using those constants matches all four observed samples.
A published [Chromium renderer](https://chromium.googlesource.com/chromium/src/+/cf08193aded4f1e8fe801eb2902ec162f6fedd84/media/renderers/paint_canvas_video_renderer.cc)
selects those limited709 constants. This supports an implementation-family
inference; installed Edge symbols, compile flags and exact libyuv revision
were not inspected. The [WebCodecs working draft](https://www.w3.org/TR/2026/WD-webcodecs-20261109/)
provides the API contract, not a claim that every renderer is byte-identical.

Decision: preserve B8's correct generated sRGB live pixels and tags; do not
pre-distort a shared encoder to compensate one browser conversion path. The
bounded raw709-to-sRGB Library preview from464 stays unchanged. The isolated
diagnostic is not a new product Live, record/recovery, transfer/export, unit
test, build, other-browser, real-device or physical-display pass. Preserve the
remaining platform acceptance and older461Web completion limits.

Evidence: work/task155-turn465-result.json and gpu-off/on-result.json; all
observations and exact input values are retained under this turn's prefix.


### Recovering the retained461 Web participant inventory (turn466)

The older461 Web final state is now known as a retained partial inventory.
All1547 files /527562038 bytes of the closed source profile were hash-verified
into a fresh owned profile copy; source bytes and mtimes were checked before
and after copying. The original profile was never opened. The initial copy
helper misused an existing-path verifier for a new destination and exited1
before copying any file. Its source and negative are retained. The corrected
copy uses containment/symlink checks and refuses existing destination files.

The copy opens only a lean inspection page at its original loopback origin.
Service workers are stopped/bypassed in the copy; normal Studio startup and
room endpoints are blocked. Studio is intentionally not loaded: its normal
development cleanup could remove diagnostic folders on reopening. Source
FileSystem handles reject creation/writes/deletion, while the current product
LocalStore scan and participant exporter read the retained own generated take.
No coordinator, room rejoin, capture API, real sensor, playback or media peer
participates. This is stored-data recovery, not another normal UI/session run.

The source contains123 files /151768 bytes, including37 contiguous confirmed
MP4 segments with762 encoded frames and105421 media bytes, duration76.198416s.
No completion.json and no orphan MP4 exist. Existing recording, participant,
track and epoch identities match the old take. Read-only scan and Library
listing report one partial video inventory and the missing-completion issue.
No receipt or completion is synthesized; no source-write attempt occurs.

The actual participant exporter produces one80933-byte MP4 and two metadata
files at a new destination. The timeline keeps complete=false and its issue.
Every encoded payload and packet order equals the confirmed originals; codec
configuration and description are unchanged. Maximum packet timestamp delta
is9us and duration delta0 within the existing20us container tolerance. Source
file hashes and File.lastModified values remain exact through scan/export.
The copied source is extracted separately so future work need not reopen it.

A second fresh browser fully decodes all762 exported frames at320x180. Samples
close once each; presentation times increase strictly. The final decoded end
is76.198420s,4us from metadata. Maximum frame-end overlap is18us within the
existing20us rule (57600Hz container clock plus rounding); zero overlap is not
claimed and no timing guard is relaxed. Both browsers exit0 and both servers
close. No source profile, original bytes or previous evidence is changed.

This resolves the old unknown461 Web final inventory as a verified recoverable
partial participant take. It does not prove a complete original end, saved
uncommitted samples, room rejoin, original transfer, whole-session export or
physical-device acceptance. No product-code change, build or new unit-test pass.
Earlier457 readiness/backlog causes and remaining native platform acceptance
stay open. Evidence: work/task155-turn466-{result,media-verification,
decoded-export,scan-result,original-state-files,export-result}.json.
