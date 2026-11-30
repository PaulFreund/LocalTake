package org.localtake.studio;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;

/** Non-exported, non-sticky service. Foreground acknowledgement precedes the
 * single native-owner claim/getMediaProjection. Never owns a borrowed Image. */
public final class ScreenProjectionService extends Service {
    private static final String CHANNEL="localtake-screen";
    private static ScreenProjectionService current; // Android main thread only
    private ProjectionLease lease;
    private int latestStartId;
    @Override public IBinder onBind(Intent intent) {return null;}
    @Override public int onStartCommand(Intent intent,int flags,int startId) {
        latestStartId=startId;
        ProjectionLease requested=intent==null?null:ScreenConsent.REGISTRY.find(
            intent.getStringExtra("screenProcess"),intent.getLongExtra("screenToken",0));
        if(lease!=null)return START_NOT_STICKY; // no repeat claim/promote, even a stale command
        if(requested==null||!requested.attachService(this)){stopSelfResult(startId);return START_NOT_STICKY;}
        lease=requested;current=this;
        try {
            NotificationManager notifications=getSystemService(NotificationManager.class);
            if(notifications==null)throw new IllegalStateException("Screen notification unavailable");
            notifications.createNotificationChannel(new NotificationChannel(CHANNEL,"Bildschirmfreigabe",NotificationManager.IMPORTANCE_LOW));
            Notification notification=new Notification.Builder(this,CHANNEL)
                .setSmallIcon(android.R.drawable.ic_menu_view).setContentTitle("LocalTake · Bildschirmfreigabe")
                .setContentText("Die ausgewählte Bildschirmfreigabe ist vorbereitet.").setOngoing(true).build();
            startForeground(15503,notification,ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
            if(!lease.foreground(this))finishOnMain(lease);
        }catch(RuntimeException failure){lease.stop(ProjectionLease.ACCESS);finishOnMain(lease);}
        return START_NOT_STICKY;
    }
    static void finish(ProjectionLease value) {
        new Handler(Looper.getMainLooper()).post(()->{
            ScreenProjectionService service=current;
            if(service!=null)service.finishOnMain(value);
        });
    }
    private void finishOnMain(ProjectionLease value) {
        if(lease!=value||!value.mayFinishService())return;
        try {
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelfResult(latestStartId);
        }catch(RuntimeException failure){value.stop(ProjectionLease.NATIVE);}
    }
    @Override public void onDestroy() {
        if(lease!=null){lease.serviceGone(this);ScreenConsent.REGISTRY.retire(lease);}
        if(current==this)current=null;
        super.onDestroy();
    }
    @Override public void onTaskRemoved(Intent rootIntent) {
        if(lease!=null){lease.stop(ProjectionLease.LIFECYCLE);finishOnMain(lease);}
        super.onTaskRemoved(rootIntent);
    }
}
