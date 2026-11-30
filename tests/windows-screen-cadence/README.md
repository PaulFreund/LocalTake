# Screen presentation holds and source provenance

Normal Screen source/Recorder/live binding remains pending. This stage separates
measured raw Screen timestamps from presentation holds, using the unchanged
strict QPC/color bridge. Frames must be supplied in increasing source order.
The latest pre-Start frame may seed presentation at Start; that is a hold, not a
new capture. Post-stop frames are excluded. Maximum hold500ms, lookahead100ms,
eight raw descriptors/64MiB. No eviction on pressure. Late frame/Stop crossing
already emitted time fails, and the owner must preserve a partial recording.
The lookahead is a policy, not a Windows delivery-latency guarantee.

The Screen writer requires provenance; generic unmarked video input and the
current camera original-mute gate are rejected for Screen. Each H.264 picture
contains user_data_unregistered SEI UUID83743855-4d65-4f7c-95d4-0b4a671d0155.
Payload after the16-byte UUID: version1(u8), kind0captured/1held(u8), original
QPC100ns(i64BE), source-local-us(u64BE), presentation-us(u64BE), duration-us(u32BE).
H.264 escaping applies. These are provenance declarations, not signatures or
physical synchronization proofs. The SEI travels inside hashed AVC access units
and survives original segment verification and video remux.
It is inserted immediately before the first VCL NAL; native delimiters and
native buffering-period/timing SEI keep their original prefix order.

The Windows Screen codec requests and checks an IDR on the first picture at
least2s after the previous request, independently of frame count. With contiguous
pictures lasting at most500ms, requests are2–2.5s apart. Existing1s encoder sample and4s
original segment limits, camera/Android cadence and clock gates stay unchanged.
No thumbnail, rescaling or source timestamp substitution is used.

Build `cargo test -p localtake-native --example screen_cadence_probe --no-run
--locked --offline`. Freeze the binary, then run only `screen_cadence::tests` and
`video_worker::screen::tests` for pure contracts. The ignored
`probe::own_static_window_holds_and_durable_segments --exact --ignored
--test-threads=1` requires an explicit fresh direct work child named
screen-cadence-runtime-<32hex> in LOCALTAKE_SCREEN_CADENCE_ROOT. It creates only a
new own640×360 GDI window, no paint timer, one explicit pixel change, and a pumped
creation dispatcher. The test-only own-PID constructor is not normal selection.

The actual run covers13.250001s, including long static source gaps and a static
tail ending at the valid shared Stop. It requires sealed segments before Stop,
complete joined originals, reopened verification and video remux. An independent
AVC parser must compare every durable SEI with measured source/probe evidence,
verify segment boundaries/IDRs and feed the unchanged production decoder. The
room exchanges are synthetic; no actual room, peer, device or arbitrary desktop
is captured. All owner joins/dispatcher shutdowns must complete before success.
