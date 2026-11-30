# Windows Screen original boundary

`screen_track_probe` exercises the shared Screen track, exact-size conversion,
QPC admission and actual Windows H.264/original/export owners. The ignored OS
case creates a new own 640×360 synthetic GDI window, checks its PID, and uses a
test-only `CreateForWindow` constructor. It does not exercise the system picker
or the normal main/room entry. The creation STA remains pumped until capture
join and item release, then shuts down its queue and joins the target thread.

Build the example test binary with `cargo test -p localtake-native --example
screen_track_probe --no-run --locked --offline`. Copy the resulting binary
before execution. Run only the nonignored `screen_frame::tests` first. Run
`screen_frame::tests::full_color_corpus_for_independent_reference --exact
--ignored` with a fresh direct `work/` child in
`LOCALTAKE_SCREEN_TRACK_CONVERSION_ROOT` named `screen-track-conversion-<32 hex>`.
Run `probe::own_compositor_screen_original
--exact --ignored --test-threads=1` separately with another fresh direct `work/`
child in `LOCALTAKE_SCREEN_TRACK_ROOT` named `screen-track-runtime-<32 hex>`.
Never pass an arbitrary window or display. Neither root may already exist.

The color corpus stores BGRA and NV12 for an independent full-channel oracle.
The OS case stores one actual raw/converted pair, twelve measured presentation
intervals, a private Screen original and a verified video remux. A thirteenth
actual frame supplies the last measured duration; it is not recorded. Source
QPC values are retained in the test proof and never replaced by arrival time.
The room clock exchange is synthetic; this is not a WSS/physical clock proof.

Geometry stays exact and even, inside the explicitly chosen quality ceiling.
No thumbnail/scaling, alpha discard or implicit HDR/sRGB assumption is allowed.
The known SDR fixture is explicitly confirmed; arbitrary WGC color/HDR admission
is pending. Conversion linearizes sRGB, applies BT.709 transfer, then produces
limited-range NV12 with centered 2×2 box chroma. Camera defaults are unchanged.
Screen Media Foundation input/output attributes are checked. Because this host's
encoder omits color/chroma VUI despite accepting these attributes, the Screen
AVCC description explicitly signals BT.709 limited range and centered chroma.
Only those SPS metadata fields and fixed-frame-rate=false change; slice coding
and the native SPS used to validate/strip encoder headers remain untouched.
Conflicting explicit color/chroma, unsupported SPS geometry/profile or malformed
headers fail closed. Independent parsing of the actual exported MP4 is required.

This stage does not enable Screen recording in the UI. Sparse/static input still
needs a recording cadence/stop policy: the existing encoder accepts samples up
to one second and MP4 segments up to four seconds. The bridge itself accepts a
fresh frame after a long gap, while rejecting stale frames and uncertain or
reversed QPC. No camera timeout or original-format limit is relaxed, no frame is
invented, and no complete static-window/normal Screen Recorder claim is made.
