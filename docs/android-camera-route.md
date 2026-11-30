The Android `video_source::Camera` now retains the selected exact AndroidApp
and supplies concrete recording/live factories. They run the existing Camera2
JNI owner, Control wake condition, strict sensor-to-room Clock and Timeline on
the source thread. A camera packet is copied into owned NV12 and its exact Java
lease released before original admission, preview RGB conversion or optional
live encoding. Stop waits for the actual Java producer/device join; timeout
does not retire its owner or Activity. Only orderly stop supplies the existing
nominal last-frame tail. Clock, metadata, sequence and device failures retain
their error and never invent a tail duration.

The original turn121 coordinate route required sensor orientation zero and explicit
untransformed output coordinates. Color supports exact per-image BT.709
limited-range SDR `0x10c10000` directly and default Camera2 JFIF `0x08c20000`
through the [explicit sRGB-to-BT709 converter](android-camera-color.md). API33 supplies
[Image.getDataSpace](https://developer.android.com/reference/android/media/Image#getDataSpace()).
The producer retains that value in each immutable CameraMailbox.Packet. Unknown,
unconfirmed JFIF, other full-range/HDR/primaries or changes to an unsupported space fail
inside the exact release guard. Coordinates are checked before Source Prepared;
color is checked on every delivered image. The subsequent
[orientation/dimension adapter](android-camera-orientation.md) now admits exact
quarter-turn permutations of confirmed fixed raw streams before the same
original/preview/live routes. Its current evidence is host JNI/byte tests;
positive rotated Source/Android runtime acceptance remains open.
Session preparation alone cannot
prove the first image's metadata or physical-device readiness.

API33 output configuration requests sensor timestamps, no mirroring and no
compatibility rotate/crop; readout timestamps are explicitly disabled on API34+.
The original direct path rejected nonzero sensor orientation. These requested
coordinates require actual Camera2/device conformance acceptance. Android's
[rotate/crop contract](https://developer.android.com/reference/android/hardware/camera2/CaptureRequest#SCALER_ROTATE_AND_CROP)
and [output configuration](https://developer.android.com/reference/android/hardware/camera2/params/OutputConfiguration#setMirrorMode(int))
describe these controls. ImageReader buffers are not automatically mirrored by
the output mirror flag. No display-rotation guess, crop, resize or quality
substitution is introduced.

Android documents default camera YUV as
[JFIF matrix/full-range with sRGB output](https://developer.android.com/reference/android/hardware/camera2/package-summary).
That default is not compatible with simply labelling existing bytes BT.709
limited. The source now performs the explicit camera-specific matrix, transfer
and range conversion after releasing the Java packet. It needs a confirmed
default camera contract; generic JFIF is not treated as camera sRGB. The explicit
orientation adapter preserves requested dimensions and rejects unavailable exact
raw sizes; runtime qualification remains open. API26-32 lack this per-image dataspace
API and remain outside the admitted direct subset. No unknown-metadata fallback
is used. The generic `CAPTURE_SUPPORTED=false` remains unchanged. Since
continuation357 the normal Android UI has a separate current-catalog, one-room
`android_camera` binder for the same recording/live source; it requires API33
and actual current camera permission. No source opens on selection or binding.
The 70 portable cases and normal ARM64/unsigned-APK build are recorded in
`work/task155-turn357-checkpoint.json`. Physical Camera2 and complete mixed-session
acceptance remain open; the earlier negative AVD timing/queue findings stand.

The permission-free `android-video-source-probe` uses a **synthetic replacement
of the Java CameraCapture endpoint** and the actual production CameraMailbox,
Rust source/clock/factories, RGB preview, live codec and original file owners.
Its one-outstanding-frame pull producer is not a Camera2 throughput test.
The separate test package must be absent from normal builds. Production Camera2
Java code is compiled and host contracts are checked separately; synthetic
source success does not validate its device/session API behavior.

Turn121 checkpoint on 2026-11-07 (local time): 204 Rust client tests passed with one existing
ignored test; 31 Java host-contract groups passed. Two opt-in source APKs and a
normal product APK passed the existing signing, ZIP CRC, ELF/export and 16-KiB
checks. Ten shared production Java classes are byte-identical in all three.
The normal build uses the real CameraCapture, excludes the synthetic endpoint
and probe entry points, and was not installed. Its Camera2 Java is compiled,
not runtime-accepted.

The final seven software-AVD cases pass: original recording, optional live,
unknown dataspace, changed unsupported dataspace, unsupported orientation,
future sensor time and stop after preparation. The recording stores and reopens
four 1280x720 frames with exact 100000-us PTS differences and a 400000-us media
duration. A separate Android MediaExtractor/MediaCodec check decodes all four
and checks 192 YUV samples. This fixture deliberately uses a 410000-us capture
window and a 10000-us sensor phase after Start; these are not physical-camera
timing observations. Live admits an actual IDR and RGB preview observer frames,
then retires and joins. No rendered Slint view or peer/network is tested.

The initial fixture's first four cases failed because its scheduled Start
preceded Java endpoint setup. Only three fixture files changed for the timing
repair; production Rust/Java stayed identical. All original negative results
remain. The first packaging failure (omitted CameraFrame in the explicit probe
Java list) is also retained. Strict production time/age/sequence limits, original
quality and `CAPTURE_SUPPORTED=false` were not relaxed. A transient host read
failure was recovered by reading the same saved request, without relaunching
the Activity or replaying capture.

Fourteen outer Rust workers joined and fourteen NativeActivities were destroyed.
Both owned test installations were removed only after all 116 original files
(41481 bytes, including synthetic media) were copied and byte-checked. Product
APK, rooms, archives, exports and journals are unchanged; product camera/mic
permissions remain denied. The emulator's Bluetooth system process aborted
before the first probe request; the global crash buffer therefore is not empty.
No own-PID fatal/JNI/panic/binding-loop finding was observed. No camera service
connection occurred. Owned emulator and exact ADB generation stopped normally.

Turn121 evidence is in `work/task155-android-camera-route-verification.json` and its
independent final rehash. Color implementation and its later verification are
in [android-camera-color.md](android-camera-color.md). Next: orientation/dimension
agreement, then real Camera2, strict-clock, sustained
throughput and lifecycle acceptance. Earlier camera overruns, suspicious sensor
ages and the rejected 5.3959-ms clock bracket remain unresolved.
