package org.localtake.studio;

public final class MicrophoneActivityTest {
    private static void check(boolean value) { if (!value) throw new AssertionError(); }
    public static void main(String[] args) throws Exception {
        MicrophoneActivity activity = new MicrophoneActivity();
        check(activity.current(true) == 0);
        activity.resumed();
        long first = activity.current(true);
        check(first > 0 && activity.current(false) == 0);
        activity.paused();
        check(activity.current(true) == 0);
        activity.resumed(); // Coalesced native callbacks cannot reuse old capture.
        long second = activity.current(true);
        check(second > first && second != first);
        MicrophoneActivity replacement = new MicrophoneActivity();
        replacement.resumed();
        check(replacement.current(true) > second);
        check(replacement.current(true) != activity.current(true));
        activity.destroyed();
        activity.resumed();
        check(activity.current(true) == 0);
        MicrophoneActivity exhausted = new MicrophoneActivity();
        var field = MicrophoneActivity.class.getDeclaredField("nextEpoch");
        field.setAccessible(true);
        field.setLong(null, Long.MAX_VALUE);
        exhausted = new MicrophoneActivity();
        exhausted.paused();
        exhausted.resumed();
        check(exhausted.current(true) == 0);
        check(new MicrophoneActivity().current(true) == 0);
        System.out.println("Microphone Activity: permission, quick pause/resume, Activity replacement, destroy and exhaustion passed");
    }
}
