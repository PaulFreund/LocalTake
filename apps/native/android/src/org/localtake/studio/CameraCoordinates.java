package org.localtake.studio;

import android.hardware.camera2.CameraCharacteristics;

/** Immutable raw-stream agreement for upright, unmirrored natural-device output.
 * Logical cameras require per-frame physical orientation and are not guessed. */
final class CameraCoordinates {
    final int width,height,angle;
    private CameraCoordinates(int width,int height,int angle) {
        this.width=width;this.height=height;this.angle=angle;
    }
    static CameraCoordinates plan(int outputWidth,int outputHeight,int angle,int[] capabilities) {
        CameraFrame.bytes(outputWidth,outputHeight);
        if(capabilities==null||!(angle==0||angle==90||angle==180||angle==270))
            throw new IllegalArgumentException("Unconfirmed camera orientation");
        for(int value:capabilities)
            if(value==CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_LOGICAL_MULTI_CAMERA)
                throw new IllegalArgumentException("Per-frame physical camera orientation required");
        int width=angle%180==0?outputWidth:outputHeight;
        int height=angle%180==0?outputHeight:outputWidth;
        CameraFrame.bytes(width,height); // Preserve the existing raw-frame budget.
        return new CameraCoordinates(width,height,angle);
    }
}
