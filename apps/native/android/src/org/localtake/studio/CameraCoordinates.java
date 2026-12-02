package org.localtake.studio;

import android.hardware.camera2.CameraCharacteristics;

/** Immutable raw-stream agreement for upright, unmirrored natural-device output.
 * A logical camera is admitted only when every physical camera behind it
 * reports the logical camera's own sensor orientation; then a switch between
 * them cannot turn the picture. Otherwise per-frame physical orientation would
 * be required and is not guessed. */
final class CameraCoordinates {
    final int width,height,angle;
    private CameraCoordinates(int width,int height,int angle) {
        this.width=width;this.height=height;this.angle=angle;
    }
    /** physicalOrientations: SENSOR_ORIENTATION of each physical camera behind a
     * logical one (null when unknown or unreadable). Phones usually expose the
     * main rear and front cameras as logical multi-cameras (Paul 02.12.: no own
     * camera on Android; TASK-0270 reproduced the refusal). */
    static CameraCoordinates plan(int outputWidth,int outputHeight,int angle,int[] capabilities,int[] physicalOrientations) {
        CameraFrame.bytes(outputWidth,outputHeight);
        if(capabilities==null||!(angle==0||angle==90||angle==180||angle==270))
            throw new IllegalArgumentException("Unconfirmed camera orientation");
        for(int value:capabilities)
            if(value==CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_LOGICAL_MULTI_CAMERA) {
                if(physicalOrientations==null||physicalOrientations.length==0)
                    throw new IllegalArgumentException("Per-frame physical camera orientation required");
                for(int physical:physicalOrientations)
                    if(physical!=angle)
                        throw new IllegalArgumentException("Physical camera orientation "+physical+" differs from "+angle);
            }
        int width=angle%180==0?outputWidth:outputHeight;
        int height=angle%180==0?outputHeight:outputWidth;
        CameraFrame.bytes(width,height); // Preserve the existing raw-frame budget.
        return new CameraCoordinates(width,height,angle);
    }
}
