package org.localtake.studio;

import java.util.concurrent.atomic.AtomicInteger;

/** Request bookkeeping only. The caller holds the Activity permission lock.
 * Every status requires a fresh OS grant; a callback never stores authority. */
final class CameraPermission {
    private static final AtomicInteger NEXT = new AtomicInteger(16000);
    private boolean pending, declined, unavailable, closed;
    private int current;

    int status(boolean osGranted) {
        if (closed) return 4;
        if (osGranted) return 2;
        return pending ? 1 : unavailable ? 4 : declined ? 3 : 0;
    }
    boolean pending() { return pending && !closed; }
    int begin(boolean resumed, boolean otherPending, boolean osGranted) {
        if (closed || !resumed || otherPending || pending || osGranted) return 0;
        int code = NEXT.getAndUpdate(n -> n <= 32767 ? n + 1 : n);
        if (code > 32767) { unavailable = true; return 0; }
        current = code;
        pending = true;
        unavailable = false;
        return code;
    }
    boolean current(int code) { return !closed && pending && code == current; }
    void cancelQueued(int code) { if (current(code)) pending = false; }
    void failed(int code) {
        if (current(code)) { pending = false; unavailable = true; }
    }
    void result(int code, boolean wellFormed, boolean granted) {
        if (!current(code)) return;
        pending = false;
        declined = !wellFormed || !granted;
    }
    void close() { closed = true; pending = false; }
}
