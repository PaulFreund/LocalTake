package org.localtake.inputprobe;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.view.inputmethod.InputConnection;
import android.util.Base64;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

/** Shell-only ordered broadcasts exercise the real IME connection. Synthetic text only. */
public final class ProbeReceiver extends BroadcastReceiver {
    @Override public void onReceive(Context context, Intent intent) {
        JSONObject result = new JSONObject();
        try {
            InputConnection connection = ProbeIme.requireTarget().getCurrentInputConnection();
            String mode = intent.getStringExtra("mode");
            String encoded = intent.getStringExtra("text64");
            String text = encoded == null ? "" : new String(Base64.decode(encoded, Base64.DEFAULT), StandardCharsets.UTF_8);
            if (text.length() > 4096) throw new IllegalArgumentException("Probe text exceeds limit");
            boolean accepted = true;
            if ("replace".equals(mode)) {
                connection.finishComposingText();
                CharSequence left = connection.getTextBeforeCursor(4096, 0);
                CharSequence selection = connection.getSelectedText(0);
                CharSequence right = connection.getTextAfterCursor(4096, 0);
                if (left == null || right == null) throw new IllegalStateException("Editor did not return text");
                int length = left.length() + right.length() + (selection == null ? 0 : selection.length());
                accepted = connection.setSelection(0, length) && connection.commitText(text, 1);
            } else if ("commit".equals(mode)) {
                accepted = connection.commitText(text, 1);
            } else if ("compose".equals(mode)) {
                accepted = connection.setComposingText(text, 1);
            } else if ("finish".equals(mode)) {
                accepted = connection.finishComposingText();
            } else if ("burst".equals(mode) || "batch".equals(mode)) {
                boolean batch = "batch".equals(mode);
                if (batch) connection.beginBatchEdit();
                try {
                    for (int i=0; i<text.length(); ) {
                        int next = i + Character.charCount(text.codePointAt(i));
                        accepted &= connection.commitText(text.substring(i, next), 1);
                        i=next;
                    }
                } finally { if (batch) connection.endBatchEdit(); }
            } else if (!"read".equals(mode)) {
                throw new IllegalArgumentException("Unknown probe mode");
            }
            CharSequence before = connection.getTextBeforeCursor(4096, 0);
            CharSequence selected = connection.getSelectedText(0);
            CharSequence after = connection.getTextAfterCursor(4096, 0);
            result.put("ok", true).put("accepted", accepted).put("mode", mode)
                    .put("before", before == null ? JSONObject.NULL : before.toString())
                    .put("selected", selected == null ? "" : selected.toString())
                    .put("after", after == null ? JSONObject.NULL : after.toString());
            setResultCode(0);
        } catch (Exception error) {
            try { result.put("ok", false).put("error", error.toString()); } catch (Exception ignored) { }
            setResultCode(1);
        }
        setResultData(result.toString());
    }
}
