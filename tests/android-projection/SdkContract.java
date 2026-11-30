package org.localtake.studio;

import android.app.Service;
import android.content.pm.ServiceInfo;
import android.graphics.PixelFormat;
import android.media.Image;
import android.os.Build;

/** Compile bridge signatures against real SDK/product classes. Desktop main
 * evaluates only inlined constants,never Android runtime methods. */
public final class SdkContract {
    static Image signatureCheck(LocalTakeActivity activity,ScreenCapture capture,Image image) throws Exception {
        long requested=activity.localTakeRequestScreen();
        int status=activity.localTakeScreenStatus(requested);
        long token=activity.localTakeScreenToken();
        capture=activity.localTakeOpenScreen(token);
        boolean open=capture.open(),prepared=capture.awaitPrepared(0),started=capture.start(),paused=capture.pause();
        int width=capture.width(),height=capture.height(),error=capture.error();
        image=capture.awaitImage(0);if(image!=null){image.close();capture.released(image);}
        image=capture.awaitLatestImage(0);if(image!=null){image.close();capture.released(image);}
        capture.requestStop();capture.close();boolean closed=capture.closed(),nativeClosed=capture.nativeClosed();
        activity.localTakeCancelScreen(requested);return image;
    }
    public static void main(String[] args) {
        if(Service.START_NOT_STICKY!=2||ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION!=32
                ||Build.VERSION_CODES.UPSIDE_DOWN_CAKE!=34||PixelFormat.RGBA_8888!=1)
            throw new AssertionError("SDK constants differ from projection boundary");
        System.out.println("PASS projectionSdkGroups=1 (inlined constants only; no Android runtime)");
    }
}
