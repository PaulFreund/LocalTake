# Synthetic Camera2 owner probe

Build with `scripts/native-android-camera-source-probe-build.ps1` using the
existing SDK/debug key. This test-only APK shares production `CameraCapture`,
`CameraMailbox`, `CameraFrame`, `CameraInventory`, `CameraState` and
`CameraOwnership` and native layout copier. It accepts only an explicit
UUID and `suite`, `lifecycle`, `generation`, `cadence`, `budget`, `native` or `missing`, requires shell DUMP access and checks the owned
software AVD fingerprint. It never starts on a physical device.

Before granting its CAMERA permission or starting it, the host must verify the
exact own AVD and launch arguments: front/back both `emulated`, host audio off.
No webcam, real camera, media input file, room, archive, coordinator or network.
The product camera/microphone permissions remain denied.

The suite requests explicit 1280x720 at 30fps for cameras 0 and 1, consumes four
frames each, verifies original increasing timestamps/byte counts and saves
digests only. Each valid owner first waits for preparation, checks that no
frame arrives, then explicitly starts once (a repeated start must fail).
A held packet forces explicit overrun and must remain byte-identical
through close/join and late release. Unsupported size and false lifecycle
authority must fail without opening; an immediate stop tests the pending-open
path. Every case confirms reader release, actual event-thread join, and exactly
one retirement callback including an idempotent second join.

The lifecycle case consumes camera 1 until a real host Home action triggers
Activity onPause and production lifecycleStop. The host reads the ready sentinel
before pressing Home, then reads that same UUID's final result. No automatic
resume. A separate test metadata thread writes/fsyncs the sentinel while the
consumer keeps releasing frames; that thread must also join before reporting.
JSON/hex report formatting happens after actual camera close/join; the active
test consumer keeps only bounded primitive metadata for at most four frames.
An overflow before Home remains a failed lifecycle attempt, even if a later
pause callback is observed. Do not relabel overflow as successful pause.

Use component `org.localtake.studio.CameraGenerationProbe` for `generation`.
Its one worker keeps the original
owner through actual `Activity.recreate()`. It checks at least 2.5 seconds of
prepared state without frames, process-wide refusal of new open until actual
old join, increasing generations, stale lifecycle/join calls, explicit new
start and five UI-thread refusals. Both owners must close/join exactly once.
The generation mode writes one result for the same original UUID; recreation
must never create a second request or worker. This is a separate test Activity,
not a product take or Rust AndroidApp lifetime qualification.

The `cadence` mode uses `CameraSourceProbe` and requests 120 consecutive
1280x720 frames, releasing each packet before waiting again. It keeps only three
bounded primitive arrays of original timestamps, copy durations and signed
observed ages. Sequence gaps, source errors and incomplete runs fail. There is
no Rust room-clock or physical frame-rate claim.

The test-only `budget` mode runs that same cadence path with bounded primitive
consumer wall/thread-CPU observations plus ART stack sampling at 1,000 µs into
a 4-MiB trace buffer. Its unique UUID names an absolute file inside the owned
test package; existing result/trace paths are refused. Tracing stops after
capture join even on a failed case. Host copy acceptance is limited to 6 MiB,
including the dictionary, and preserves exact original bytes before uninstall.
No product tracing is enabled. Compare untraced/traced/untraced runs of the same
APK and retain all failures; sampling changes runtime conditions.

Read a supported legacy ART v3 dual-clock trace using
`node scripts/android-method-trace.mjs <trace> <original-pid> <new-output>`.
PID, counts, identities, stack nesting, truncation, overflow and clock validity
are checked. Normal analysis refuses invalid wall clocks. Explicit
`--inspect-cpu-only` can retain monotonic CPU counters while recording every
wall anomaly and omitting all wall-duration estimates. It still refuses CPU
regression, stale PID, invalid records and truncated data. Sampled intervals
are approximate stack residence, never exact JNI call cost. Open entries at
stop remain incomplete. The configured sampling interval comes from the original
probe result; it is not inferred from the binary trace. Test with
`node --test tests/android-method-trace.test.mjs`.
[Android sampling API](https://developer.android.com/reference/android/os/Debug#startMethodTracingSampling(java.lang.String,%20int,%20int)),
[ART format/source](https://android.googlesource.com/platform/art/+/refs/heads/android16-release/runtime/trace.cc).

Use `CameraCopyProbe` for `native` and `missing`. Native mode compares 64 small
deterministic layouts and the maximum frame against an independent pattern and
the Java reference, checks raw JNI rejections without Java validation, output
aliasing, positions and canaries, then records 16 timings per copier after two
warmups using synthetic buffers only. This is not a capture benchmark. Missing
mode requires a test APK built with `-OmitNativeCopyForTest`; the host verifies
identical Java class bytes and the absent library before running. It expects
NATIVE(9), no device opening and actual owner/thread retirement. The normal
fixture must contain the exact product helper bytes. Neither mode saves pixels.

Nominal results are six small JSON files and one ready sentinel; no pixel files.
An additional budget run produces one metadata JSON and one bounded runtime
trace. Do not attach either automatically and never attach a build by default.
Copy and compare original bytes before removing only this newly installed probe.
A failed attempt has its own UUID and retained result/sentinel; include those
original bytes in preservation checks before any test-only update/uninstall.
A failed lifecycle attempt before its first frame may have no ready sentinel;
preserve its terminal result and do not issue Home or claim pause acceptance.
A missing result is a pending original operation: read that UUID again instead
of starting another capture. A timeout never proves a successful close.
