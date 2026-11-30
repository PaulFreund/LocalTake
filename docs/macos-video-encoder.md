# macOS H.264 encoding

Stand 2026-11-13, TASK-0155 /376. The shared encoder now admits both landscape UHD (3840×2160) and its quarter-turn portrait geometry (2160×3840), with the same 12,441,600-byte packed NV12 maximum. Even dimensions, frame-rate/bitrate limits, pool, stride and queue bounds remain in force. The Mac screen adapter explicitly retains its landscape envelope; rotated camera admission does not widen that source contract.

Six new portable cases cover rotated limits, full padded capture/encoder copies, source/store/archive completion and normal iOS quality selection. They are included in 220 distinct targeted passes, with no failures or ignored cases in that selection. Synthetic SDK/AVC data does not demonstrate hardware encoding or sensor runtime. The actual normal Mac ARM64 build, syntax-only Apple SDK fixture and independent audit pass: minimum macOS 12.0, SDK 27.2, fixture target 14.0, strict extern-declaration lint, 26 remaining warnings and no code signature. iPhoneOS ARM64 also passes a complete unsigned Xcode package build; Windows and Android normal builds pass on the same product inputs.

Current evidence: work/task155-turn376-checkpoint.json and [native parity](native-parity.md). Hardware UHD runtime, mixed sessions and Release/archive validation remain open. Old access questions and claims of uncompiled adapters below describe the historical implementation stage, not a current blocker. No app, sensor or dialog was started for this build verification.

## Historischer Stand original adapter implementation


The existing video encoder factory, take owner and live camera worker now select
a narrow VideoToolbox adapter on macOS. Capture factories, permissions and source
selection are separate: this change opens no camera, microphone, display, file or
transport. Windows and Android adapter implementations remain unchanged.

The adapter accepts the existing tightly packed, limited-range NV12 settings and
returns the existing AVC `Packet`. It requests a hardware encoder, Baseline
profile, no frame reordering, BT.709 color metadata, the selected bitrate/rate and
a one-second maximum key interval. Unsupported configuration or a missing typed
hardware readback fails explicitly. These are source requirements, not evidence
that a Mac has accepted them or that encoding is fast or energy efficient.

The existing owner thread creates, configures, uses, invalidates and releases the
session. One input picture completes before the next is admitted. The native
pixel pool has an allocation threshold of three; pool exhaustion is an error.
The owner checks NV12 dimensions, two plane shapes, disjoint regions, strides and
extents while holding a write lock. It initializes padding and copies rows without
changing the source. Accepted native buffer data size is at most 32 MiB and row
padding at most 4096 bytes. These checks happen after SDK allocation and do not
bound all encoder/OS memory. Compressed payload is limited to 16 MiB, parameter
sets plus framing to 64 KiB, and NAL count to 256.

VideoToolbox can return output on a different thread. Each call supplies an
escaping block that owns its own delivery state and one-slot channel. The closure
must be `Send + Sync` before conversion to the plain block type supported by the
existing block2 0.6.2. It borrows no encoder, input frame, archive or sink. The
callback checks admission/status/drop flags, retains one sample and uses a
nonblocking send. It performs no bitstream copy or storage work. Duplicate output,
missing output and dropped frames fail; closed old deliveries ignore later calls
and cannot reach another picture's channel. No raw Rust userdata address or
reused generation registry is passed to VideoToolbox.

The owner calls CompleteFrames for the submitted timestamp before consuming that
result. It reads the retained sample only on this owner, checks one ready H.264
sample, copies borrowed SPS/PPS while the format is alive and copies fragmented
CMBlockBuffer data through the SDK copier. Four-byte AVC lengths are explicit;
the existing Annex B/configuration validator checks the bounded representation
and produces the existing muxer format. Changed configuration, non-Baseline
output, missing first IDR, changed dimensions, reordering and nonexact timing fail
instead of replacing metadata or inventing a picture. CMTime must be numeric,
unrounded, in epoch zero and exactly representable in microseconds. Presentation
time and duration must equal the admitted input; a valid decode time must match.

Prime encodes one synthetic limited-range black picture and discards its packet.
It then invalidates/releases that session before creating a new identically
configured one. This keeps the first real timestamp, including zero, strictly
new within its session. The first real picture is forced to IDR and must retain
the confirmed warm-up configuration. Prime never writes to an original or live
sink. Readiness of a later new session still needs actual Mac acceptance.

Finish completes pending native work and releases the session before the existing
storage join and lease release. Failed attempts also retain their owner until
ordinary Rust destruction invalidates/releases the session. The block's owned
captures remain safe if native delivery outlives that owner; Invalidate is not
treated as a callback join. Native calls may block and have no imposed cleanup
deadline. One-frame completion may reduce throughput; no latency, thermal or
power improvement has been measured.

Synthetic Windows tests exercise the shared owner, callback channel, exact time,
NV12 copying, configuration validation and durable MP4 archive. Fake compressed
NALs test container handling, not image decoding. Concrete Mac SDK/FFI/block,
hardware encoder, pixel pool, color conversion and native callback behavior remain
uncompiled/unexecuted on ENVY. The Apple-header fixture is syntax-only; the Mac
check script compiles it and the normal client without starting any source or
output. Run that script first when the existing access question #264 is answered.
The real Edge-folder/Pixel/thermal question #261 remains separate.

- [Apple output handler](https://developer.apple.com/documentation/videotoolbox/vtcompressionoutputhandler)
- [Encode with an escaping handler](<https://developer.apple.com/documentation/videotoolbox/vtcompressionsessionencodeframe(_:imagebuffer:presentationtimestamp:duration:frameproperties:infoflagsout:outputhandler:)>)
- [CompleteFrames ordering](<https://developer.apple.com/documentation/videotoolbox/vtcompressionsessioncompleteframes(_:untilpresentationtimestamp:)>)
- [Session invalidation](<https://developer.apple.com/documentation/videotoolbox/vtcompressionsessioninvalidate(_:)>)
- [Pool allocation threshold](https://developer.apple.com/documentation/corevideo/kcvpixelbufferpoolallocationthresholdkey)
- [Borrowed parameter-set lifetime](<https://developer.apple.com/documentation/coremedia/cmvideoformatdescriptiongeth264parametersetatindex(_:parametersetindex:parametersetpointerout:parametersetsizeout:parametersetcountout:nalunitheaderlengthout:)>)
- [Mac audio output](macos-audio-output.md)

## Fortsetzung261: SDK-Signatur der Property-Ausgabe

Der tatsächliche macOS-SDK26.5-Header deklariert den Ausgabeparameter von VTSessionCopyProperty als void*. Die C-Fixture verwendet jetzt genau diesen Funktionszeigertyp. Der Rust-Encoder, die eigentliche Pointerübergabe und das CF-Eigentum bleiben unverändert; es handelt sich hier um die Korrektur der SDK-Typprüfung. [Apple: VTSessionCopyProperty](<https://developer.apple.com/documentation/videotoolbox/vtsessioncopyproperty(_:key:allocator:valueout:)>). Auf PRIDE bestehen die betroffene Syntaxprüfung und ein unsigned C-SDK-Dylib-Link. Die Dateien wurden nicht geladen oder ausgeführt. Das ersetzt keinen Rust-, Hardwareencoder-, Callback-, PCM- oder Bildnachweis. Alle Encoder-/SPS-/Farb-/Pool-/Zeit- und Close-Logik bleibt erhalten. Der begrenzte Vierdateien-Patch aus TASK-0174 ist bytegleich in ENVY übernommen; der gesamte Unterauftrag ist noch offen.
