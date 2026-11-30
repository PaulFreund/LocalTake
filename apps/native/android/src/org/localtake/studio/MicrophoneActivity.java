package org.localtake.studio;

/** A resumed-Activity capture epoch, independent of remembered OS permission.
 * Even a Pause/Resume shorter than an audio read invalidates the old stream. */
final class MicrophoneActivity {
    // Process-unique, including Activity replacement. Native readers query the
    // current Activity; its authority can never equal an old Activity's token.
    private static long nextEpoch = 1;
    private static synchronized long allocate() {
        long value = nextEpoch;
        if (value > 0) nextEpoch = value == Long.MAX_VALUE ? 0 : value + 1;
        return value;
    }
    private long epoch = allocate();
    private boolean resumed, destroyed;
    synchronized long current(boolean granted) {
        return granted && resumed && !destroyed ? epoch : 0;
    }
    synchronized void resumed() { if (!destroyed) resumed = true; }
    synchronized void paused() {
        resumed = false;
        if (epoch > 0) epoch = allocate();
    }
    synchronized void destroyed() { paused(); destroyed = true; }
}
