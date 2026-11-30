Opt-in owned-AVD fixture for the production Rust/JNI MediaCodec encoder:

```powershell
./scripts/native-android-build.ps1 -SignDebug -VideoEncoderProbe
```

The separate `org.localtake.encoderprobe` package declares no permissions and
accepts only a fresh UUID, a supported mode and the owned software-AVD identity.
No camera, microphone, network, Surface or UI encoder is used. The normal
app excludes this entry, missing-field injection and deliberate sink panic.

`normal` primes one discarded synthetic frame, drains to EOS, confirms release,
then starts the same component with a fresh timeline and identical CSD. Four
synthetic 1280x720 NV12 frames use varying exact PTS/durations. The first must
be IDR. A separate Java parser reconstructs Annex B from the muxer's four-byte
AVC lengths and passes it to an actual MediaCodec decoder. It checks all four
PTS values and 48 Y/U/V samples per frame, including edges and row strides.
No encoded or decoded media is saved; only bounded counters/metadata JSON.
The decoder's Annex B start codes are literal bytes, independent of a codec
ByteBuffer's byte order. Three host byte-test groups cover both orders, boundary
canaries, malformed NAL lengths/counts, budgets and source preservation.

`sink-error`, `sink-panic`, `invalid-time` and `jni-exception` require their
specific faults. The missing JNI field is read only inside a confirmed actual
output lease. Every mode confirms codec release and matching dequeued/released
output counts, then actual Rust worker join and NativeActivity destruction.
A failed original is preserved, not overwritten or replayed with its UUID.
Copy and compare every original result/destruction receipt before uninstall.

The `worker-save` and `worker-interrupt` modes exercise the real production
video worker, its separate joined file owner and a new UUID archive in this
fixture's private directory. Four synthetic frames retain their varying times
and 133334-us total duration. A confirmed Stop must be Saved; an explicit source
interruption must retain the same four-frame segment as Partial. Both archives
are reopened and scanned. Android MediaExtractor independently reads the actual
MP4 and MediaCodec decodes all four frames, checking PTS, first sync sample and
192 YUV samples. These modes and the recreation modes save synthetic media; copy every private
original before removing this owned fixture package.

`worker-live` exercises the actual optional live worker at its existing small
profile, two enabled epochs, an independent preview observer, stale-tap rejection
and joined close. Each epoch must admit an actual IDR into the production live
Source. This is not a peer/network or rendered-preview acceptance test. All
worker modes remove the global Activity Context immediately after spawn: codec
creation/recreation and cleanup must use the Activity captured by the worker.
The fixture's bounded waits and generated room times are not camera-clock proof.
Read worker outcomes from `integration`; legacy direct-encoder counters stay at
their default values and do not measure the nested production owners.

`recreate-prepared`, `recreate-running` and `recreate-stopped` call the actual
Activity's `recreate()` once. The UUID and generation survive through an Android
saved-instance Bundle. Generation 1 must finish its exact captured Activity,
codec/file owners and native event loop before generation 2 is created in the
same process. The prepared interruption leaves zero media and a failed, closed
archive; running interruption preserves four frames/133334 us as Partial; the
ordered confirmed Stop stays Saved. Generation 2 creates independent owners and
saves its own four-frame archive. Both nonempty archives are reopened and checked
with MediaExtractor plus the independent MediaCodec decoder. Late old input is
rejected. This exercises production video workers with synthetic input, without
the camera Source or Camera2.

The feature-only Rust close hook calls the exact Activity from the codec owner
after Java confirms close. Each bounded identity receipt checks thread-owned
input/output/release counters before the Java object is released. The two codec
instances per generation include the discarded prime and the reopened component.
Java create/pause/recreate/destroy receipts and a file-only native Destroy footer
remain separate. No UI operation follows the native Destroy event; that event's
join may still publish its final bounded result through the retained Java Activity
before `NativeActivity.onDestroy()` returns.

Current report: `work/task155-encoder-recreate-verification.json`. All three
repaired requests/six generations pass. The initial two replacement-generation
timeouts remain preserved: the fixture incorrectly waited for an output before
queuing Stop/EOS. Only generation 1 now requires an observed running checkpoint;
generation 2 queues confirmed Stop and verifies every delayed output after drain.
No input pacing, production queue/clock/quality policy or public capture gate was
changed. Eight existing modes also pass. Across both installs, 20 Activities and
outer workers join, 24 recreation-codec closes balance their output releases,
and ten original MP4s decode 40 frames/1920 YUV samples; direct `normal` checks
four more frames/192 samples. Twelve saved MP4 files are byte-identical, including
two retained negative-case files that were not independently decoded. All 234
private files/252778 bytes were copied and byte-compared before uninstall.

The first worker-live UUID remains a negative result: the default codec format
reported level 4.1, exceeding the unchanged live Source limit. The dedicated live
open now requests level 3.1 at the existing small profile. Actual SPS constraint
bits/level still gate publication; an Android level hint is not an output cap.
The original path does not use this live hint. Final normal and interrupted MP4s
are byte-identical to those before the live repair. Never overwrite the original
negative or relaunch its UUID.

The production adapter requests Baseline AVC, CBR, explicit rate/bitrate and
limited-range BT.709 SDR. Unsupported formats/layouts fail without substitution.
Flexible YUV input Images provide their own row/pixel strides. All plane bounds
and aliases are checked before writing; overlapping U/V are accepted only as
separate alternating chroma samples. A codec input/borrow cannot escape queue
or close. Output packet timing must match the next admitted input PTS; duration
is retained from that input, since MediaCodec does not provide output duration.
Queue budgets, deadlines and exact release do not guarantee a hard bound on
vendor Binder calls or release itself. Capture factories remain disabled.

Primary references: [MediaCodec raw images and EOS](https://developer.android.com/reference/android/media/MediaCodec),
[flexible YUV](https://developer.android.com/reference/android/media/MediaCodecInfo.CodecCapabilities#COLOR_FormatYUV420Flexible),
[Image YUV plane contracts](https://developer.android.com/reference/android/media/Image.Plane),
and [encoder configuration](https://developer.android.com/reference/android/media/MediaFormat).
