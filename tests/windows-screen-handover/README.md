# Screen preview to normal Consent handover

The normal UI shares the same source-choice owner as the Recorder factory. An
admitted Screen is pinned to the volatile Selected lease and UI generation.
Ordinary UI callbacks cannot assert a color contract; without a trusted color
adapter, original recording remains disabled. BGRA8 does not establish SDR/HDR.

Explicit authorization stops a preview, retains a cancellable pending handover,
and commits only after the actual preview thread/native capture join. Room
opening is blocked during that interval. The source-choice mutex rechecks the
room lock at commit, including a room-open race. No choice/freeze opens capture.
The shared source-row renderer notifies ScreenUi after releasing its mutex.
Removing a source updates the reservation; a reserved source cannot reopen local
preview. Revoke/new selection/close invalidate pending work and color admission.
Every extra selection clone retires before the existing session/queue barrier.

Run only the ignored exact native-bin test
`screen_ui::handover_tests::hands_over_only_after_actual_preview_join_and_preserves_selection_generation`
with a frozen test EXE and fresh
`LOCALTAKE_SCREEN_HANDOVER_ROOT=work/screen-handover-runtime-<32hex>` plus
`LOCALTAKE_SCREEN_HANDOVER_CASE=handover|closing`. Each process has its own Slint
context. Own-PID test interop selects only newly created synthetic targets; the
system picker is not repeated. Opaque SDR admission is injected only for the
known test scene, never exposed as a normal user override.

The handover mode checks missing/wrong/stale admission, cancellation before join,
a room-freeze race, then successful joined handover. It checks generic normal
source rows, DeviceUi removal notification, explicit reauthorization without a
new capture, locked immutable Screen Consent, and the normal Recorder Take
opening the exact same selection after three preview captures really joined.
The existing held session fixture replaces the full core actor and uses its
synthetic clock; interruption preserves a partial original. The closing mode
dispatches Slint CloseRequested synchronously during pending handover: no original
source may open/commit. Posted WM_CLOSE and stopping an observer timer cannot
order the callback ahead of already queued timer work. Native WM_CLOSE remains
separately verified in the handover and normal launch modes. All native joins
remain real. JSON records preview joins/lease closes, the close-event kind and
final queue retirement.
No media is attached or published. Normal native launch_with/Core/close smoke
is also targeted separately; no generic, SDK, sensor or real peer test is implied.
