# Isolated Android AAudio clock fixture

This separate debug APK is for an explicitly verified synthetic LocalTake AVD
with host audio and cameras disabled. It is absent from the product APK.
It requests only microphone access and opens only an explicitly selected input
after pressing a start button. Permission alone opens nothing.

One native owner opens, starts, reads, stops and closes AAudio. A run lasts at
most three seconds of reads (160 rows), with bounded startup/stop waits. Rows
contain sample counters, actual CLOCK_MONOTONIC AAudio stamps and observation
brackets. Sample values are discarded; no audio file or network access exists.
The two basic modes compare waiting for the initial timestamp with reading
through startup. Two additional modes delay first-block consumption by80 ms,
using either the default buffer or a12,000-frame capacity request. These are
diagnostic observations, not accepted recordings or a
replacement sample clock. An input XRun value of zero does not exclude loss.

Build with `scripts/native-android-clock-probe-build.ps1`. Install and operate
only after verifying the exact owned AVD and its no-sensor settings. Read the
private `files/clock-wait-first.json` and `files/clock-eager.json` via SDK
`run-as`. Preserve prior observations before repeating a mode. Normal background
or Cancel requests cancellation; the owner closes before returning. Uninstall
the fixture and restore microphone permissions after the run. Never attach
the APK unless the user explicitly requests a build artifact.

API contracts: [AAudio timestamp and stream reference](https://developer.android.com/ndk/reference/group/audio).
