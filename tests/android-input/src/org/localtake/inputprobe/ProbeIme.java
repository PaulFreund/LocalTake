package org.localtake.inputprobe;

import android.inputmethodservice.InputMethodService;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.TextView;

/** Test APK only. Never included in the application or used on a personal device. */
public final class ProbeIme extends InputMethodService {
    static ProbeIme active;

    @Override public void onCreate() { super.onCreate(); active = this; }
    @Override public void onDestroy() { active = null; super.onDestroy(); }
    @Override public boolean onEvaluateFullscreenMode() { return false; }
    @Override public View onCreateInputView() {
        TextView view = new TextView(this);
        view.setText("LocalTake isolated IME probe");
        view.setTextSize(16);
        view.setPadding(16, 16, 16, 16);
        return view;
    }

    static ProbeIme requireTarget() {
        ProbeIme ime = active;
        EditorInfo editor = ime == null ? null : ime.getCurrentInputEditorInfo();
        if (editor == null || !"org.localtake.studio".equals(editor.packageName)
                || ime.getCurrentInputConnection() == null) {
            throw new IllegalStateException("No active LocalTake editor");
        }
        return ime;
    }
}
