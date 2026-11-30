This is an opt-in NativeActivity fixture for the Rust Camera2 ownership bridge.
Build on the configured Windows SDK/NDK host with:

```powershell
./scripts/native-android-build.ps1 -SignDebug -CameraJniProbe
```

It uses the real `AndroidApp`, `Source` worker/condition, Rust JNI adapter and
production Java camera owner/copy helper. The normal build excludes this entry
point and its fault methods. The fixture has its own test-only package and
accepts only the known software-AVD hardware/fingerprint, an explicit
`android-camera:30` selector, granted fixture CAMERA permission and a fresh UUID.
Do not grant product permissions, open host cameras/microphones, reuse a request
UUID, overwrite an original result or install on a physical device.

Modes: `normal` (four frames), `consumer-error`, `consumer-panic`, `jni-exception`,
`join-timeout`, `stop-prepared`, `pause-prepared`. The JNI exception mode requests
a deliberately missing field only after acquiring a packet; its guard rejects
an unrelated error before that lease. Every test releases the exact Java packet
object. Error/panic tests also confirm a second release is refused. The join
test blocks only the owned camera callback Handler with a test-side reflection
gate, confirms the finite join returns false and a second owner is refused,
then unblocks and confirms the actual device/reader/event-thread join. Prepared
stop and Home cases submit no repeating request. No mode saves raw media.

The host must save request identity before launch, then preserve the ready,
result and NativeActivity destruction receipts and its exact PID log. The
result is published only after the source thread's actual join. Compare every
original with its copied bytes before removing this owned package. A failed
capture remains a negative finding, not a reason to replay the UUID. `error`
is the case evaluation result; these fault tests do not certify final camera
throughput or a zero-error sustained capture session.

Additional clock modes: `clock-pairs` observes 16 Java elapsedRealtimeNanos/native
CLOCK_BOOTTIME pairs bracketed by the same Rust Instant, without starting a
repeating request. `clock-frames` offers at most four real packets to the fixed
room-clock mapping. `clock-future` acquires one actual packet but explicitly
injects BOOTTIME + 50 ms into the clock policy; the expected age rejection must
release that actual packet. The JSON labels the injected and original sensor
values separately. Nanoseconds are decimal strings; observations and rejected
attempts remain raw. No clock mode stores image data or rebases timestamps on
arrival. The finite admission budgets are 5 ms per observation bracket, 5 ms
future, 1 s age, and 2.5 exact nominal frame periods between sensor timestamps.
An invalid timebase, owner, sequence, range or clock-interval intersection makes
that mapping terminal. These are application policies, not accuracy claims.

The YUV ImageReader is CPU-readable and uses the default sensor timestamp base;
it is not a VIDEO_ENCODE-usage or display surface. Changes to that output setup
must revalidate the timebase before reusing this mapping. Android REALTIME uses
elapsed time including sleep, whereas the pinned Rust Android Instant uses
CLOCK_MONOTONIC. The native paired observations detect incompatible offsets;
they do not certify sensor hardware accuracy or suspended-device behavior.
See [Android output timestamp defaults](https://developer.android.com/reference/android/hardware/camera2/params/OutputConfiguration#TIMESTAMP_BASE_DEFAULT),
[SystemClock](https://developer.android.com/reference/android/os/SystemClock#elapsedRealtimeNanos()),
and the [pinned Rust clock source](https://github.com/rust-lang/rust/blob/58cf8f9c35b355199727627d07ae34a4e2846d67/library/std/src/sys/time/unix.rs).

These checks qualify the narrow ownership and clock-policy boundaries only.
They do not encode H.264, integrate live or original recording, qualify
physical-device timing/thermal behavior, or enable `CAPTURE_SUPPORTED`.
All of those remain separate required work.
