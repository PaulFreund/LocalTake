# Owned Screen source and Recorder binding

Normal UI consent/live and arbitrary target SDR/HDR admission remain pending.
Screen::new requires an immutable picker selection and separately confirmed
opaque SDR-sRGB/709. It opens nothing; exact geometry is checked against the
selected Original quality. The factory validates exact writer kind/settings,
plan token and origin before opening capture. No camera fallback or resize.

The Source owns and joins WGC plus its conversion/cadence thread. It validates
the first real frame before Prepared, caches only the latest pre-Start frame,
and waits for native events or command wakes with no prepared polling timer.
It drains already pending raw frames before committing presentation time. A
native mailbox overwrite fails this conservative source, including preparation;
raw capture pressure must never become a silently complete Original.
Start requires the prepared token. A seed later than Start fails instead of
inventing earlier coverage. Graceful Stop is a distinct command, matched to the
actual Start. It drains through Stop+100ms, joins capture, then permits Recorder
writer finalization. Interrupt/Drop abort and retain partial media. Cancellation
of close/Recorder finish keeps actual joins and permits resuming the await.

Spec::Screen/Provider::Screen preserve the Screen track. They do not use camera
Timeline, original mute, preview or live observer. The normal Recorder Take
owner uses this provider. Choices::set_screen keeps one separately admitted,
volatile selection, counts it toward the shared track limit, emits generic labels
and freezes it with the existing Consent. Room ownership locks replacement and
removal; the immutable factory survives later selection changes. Camera live
consent/mute is separate. Source-choice UI and RTC Screen slot remain pending.
Future UI shutdown must keep the item creation dispatcher pumping until all
session Screen sources and selections retire. Current normal Screen recording
remains disabled until that ownership and color/consent binding is established.

Build the screen_source_probe example with Cargo test --no-run --locked --offline.
Run only screen_source::tests, screen_capture::command_wait_tests and targeted
Recorder/Writer regression cases. The ignored media_recorder::screen_tests::
owns_static_source_and_recorder_through_cancelled_stop_and_partial_interrupt
requires LOCALTAKE_SCREEN_SOURCE_ROOT pointing to a fresh direct work child
screen-source-runtime-<32hex>. It captures only its own synthetic GDI window.
It checks unconfirmed color/wrong writer rejection before capture, Busy,
prepared cancellation, a6.250001s static source with Stop delivered at the end,
cancelled/resumed Recorder finish, durable progress/reopen/export, and explicit
interruption preserving a partial recording. Room clock is synthetic, no peer.
