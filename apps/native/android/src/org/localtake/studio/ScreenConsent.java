package org.localtake.studio;

import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.media.projection.MediaProjectionManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;

/** Explicit per-Activity consent. The grant Intent never leaves memory or the
 * native owner's one factory call. No automatic request/regrant on Resume. */
final class ScreenConsent {
    static final ProjectionLease.Registry REGISTRY=new ProjectionLease.Registry();
    private final LocalTakeActivity activity;
    private final Handler main=new Handler(Looper.getMainLooper());
    private ProjectionLease lease;
    private Intent grant;
    private boolean destroyed;
    ScreenConsent(LocalTakeActivity activity) {this.activity=activity;}
    synchronized boolean pending() {return lease!=null&&(lease.awaitingResult()||lease.dialogPending());}
    synchronized int status(long expectedToken) {
        if(Build.VERSION.SDK_INT<34)return 4;
        if(lease==null||lease.token!=expectedToken||!REGISTRY.current(lease))return 0;
        if(lease.dialogPending())return 1;
        if(lease.error()!=0)return 3;
        return lease.readyToClaim()?2:5;
    }
    long request() {
        final ProjectionLease value;
        synchronized(this) {
            if(destroyed||!activity.storageResumed()||Build.VERSION.SDK_INT<34||(lease!=null&&!lease.retirable()))return 0;
            // Durable before launch: an old process's pending Activity result
            // cannot share a fresh request code after recreation/restart.
            // Existing DocumentExport uses15510..64999; camera uses16000..32767.
            synchronized(REGISTRY) {
                if(!REGISTRY.available())return 0;
                SharedPreferences prefs=activity.getSharedPreferences("screen-projection",Activity.MODE_PRIVATE);
                int code=prefs.getInt("nextRequest",1);
                if(code<1||code>14999||!prefs.edit().putInt("nextRequest",code+1).commit())return 0;
                value=REGISTRY.begin(activity,code);if(value==null)return 0;
                lease=value;
            }
        }
        if(!main.post(()->launch(value))){cancel(value.token);return 0;}return value.token;
    }
    private void launch(ProjectionLease value) {
        synchronized(this){
            if(lease!=value||!REGISTRY.current(value))return;
            if(destroyed||!activity.storageResumed()||value.error()!=0){cancel(value.token);return;}
            if(!value.launch())return;
        }
        try {
            MediaProjectionManager manager=activity.getSystemService(MediaProjectionManager.class);
            if(manager==null)throw new IllegalStateException("Screen permission unavailable");
            activity.startActivityForResult(manager.createScreenCaptureIntent(),value.requestCode);
        }catch(RuntimeException failure){cancel(value.token);}
    }
    boolean result(int code,int resultCode,Intent data) {
        synchronized(this) {
            if(lease==null||code!=lease.requestCode)return false;
            if(!lease.dialogPending())return true; // no duplicate result can replace the grant
            if(destroyed||!REGISTRY.current(lease)||!lease.result(resultCode==Activity.RESULT_OK&&data!=null)){
                cancel(lease.token);return true;
            }
            grant=data;
        }
        resumed();return true;
    }
    void resumed() {
        final ProjectionLease value;
        synchronized(this) {
            value=lease;
            if(destroyed||!activity.storageResumed()||grant==null||value==null||!value.requestService())return;
        }
        try {
            activity.startForegroundService(new Intent(activity,ScreenProjectionService.class)
                .putExtra("screenProcess",REGISTRY.incarnation).putExtra("screenToken",value.token));
        }catch(RuntimeException failure){
            // No proof that a late service cannot still arrive: retain the
            // exact slot until onDestroy acknowledges it (or process death).
            value.stop(ProjectionLease.ACCESS);
        }
    }
    synchronized long token() {
        ProjectionLease value=lease;
        if(destroyed||!activity.storageResumed()||grant==null||value==null||!REGISTRY.current(value)||!value.readyToClaim())return 0;
        return value.token;
    }
    ScreenCapture claim(long expectedToken) {
        if(Looper.myLooper()==Looper.getMainLooper())throw new IllegalStateException("Screen claim on UI thread");
        final ProjectionLease value;
        synchronized(this) {
            value=lease;
            if(destroyed||!activity.storageResumed()||grant==null||value==null||expectedToken<=0||value.token!=expectedToken||!REGISTRY.current(value))return null;
            ScreenCapture capture=new ScreenCapture(activity,value,grant);
            if(!value.claim(expectedToken))return null;
            grant=null;return capture;
        }
    }
    void cancel(long expectedToken) {
        final ProjectionLease value;
        synchronized(this){value=lease;if(value==null||!value.stop(expectedToken,ProjectionLease.STOP))return;grant=null;}
        ScreenProjectionService.finish(value);REGISTRY.retire(value);
    }
    void paused() {
        final long token;
        synchronized(this){token=lease!=null&&!lease.dialogPending()?lease.token:0;}
        if(token>0)cancel(token);
    }
    void destroyed() {
        final long token;
        synchronized(this){destroyed=true;if(lease==null)return;lease.activityGone();token=lease.token;}
        cancel(token);
    }
}
