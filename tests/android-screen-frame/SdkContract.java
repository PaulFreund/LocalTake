package org.localtake.studio;

import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.hardware.DataSpace;
import android.media.Image;
import android.os.Build;
import java.nio.ByteBuffer;

/** Compile actual JNI-used members against the installed Android SDK. This
 * method is not run on desktop; main uses only inlined constant values. */
public final class SdkContract {
    static void signatureCheck(Image image) {
        int api=Build.VERSION.SDK_INT;
        int format=image.getFormat(), width=image.getWidth(), height=image.getHeight();
        long timestamp=image.getTimestamp();
        if(api>=33){int space=image.getDataSpace();}
        Rect crop=image.getCropRect();
        int left=crop.left, top=crop.top, right=crop.right, bottom=crop.bottom;
        Image.Plane[] planes=image.getPlanes();
        int row=planes[0].getRowStride(), pixel=planes[0].getPixelStride();
        ByteBuffer bytes=planes[0].getBuffer();
        int capacity=bytes.capacity(), position=bytes.position(), limit=bytes.limit();
        image.close();
    }
    public static void main(String[] args) {
        if(PixelFormat.RGBA_8888!=1||DataSpace.DATASPACE_SRGB!=142671872)
            throw new AssertionError("SDK constants differ from screen boundary");
        System.out.println("PASS sdkConstantGroups=1 (RGBA8/sRGB; no Android runtime calls)");
    }
}
