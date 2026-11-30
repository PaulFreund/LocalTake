package org.localtake.studio;

import android.content.Context;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;

/** Connected device metadata only. No stream, focus request or route change. */
public final class AudioInventory {
    private AudioInventory() {}

    public static String[] inputs(Context context) {
        return query(context, AudioManager.GET_DEVICES_INPUTS, "android-input:");
    }

    public static String[] outputs(Context context) {
        return query(context, AudioManager.GET_DEVICES_OUTPUTS, "android-output:");
    }

    private static String[] query(Context context, int direction, String prefix) {
        AudioManager manager = context.getSystemService(AudioManager.class);
        if (manager == null) throw new IllegalStateException("Audio inventory unavailable");
        AudioDeviceInfo[] devices = manager.getDevices(direction);
        if (devices.length > 128) throw new IllegalStateException("Audio inventory exceeds budget");
        String[] result = new String[devices.length];
        for (int i = 0; i < devices.length; i++) {
            AudioDeviceInfo device = devices[i];
            if (device == null || device.getId() <= 0 || device.getType() < 0
                    || (direction == AudioManager.GET_DEVICES_INPUTS
                        ? !device.isSource() : !device.isSink())) {
                throw new IllegalStateException("Invalid audio inventory entry");
            }
            String name = boundedName(device.getProductName());
            result[i] = prefix + device.getId() + "\t" + device.getType() + "\t" + name;
        }
        return result;
    }

    static String boundedName(CharSequence product) {
        String name = product == null ? "" : product.toString();
        if (name.length() <= 512) return name;
        int end = Character.isHighSurrogate(name.charAt(511)) ? 511 : 512;
        return name.substring(0, end);
    }
}
