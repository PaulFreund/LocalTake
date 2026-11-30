package org.localtake.studio;

import android.content.Context;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraManager;
import java.nio.charset.StandardCharsets;
import java.util.HashSet;

/** Connected logical-camera metadata only; never requests permission or opens a device. */
public final class CameraInventory {
    private CameraInventory() {}

    public static String[] query(Context context) throws android.hardware.camera2.CameraAccessException {
        CameraManager manager = context.getSystemService(CameraManager.class);
        if (manager == null) throw new IllegalStateException("Camera inventory unavailable");
        String[] ids = manager.getCameraIdList();
        if (ids == null || ids.length > 128) throw new IllegalStateException("Camera inventory exceeds budget");
        String[] result = new String[ids.length];
        HashSet<String> seen = new HashSet<>();
        for (int i = 0; i < ids.length; i++) {
            // Validate before even passing the ID to another service call.
            row(ids[i], null);
            if (!seen.add(ids[i])) throw new IllegalStateException("Duplicate camera inventory entry");
            Integer facing = manager.getCameraCharacteristics(ids[i]).get(CameraCharacteristics.LENS_FACING);
            result[i] = row(ids[i], facing);
        }
        return result;
    }

    static String row(String id, Integer facing) {
        if (id == null || id.isEmpty() || id.length() > 256 || id.indexOf('\0') >= 0)
            throw new IllegalStateException("Invalid camera inventory entry");
        for (int i = 0; i < id.length(); i++) {
            char c = id.charAt(i);
            if (Character.isHighSurrogate(c)) {
                if (++i >= id.length() || !Character.isLowSurrogate(id.charAt(i)))
                    throw new IllegalStateException("Invalid camera identifier encoding");
            } else if (Character.isLowSurrogate(c)) {
                throw new IllegalStateException("Invalid camera identifier encoding");
            }
        }
        byte[] bytes = id.getBytes(StandardCharsets.UTF_8);
        if (bytes.length > 512 || (facing != null && facing < 0))
            throw new IllegalStateException("Camera inventory entry exceeds contract");
        StringBuilder encoded = new StringBuilder("android-camera:");
        final String hex = "0123456789abcdef";
        for (byte b : bytes) {
            encoded.append(hex.charAt((b & 255) >>> 4));
            encoded.append(hex.charAt(b & 15));
        }
        return encoded.append('\t').append(facing == null ? -1 : facing).toString();
    }
}
