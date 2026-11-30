# Software camera frame probe

Build with `scripts/native-android-camera-frame-probe-build.ps1`. Use only the
owned isolated AVD started by `scripts/native-android-emulator.ps1` with explicit
`-SyntheticCameras`; verify the running front/back CLI modes are both `emulated`.
Never run with a host webcam, real device or arbitrary existing emulator.

The test-only package is `org.localtake.cameraframeprobe`. Grant CAMERA only to
this package. Launch `org.localtake.studio.CameraFrameProbe` with a new UUID `id`
and explicit `camera` `0` or `1`. Read the original result from `files/<id>.json`
through `run-as`; do not blindly restart an uncertain case. The Activity admits
only the checked emulator fingerprint and hardware, and requires Shell DUMP
permission. There is no automatic permission request or camera selection.

Each case uses the real product `CameraFrame` to copy four full 1280×720
YUV_420_888 images into one reused NV12 buffer. Only JSON metadata/digests are
saved; never raw frames. Success includes the device-close callback, reader
close, and event-thread join. Copy and verify the two metadata results before
removing this freshly installed test package. Preserve product permissions and
all existing product files. See `docs/android-camera-frame.md` for limitations.
