# macOS room audio output

The existing room playback factory now selects a Mac AudioQueue backend. The
existing Slint output switch and hint include macOS. Every new room still starts
muted; the common worker calls the backend only after explicit enable. It keeps
the existing Opus decoder, bounded per-peer playout, mono mixer and room/thread
ownership. No capture source, permission request, file reader or network transport
is added by the backend. The microphone factory remains staged separately.

The worker submits 960 mono frames per quantum. The backend validates finite PCM,
clamps it and copies each sample to both interleaved Float32 channels at 48 kHz.
It reads back the queue application ASBD and requires that exact format. Three
SDK buffers hold 7680 bytes each: 23040 bytes, or 60 ms of application PCM. This
is the configured buffer budget, not measured audible latency or total OS memory.
Three silent quanta prime the queue before Start; latest enable/revision and stop
are checked around creation, preparation, copying, enqueue and Start.

The owned serial dispatch output block returns only one known buffer index to a
three-slot bounded channel. It checks admission, queue generation and identity,
then changes queued to free once. It never dereferences the SDK buffer, copies
PCM, decodes, encodes, writes files, calls queue APIs or acquires an application
mutex. The worker takes each free index once before writing its buffer. Duplicate,
foreign, invalid or failed callbacks retire admission. Capacity uses the existing
cancel signal with 10 ms waits; two seconds without a returned buffer fails the
attempt. These are implementation intervals, not hard timing or energy guarantees.

The backend reuses the input adapter's SDK layouts, bounded generation latch and
Permit type within the crate. Input and output have independent single process
slots and permits. Output watches CurrentDevice and StreamDescription; a reported
change stays failed even after values return. No custom device selector or persisted
output UID is added. The output is the system-managed AudioQueue endpoint. Queue
notifications can be late or absent, already queued audio can still play, and
retirement is not atomic with hardware routing. No instant mute or zero-fallback
claim is made.

Shutdown retires callback admission before draining its executor, immediate Stop
and synchronous Dispose. Even an unstarted or failed partial constructor stays
owned through this path. A Stop failure followed by successful Dispose releases
the permit and reports failure. An uncertain Dispose takes priority, retains the
entire native registration/block/executor/permit without retry, and blocks another
output registration in that process. Room close still waits for the existing
playback worker. Native calls and abrupt process death have no guaranteed cleanup
deadline. No process restart or native resource free is fabricated.

Apple says a reusable output buffer does not prove that its sound has played.
The backend therefore publishes no device position or calibrated audible head.
Existing accepted-quantum reporting remains separate from that missing evidence.
[Apple output callback](https://developer.apple.com/documentation/audiotoolbox/audioqueueoutputcallback),
[synchronous Dispose](<https://developer.apple.com/documentation/audiotoolbox/audioqueuedispose(_:_:)>).

Synthetic tests exercise the actual shared copy/admission/owner with SDK-layout
buffers backed by UnsafeCell. They cover exact stereo PCM, clipping/nonfinite and
extent rejection, silent priming, capacity ownership, duplicate/foreign/late
callbacks, route retirement, constructor/prepare/enqueue/start/stop/dispose failure,
cancel during held preparation, actual held worker disposal, explicit enable and
the actual property C ABI with reused queue addresses. These are Windows tests
with no physical output, not a real AudioQueue or Mac callback ABI proof.

The concrete Mac constructor, typed block, linker and SDK bindings remain
uncompiled/unexecuted on ENVY. The existing syntax-only Apple fixture now checks
the output block and dispatch constructor too. The Mac check script adds the
complete playback filter without starting an app, device, speaker or dialog.
Question #264 remains the access trigger; run that script first on the existing
Mac when access is available. Real routing, conversions, dropout, mute timing,
notification ordering, startup/disposal and audible position still need Mac
acceptance. No Android/iOS or physical Pixel/thermal result follows from this work.

- [Apple dispatch output constructor](<https://developer.apple.com/documentation/audiotoolbox/audioqueuenewoutputwithdispatchqueue(_:_:_:_:_:)>),
  [output block](https://developer.apple.com/documentation/audiotoolbox/audioqueueoutputcallbackblock)
- [Existing input route/notification limits](macos-audio-route.md)
- [Room microphone release handoff](native-audio-handoff.md)
