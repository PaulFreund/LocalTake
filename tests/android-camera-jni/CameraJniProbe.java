package org.localtake.studio;

import android.Manifest;
import android.app.NativeActivity;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.util.AtomicFile;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Test-only NativeActivity: actual AndroidApp + production CameraCapture/JNI.
 * The host must explicitly select one owned software-AVD camera. No raw files. */
public final class CameraJniProbe extends NativeActivity {
    private final CameraOwnership.Activity activity=CameraCapture.activityCreated();
    private volatile boolean resumed,valid;
    private volatile CameraCapture capture;
    private final CountDownLatch releaseEvents=new CountDownLatch(1);
    private String id,mode,camera;
    @Override public void onCreate(Bundle state) {
        id=getIntent().getStringExtra("id");mode=getIntent().getStringExtra("mode");camera=getIntent().getStringExtra("camera");
        valid=id!=null&&id.matches("[0-9a-f-]{36}")&&mode!=null
            &&("normal".equals(mode)||"consumer-error".equals(mode)||"consumer-panic".equals(mode)
                ||"jni-exception".equals(mode)||"join-timeout".equals(mode)||"stop-prepared".equals(mode)||"pause-prepared".equals(mode)
                ||"clock-pairs".equals(mode)||"clock-frames".equals(mode)||"clock-future".equals(mode))
            &&"android-camera:30".equals(camera)&&"ranchu".equals(Build.HARDWARE)
            &&Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")
            &&checkSelfPermission(Manifest.permission.CAMERA)==PackageManager.PERMISSION_GRANTED
            &&!new File(getFilesDir(),id+".json").exists();
        super.onCreate(state);
        if(!valid)finish();
    }
    @Override public void onResume(){resumed=true;CameraCapture.activityResumed(activity);super.onResume();}
    @Override public void onPause(){resumed=false;CameraCapture.activityPaused(activity,false);super.onPause();}
    @Override public void onDestroy(){
        resumed=false;CameraCapture.activityPaused(activity,true);releaseEvents.countDown();super.onDestroy();
        if(valid)try{write(id+"-destroyed.json","{\"nativeActivityDestroyed\":true,\"pid\":"+android.os.Process.myPid()+"}");}
        catch(Exception error){android.util.Log.e("LocalTakeCameraProbe","Destroy receipt failed");}
    }
    public String[] localTakeCameraProbeArgs(){return valid?new String[]{id,mode,camera}:new String[0];}
    public long localTakeCameraActivityGeneration(){return activity.generation;}
    private static native void localTakeCameraChanged(long wake,long activity,long capture);
    public CameraCapture localTakeOpenCamera(String id,int width,int height,int fps,long wake) throws Exception {
        if(!valid||!resumed||wake<=0||!CameraInventory.row("0",null).startsWith(camera+"\t"))return null;
        capture=CameraCapture.open(this,activity,()->valid&&resumed,id,width,height,fps,
            value->localTakeCameraChanged(wake,value.activityGeneration(),value.generation()),closed->{});
        return capture;
    }
    public boolean localTakeCameraProbeHoldEvents() throws Exception {
        CameraCapture owner=capture;if(owner==null)return false;
        java.lang.reflect.Field field=CameraCapture.class.getDeclaredField("handler");field.setAccessible(true);
        Handler handler=(Handler)field.get(owner);CountDownLatch entered=new CountDownLatch(1);
        if(handler==null||!handler.post(()->{entered.countDown();try{releaseEvents.await(10,TimeUnit.SECONDS);}catch(InterruptedException e){Thread.currentThread().interrupt();}}))return false;
        return entered.await(2,TimeUnit.SECONDS);
    }
    public void localTakeCameraProbeReleaseEvents(){releaseEvents.countDown();}
    public void localTakeCameraProbeReady() throws Exception {write(id+"-ready.json","{\"prepared\":true,\"pid\":"+android.os.Process.myPid()+"}");}
    public void localTakeCameraProbeComplete(String json) throws Exception {
        write(id+".json",new org.json.JSONObject(json).put("pid",android.os.Process.myPid()).toString());runOnUiThread(this::finish);
    }
    private void write(String name,String json) throws Exception {
        if(!valid||json.length()>8192||new File(getFilesDir(),name).exists())throw new IllegalStateException("Probe output budget/identity");
        AtomicFile file=new AtomicFile(new File(getFilesDir(),name));FileOutputStream stream=null;
        try{stream=file.startWrite();stream.write(json.getBytes(StandardCharsets.UTF_8));stream.getFD().sync();file.finishWrite(stream);}
        catch(Exception error){if(stream!=null)file.failWrite(stream);throw error;}
    }
}
