# Actual Windows picker and normal Slint screen owner

`cargo build -p localtake-native --example screen_picker_ui_probe --locked --offline`
builds the normal compiled StudioWindow and production ScreenUi bindings in a
separate GUI fixture. It creates only a fresh own640x360 synthetic target. There
is no test-only CreateForWindow shortcut in this example's selection path.

Run the frozen example with one fresh existing UUID directory directly under
`work/screen-picker-runtime-<32hex>`. The target title/PID are in `started.json`.
Use the real Windows picker to select only that exact target, or cancel it.
No real desktop/window/sensor capture is authorized for this fixture.

Bounded own-fixture commands are `command-N.json`, sequential N=1..40, with
`{"sequence":N,"command":"choose|cancel|start|stop|clear|save-preview|destroy-target|close"}`.
They invoke the same compiled Slint callbacks, save a receipt and never enter a
room or start a recorder. `save-preview` stores only the selected synthetic
480x270RGB frame; the full frame must be independently compared. Live state is
mutable until the process exits; only then freeze/hash evidence. `close` requests
normal asynchronous ScreenUi retirement and DispatcherQueue shutdown. An actual
OS close request uses the same owner path. The fixture has a30minute deadline,
no process kill, no installs, no arbitrary target/interop capture argument.

Check actual picker cancel/select, no capture before explicit preview start,
stop clears output and joins, same-selection restart, target-close retirement,
close during picker and close during active preview. Owner evidence distinguishes
capture thread joins, resource closes and UI queue shutdown. This is local
screen preview; normal Screen track/Recorder/live/clock integration remains open.

On this host IAsyncInfo.Cancel does not dismiss the OS picker. The application
revokes the pending result immediately and explains that Windows' Abbrechen must
close the dialog. A later OK cannot revive that result. App close waits for this
actual return before retiring the item-creation queue; it does not destroy the
owner HWND or pretend the native picker has closed.
