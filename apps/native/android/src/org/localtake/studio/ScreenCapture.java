package org.localtake.studio;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.graphics.PixelFormat;
import android.hardware.DataSpace;
import android.hardware.HardwareBuffer;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.Image;
import android.media.ImageReader;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

/** One explicit grant,one native worker,one VirtualDisplay. Main callbacks only
 * fence/wake the lease; they never close SDK objects or a borrowed Image.
 * No Java thread,encoder,clock mapping,frame queue or automatic regrant. */
public final class ScreenCapture {
    private final LocalTakeActivity activity;
    private final ProjectionLease lease;
    private final Handler callbacks=new Handler(Looper.getMainLooper());
    private Intent grant;
    private boolean attempted,registered,stopped,imageTraced;
    private MediaProjection projection;
    private VirtualDisplay display;
    private ImageReader bootstrap,reader;
    private final MediaProjection.Callback callback=new MediaProjection.Callback() {
        @Override public void onStop() {lease.stop(ProjectionLease.ACCESS);}
        @Override public void onCapturedContentResize(int width,int height) {lease.geometry(width,height);trace("resize "+width+"x"+height);}
        @Override public void onCapturedContentVisibilityChanged(boolean visible) {lease.visibility(visible);trace("visible "+visible);}
    };
    ScreenCapture(LocalTakeActivity activity,ProjectionLease lease,Intent grant) {
        this.activity=activity;this.lease=lease;this.grant=grant;
    }
    private void owner() {
        lease.requireOwner();
        if(Looper.myLooper()==Looper.getMainLooper())throw new IllegalStateException("Screen SDK call on UI thread");
    }
    private void failed(String stage,RuntimeException failure) {
        lease.stop(ProjectionLease.NATIVE);
        if((activity.getApplicationInfo().flags&ApplicationInfo.FLAG_DEBUGGABLE)!=0)
            Log.w("LocalTakeScreen",stage+" failed",failure);
    }
    private void trace(String stage) {
        if((activity.getApplicationInfo().flags&ApplicationInfo.FLAG_DEBUGGABLE)!=0)
            Log.i("LocalTakeScreen",stage+" geometry="+lease.width()+"x"+lease.height()
                +" prepared="+lease.prepared()+" error="+lease.error());
    }
    private void traceImage(Image image) {
        if(imageTraced||(activity.getApplicationInfo().flags&ApplicationInfo.FLAG_DEBUGGABLE)==0)return;
        imageTraced=true;
        try {Log.i("LocalTakeScreen","first-image "+image.getWidth()+"x"+image.getHeight()
            +" format="+image.getFormat()+" dataspace="+image.getDataSpace());}
        catch(RuntimeException failure){Log.w("LocalTakeScreen","first-image metadata unavailable",failure);}
    }
    public boolean open() {
        owner();
        trace("open");
        if(attempted||lease.error()!=0)return false;
        attempted=true;
        Intent data=grant;grant=null; // consumed even if an SDK call fails
        try {
            MediaProjectionManager manager=activity.getSystemService(MediaProjectionManager.class);
            if(manager==null||data==null)throw new IllegalStateException("Screen grant missing");
            projection=manager.getMediaProjection(Activity.RESULT_OK,data);
            if(projection==null)throw new IllegalStateException("Screen projection missing");
            projection.registerCallback(callback,callbacks);registered=true;
            if(lease.error()!=0)return false;
            int dpi=activity.getResources().getConfiguration().densityDpi;
            if(dpi<1||dpi>10000)throw new IllegalStateException("Screen density unsupported");
            // Android starts capture (and its sizing/visibility callbacks) only
            // with an output Surface. This bounded sink is never acquired or
            // published; confirmed source geometry still gates all consumers.
            bootstrap=ImageReader.newInstance(16,16,PixelFormat.RGBA_8888,2);
            display=projection.createVirtualDisplay("LocalTake",16,16,dpi,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,bootstrap.getSurface(),null,callbacks);
            if(display==null)throw new IllegalStateException("Screen display missing");
            trace("display-created");
            return lease.error()==0;
        }catch(RuntimeException failure){failed("open",failure);return false;}
    }
    public boolean awaitPrepared(int timeoutMillis) throws InterruptedException {
        owner();budget(timeoutMillis);
        trace("prepare-wait");
        long deadline=System.nanoTime()+timeoutMillis*1000000L;
        while(lease.error()==0&&!lease.prepared()){
            long event=lease.event();
            if(lease.prepared()||lease.error()!=0)break;
            int left=remaining(deadline);if(left==0){trace("prepare-deadline");return false;}
            lease.await(event,left);
        }
        if(lease.prepared())try {
            // No bootstrap pixels escape, and no sink remains active while
            // waiting for the user's separate preview/live/original decision.
            if(bootstrap!=null){display.setSurface(null);bootstrap.close();bootstrap=null;}
        }catch(RuntimeException failure){failed("prepare",failure);return false;}
        trace("prepare-result");return lease.prepared();
    }
    public int width() {owner();return lease.width();}
    public int height() {owner();return lease.height();}
    public int error() {return lease.error();}
    public boolean start() {
        owner();if(!lease.prepared()||lease.hasImage()||lease.running()||display==null)return false;
        try {
            if(reader==null){
                // Request an SDR-sRGB output surface. The producer can override
                // it; Rust still checks each delivered Image's actual dataspace.
                reader=new ImageReader.Builder(lease.width(),lease.height())
                    .setDefaultHardwareBufferFormat(HardwareBuffer.RGBA_8888)
                    .setDefaultDataSpace(DataSpace.DATASPACE_SRGB)
                    .setUsage(HardwareBuffer.USAGE_CPU_READ_OFTEN).setMaxImages(2).build();
                reader.setOnImageAvailableListener(source->lease.changed(),callbacks);
                display.resize(lease.width(),lease.height(),activity.getResources().getConfiguration().densityDpi);
            }
            display.setSurface(reader.getSurface());
            boolean active=lease.activate();trace("start-result");return active;
        }catch(RuntimeException failure){failed("start",failure);return false;}
    }
    /** Caller may pause only after releasing its Image. Resuming reuses this
     * display and reader,not a saved permission Intent or a new projection. */
    public boolean pause() {
        owner();if(lease.hasImage()||display==null)return false;
        try {
            if(!lease.pause())return false;
            display.setSurface(null);
            trace("paused");
            // Discard queued images on the owner,never while Rust holds one.
            if(reader!=null)for(int count=0;count<8;count++){
                Image image=reader.acquireNextImage();if(image==null)return lease.error()==0;
                image.close();
            }
            if(reader!=null){lease.stop(ProjectionLease.NATIVE);return false;}
            return lease.error()==0;
        }catch(RuntimeException failure){failed("pause",failure);return false;}
    }
    /** One borrowed Image at a time. Rust read_and_close owns its one close
     * attempt; released() acknowledges that no Rust buffer borrow remains. */
    public Image awaitImage(int timeoutMillis) throws InterruptedException {
        return awaitImage(timeoutMillis,false);
    }
    public Image awaitLatestImage(int timeoutMillis) throws InterruptedException {
        return awaitImage(timeoutMillis,true);
    }
    private Image awaitImage(int timeoutMillis,boolean latest) throws InterruptedException {
        owner();budget(timeoutMillis);
        if(lease.hasImage())throw new IllegalStateException("Screen Image still borrowed");
        long deadline=System.nanoTime()+timeoutMillis*1000000L;
        while(lease.running()){
            long event=lease.event();
            Image image=latest?reader.acquireLatestImage():reader.acquireNextImage();
            if(image!=null){lease.hold(image);traceImage(image);return image;}
            int left=remaining(deadline);if(left==0)return null;
            lease.await(event,left);
        }
        return null;
    }
    public boolean released(Image image) {owner();return lease.released(image);}
    public void requestStop() {lease.stop(ProjectionLease.STOP);}
    public void close() {
        owner();lease.stop(ProjectionLease.STOP);grant=null;
        // This owner call occurs after the Rust borrow scope has ended.
        // Do not retry an individual uncertain Image.close; close its reader.
        if(display!=null){display.setSurface(null);display.release();display=null;}
        if(bootstrap!=null){bootstrap.close();bootstrap=null;}
        if(reader!=null){reader.close();reader=null;}
        if(projection!=null){
            if(!stopped){projection.stop();stopped=true;}
            if(registered){projection.unregisterCallback(callback);registered=false;}
            projection=null;
        }
        lease.sdkClosed();
        ScreenProjectionService.finish(lease);
        ScreenConsent.REGISTRY.retire(lease);
    }
    public boolean closed() {owner();return lease.retirable();}
    /** The Java service/registry retains the exact lease and Activity until
     * service.onDestroy. NativeActivity.onDestroy itself waits for android_main;
     * its native worker must not wait for a later main-looper service callback. */
    public boolean nativeClosed() {owner();return lease.nativeClosed();}
    private static void budget(int millis) {if(millis<0||millis>10000)throw new IllegalArgumentException("Screen wait budget");}
    private static int remaining(long deadline) {
        long nanos=deadline-System.nanoTime();
        return nanos<=0?0:(int)Math.min(10000,Math.max(1,(nanos+999999)/1000000));
    }
}
