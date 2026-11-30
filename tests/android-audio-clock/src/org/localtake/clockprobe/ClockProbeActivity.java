package org.localtake.clockprobe;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.os.Bundle;
import android.view.View;
import android.widget.AdapterView;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.TextView;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;

/** Separate synthetic-device fixture. It never stores audio or contacts a server. */
public final class ClockProbeActivity extends Activity {
    static { System.loadLibrary("clockprobe"); }
    private static native void prepareTrace();
    private static native String runTrace(int deviceId, boolean waitFirst, int delayMs, int bufferFrames);
    private static native void cancelTrace();
    private AudioDeviceInfo[] devices = new AudioDeviceInfo[0];
    private Spinner input;
    private TextView status;
    private Button grant, query, wait, eager, delayed, buffered;
    private Thread worker;
    private boolean resumed;
    private long generation;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        ScrollView scroll = new ScrollView(this);
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(24, 24, 24, 24);
        box.setOnApplyWindowInsetsListener((view, insets) -> {
            view.setPadding(24 + insets.getSystemWindowInsetLeft(),
                    24 + insets.getSystemWindowInsetTop(),
                    24 + insets.getSystemWindowInsetRight(),
                    24 + insets.getSystemWindowInsetBottom());
            return insets;
        });
        scroll.addView(box);
        TextView notice = new TextView(this);
        notice.setText("LocalTake isolated AAudio clock probe\nUse only the verified synthetic AVD. Three seconds; counters/timestamps only. No samples saved, no network.");
        box.addView(notice);
        grant = button(box, "Allow microphone", () -> {
            if (resumed && !granted()) requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO}, 15502);
        });
        query = button(box, "Read inputs", () -> {
            devices = ((AudioManager)getSystemService(AUDIO_SERVICE)).getDevices(AudioManager.GET_DEVICES_INPUTS);
            String[] labels = new String[devices.length + 1];
            labels[0] = "Select an input explicitly";
            for (int i = 0; i < devices.length; i++) labels[i + 1] = devices[i].getProductName().toString();
            input.setAdapter(new ArrayAdapter<String>(this, android.R.layout.simple_spinner_dropdown_item, labels));
            update();
        });
        input = new Spinner(this);
        box.addView(input);
        input.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
            public void onItemSelected(AdapterView<?> parent, View view, int position, long id) { update(); }
            public void onNothingSelected(AdapterView<?> parent) { update(); }
        });
        wait = button(box, "Wait for timestamp then read", () -> start(true, 0, 0));
        eager = button(box, "Read immediately", () -> start(false, 0, 0));
        delayed = button(box, "Delay first block 80 ms", () -> start(true, 80, 0));
        buffered = button(box, "Delay 80 ms with larger buffer", () -> start(true, 80, 12000));
        button(box, "Cancel", () -> cancelTrace());
        status = new TextView(this);
        status.setText("Idle. Grant alone does not open a source.");
        box.addView(status);
        setContentView(scroll);
        update();
    }
    private Button button(LinearLayout box, String label, Runnable action) {
        Button button = new Button(this);
        button.setText(label);
        button.setOnClickListener(view -> action.run());
        box.addView(button);
        return button;
    }
    private boolean granted() { return checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED; }
    private void update() {
        if (grant == null || wait == null) return;
        boolean idle = worker == null;
        grant.setEnabled(idle && resumed && !granted());
        query.setEnabled(idle);
        input.setEnabled(idle);
        boolean ready = idle && resumed && granted() && input.getSelectedItemPosition() > 0;
        wait.setEnabled(ready);
        eager.setEnabled(ready);
        delayed.setEnabled(ready);
        buffered.setEnabled(ready);
    }
    private void start(boolean waitFirst, int delayMs, int bufferFrames) {
        int index = input.getSelectedItemPosition() - 1;
        if (!resumed || worker != null || !granted() || index < 0 || index >= devices.length) return;
        final int id = devices[index].getId(); // Volatile, never written to the result.
        final long run = ++generation;
        prepareTrace(); // Before start: onPause cancellation cannot be reset by the worker.
        status.setText("Running; the native owner will stop and close before returning.");
        worker = new Thread(() -> {
            String result = runTrace(id, waitFirst, delayMs, bufferFrames);
            String filename = delayMs > 0 ? (bufferFrames > 0 ? "clock-buffered-delay.json" : "clock-delay.json") : (waitFirst ? "clock-wait-first.json" : "clock-eager.json");
            String saved = filename;
            try (FileOutputStream file = openFileOutput(filename, MODE_PRIVATE)) {
                file.write(result.getBytes(StandardCharsets.UTF_8));
            } catch (Exception error) { saved = "Result write failed: " + error.getClass().getSimpleName(); }
            final String outcome = saved;
            runOnUiThread(() -> {
                if (run != generation) return;
                worker = null;
                status.setText("Finished: " + outcome + "\nNative owner returned after stop and close. Read private metadata with the verified SDK fixture.");
                update();
            });
        }, "LocalTakeClockProbe");
        worker.start();
        update();
    }
    @Override protected void onResume() { super.onResume(); resumed = true; update(); }
    @Override protected void onPause() {
        resumed = false;
        cancelTrace();
        Thread active = worker;
        if (active != null) {
            try { active.join(1500); } catch (InterruptedException error) { Thread.currentThread().interrupt(); }
        }
        update();
        super.onPause();
    }
    @Override public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(code, permissions, results);
        update();
    }
}
