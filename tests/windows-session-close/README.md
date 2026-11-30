# Windows session close ownership

`session_close` owns the one Stop sender and the actual session thread. A close
request made before attachment stays pending; failed setup explicitly closes
the no-worker case. The UI polls only a finished thread for join, then retires
normal Consent/selection clones before ScreenUi may shut down its creation queue.
Stop delivery, an empty channel, and source-stop flags are not join evidence.
Worker errors remain available after join. Repeated close does not spawn work.

A second ignored test runs the normal `launch_with`, real native session thread,
core actor, system lifecycle monitor and actual close callback with a fresh
private profile, no source/room. It posts WM_CLOSE only after discovering and
rechecking the current thread/process's visible normal window inside the live
UI loop. The private Store must reopen after successful launch return. It uses
the frozen native-bin test harness; the normal product EXE is built separately.

Five focused owner tests cover held exit, late attachment, retirement failure,
I/O/panic reporting, Drop join and no-worker setup failure (I/O/panic share a test).
One ignored native UI case runs separately as `mixed` and `active` with a fresh
`LOCALTAKE_SESSION_CLOSE_ROOT=work/session-close-runtime-<32hex>` and
`LOCALTAKE_SESSION_CLOSE_CASE`. Use a frozen native-bin test executable and an
exact filter for `screen_ui::tests::pumps_ui_until_actual_session_sources_and_consent_retire_before_queue_shutdown`.

Both modes create only new own-PID synthetic windows and a real Slint UI. The
normal ScreenUi and SessionClose are used. Own-PID test-only selection interop
replaces the system picker, which was checked earlier. Distinct target selections
feed the actual preview and the real Screen source/normal Recorder Take. A held
fixture worker replaces the full normal session actor; no room transport opens.
The normal source-choice snapshot and Consent are used for Screen. `mixed` adds
synthetic audio/camera factories directly to the fixture Take; no real sensor
opens. Their actual threads wait behind separate release gates after observing
Stop. The test cancels Recorder finalization and resumes it while the UI must
keep pumping. Releasing audio alone must not retire the camera/session/queue.
`active` interrupts an actual static Screen Take after durable segments exist;
its preserved original must remain partial. No new codec/color admission is made.

Native WM_CLOSE is sent only to the freshly verified current-process app HWND.
Repeated close and queued model rendering cannot reopen room commands or clear
the closing UI's busy state. Only after the worker/Recorder/Consent/runtime have
really retired may UI selection clear and queue shutdown finish. Result JSON
records joins/lease closes and event order; no media is attached or published.

The exceptional event-loop-exit fallback retains the queue and pumps native
Windows messages until session retirement; the ordinary case stays inside the
Slint loop. No deadline authorizes abandoning a source or detaching a thread.
Arbitrary SDR/HDR admission, preview-to-session handover, normal recording/live
UI and RTC Screen remain separate pending work. No SDK/device/physical thermal,
real peer or mixed Web/native acceptance is implied.
