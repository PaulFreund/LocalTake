package org.localtake.studio;

import android.Manifest;
import android.app.NativeActivity;
import android.content.pm.PackageManager;
import android.graphics.ImageFormat;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.os.Build;
import android.os.Bundle;
import android.os.Looper;
import android.util.AtomicFile;
import android.util.Range;
import android.util.Size;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.ByteBuffer;
import org.json.JSONArray;
import org.json.JSONObject;

/** Explicit software-AVD fixture. All capture/packing/color/rotation is real
 * production code. No raw media, microphone, network, room or encoder. */
public final class Camera2SourceProbe extends NativeActivity {
    private final CameraOwnership.Activity activity=CameraCapture.activityCreated();
    private volatile boolean valid,resumed,focused,topResumed;
    private volatile CameraCapture capture;
    private String id,mode,camera;
    private final Object setupLock=new Object();
    private final long[] setupEvents=new long[32*3];
    private int setupRows,setupEventCount,openAttempts;
    private boolean foregroundReady;
    private long foregroundWaitNanos;
    private String openGate="not-attempted";
    private volatile JSONObject nativeTrace;
    @Override public void onCreate(Bundle state){
        id=getIntent().getStringExtra("id");mode=getIntent().getStringExtra("mode");camera=getIntent().getStringExtra("camera");
        valid=id!=null&&id.matches("[0-9a-f-]{36}")&&mode!=null
            &&("metadata".equals(mode)||"stop-prepared".equals(mode)||"pause-prepared".equals(mode)||"observe".equals(mode)||"pause-running".equals(mode)
                ||"lease-normal".equals(mode)||"lease-error".equals(mode)||"lease-panic".equals(mode)||"lease-exception".equals(mode)||"lease-benchmark".equals(mode)
                ||"lease-preview-old-first".equals(mode)||"lease-preview-static-first".equals(mode)
                ||"lease-color-normal-first".equals(mode)||"lease-color-probe-first".equals(mode)
                ||"lease-color-divide-first".equals(mode)||"lease-color-shift-first".equals(mode)
                ||"clock-forward".equals(mode)||"clock-reverse".equals(mode)
                ||"observe-prewarm".equals(mode)||"pause-running-prewarm".equals(mode))
            &&("0".equals(camera)||"1".equals(camera))&&"emulated".equals(getIntent().getStringExtra("softwareOnly"))
            &&"ranchu".equals(Build.HARDWARE)&&Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")
            &&checkSelfPermission(Manifest.permission.CAMERA)==PackageManager.PERMISSION_GRANTED
            &&!new File(getFilesDir(),id+".json").exists()&&!new File(getFilesDir(),id+"-ready.json").exists();
        super.onCreate(state);if(!valid)finish();
    }
    private void setupEvent(int code){synchronized(setupLock){
        setupEventCount++;if(setupRows<32){int at=setupRows++*3;setupEvents[at]=code;setupEvents[at+1]=System.nanoTime();setupEvents[at+2]=(resumed?1:0)|(focused?2:0)|(topResumed?4:0);}
        setupLock.notifyAll();
    }}
    @Override public void onResume(){resumed=true;CameraCapture.activityResumed(activity);setupEvent(1);super.onResume();}
    @Override public void onPause(){resumed=false;CameraCapture.activityPaused(activity,false);setupEvent(2);super.onPause();}
    @Override public void onWindowFocusChanged(boolean value){focused=value;setupEvent(value?3:4);super.onWindowFocusChanged(value);}
    @Override public void onTopResumedActivityChanged(boolean value){topResumed=value;setupEvent(value?5:6);super.onTopResumedActivityChanged(value);}
    @Override public void onDestroy(){
        resumed=false;CameraCapture.activityPaused(activity,true);setupEvent(7);super.onDestroy();
        if(valid)try{write(id+"-destroyed.json",new JSONObject().put("nativeActivityDestroyed",true).put("pid",android.os.Process.myPid()).toString());}
        catch(Exception e){android.util.Log.e("Camera2SourceProbe","Destroy receipt failed");}
    }
    public String[] localTakeCamera2Args(){return valid?new String[]{id,mode,camera}:new String[0];}
    private static native long[] nativeColorProbe(int width,int height,ByteBuffer bytes,ByteBuffer table,boolean reference);
    private static native long[] nativeClockProbe(boolean reverse);
    private boolean clockMode(){return "clock-forward".equals(mode)||"clock-reverse".equals(mode);}
    public boolean localTakeCamera2Warm(int step,ByteBuffer bytes,ByteBuffer table,ByteBuffer rotated){
        if(!valid||!("observe-prewarm".equals(mode)||"pause-running-prewarm".equals(mode))
                ||capture!=null||!resumed||Build.VERSION.SDK_INT>=29&&!topResumed
                ||Looper.myLooper()==Looper.getMainLooper()||!NativeCameraCopy.available()
                ||(step!=0&&step!=1))throw new IllegalStateException("Synthetic prewarm guard");
        // Synchronous synthetic owned buffers only, before any camera owner.
        return step==0?NativeCameraCopy.cameraJfif(1280,720,bytes,table.asReadOnlyBuffer())
            :NativeCameraCopy.rotate(1280,720,90,bytes.asReadOnlyBuffer(),rotated);
    }
    public long[] localTakeClockProbe(){
        if(!valid||!clockMode()||capture!=null||!resumed||Build.VERSION.SDK_INT>=29&&!topResumed
                ||Looper.myLooper()==Looper.getMainLooper()||!NativeCameraCopy.available())
            throw new IllegalStateException("Clock-only probe guard");
        return nativeClockProbe("clock-reverse".equals(mode));
    }
    public long[] localTakeCamera2ColorProbe(int width,int height,ByteBuffer bytes,ByteBuffer table,boolean reference){
        CameraCapture c=capture;
        boolean compare="lease-color-divide-first".equals(mode)||"lease-color-shift-first".equals(mode);
        if(!valid||!("lease-color-normal-first".equals(mode)||"lease-color-probe-first".equals(mode)||compare)
                ||!compare&&!reference
                ||c==null||c.running()||c.joined()||c.error()!=0||!c.defaultSrgb()
                ||width!=c.rawWidth()||height!=c.rawHeight())throw new IllegalStateException("Color probe guard");
        return nativeColorProbe(width,height,bytes,table,reference);
    }
    public boolean localTakeCamera2AwaitForeground(int timeoutMillis)throws InterruptedException{
        if(Looper.myLooper()==Looper.getMainLooper()||timeoutMillis<1||timeoutMillis>10000)throw new IllegalArgumentException("Foreground wait");
        long before=System.nanoTime(),end=before+timeoutMillis*1000000L;
        synchronized(setupLock){
            while(valid&&!(resumed&&(Build.VERSION.SDK_INT<29||topResumed))){
                long left=end-System.nanoTime();if(left<=0)break;
                setupLock.wait(left/1000000L,(int)(left%1000000L));
            }
            foregroundWaitNanos=System.nanoTime()-before;
            foregroundReady=valid&&resumed&&(Build.VERSION.SDK_INT<29||topResumed);
            return foregroundReady;
        }
    }
    public void localTakeCamera2Trace(String json)throws Exception{
        if(json.length()>16384||nativeTrace!=null)throw new IllegalStateException("Native trace budget");
        nativeTrace=new JSONObject(json);
    }
    private JSONObject setup()throws Exception{synchronized(setupLock){
        JSONArray events=new JSONArray();for(int i=0;i<setupRows*3;i++)events.put(setupEvents[i]);
        return new JSONObject().put("resumed",resumed).put("focused",focused).put("topResumed",topResumed)
            .put("foregroundReadyBeforeOpen",foregroundReady).put("foregroundWaitNanos",foregroundWaitNanos)
            .put("focusRequired",false).put("foregroundPolicy","resumed and top-resumed; window focus observed separately")
            .put("openAttempts",openAttempts).put("openGate",openGate).put("eventCapacity",32).put("eventCount",setupEventCount)
            .put("eventStride",3).put("eventColumns","event,javaMonotonicNanos,stateBits(resumed1,focused2,top4)")
            .put("events",events);
    }}
    private CameraCharacteristics characteristics()throws Exception{
        if(!valid)throw new IllegalStateException("Software probe guard");
        CameraManager manager=getSystemService(CameraManager.class);if(manager==null)throw new IllegalStateException("Camera manager");
        return manager.getCameraCharacteristics(camera);
    }
    public int[] localTakeCamera2Info()throws Exception{
        CameraCharacteristics c=characteristics();Integer angle=c.get(CameraCharacteristics.SENSOR_ORIENTATION),source=c.get(CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE);
        int a=angle==null?-1:angle;boolean quarter=a==90||a==270;
        // Explicit fixture request: exact raw1280x720, output swapped only in
        // this declared test profile. Product live/record profiles are unchanged.
        return new int[]{quarter?720:1280,quarter?1280:720,30,a,source==null?-1:source};
    }
    private JSONObject metadata()throws Exception{
        CameraCharacteristics c=characteristics();int[] info=localTakeCamera2Info();JSONArray sizes=new JSONArray(),rates=new JSONArray(),caps=new JSONArray();
        StreamConfigurationMap map=c.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);Size[] available=map==null?null:map.getOutputSizes(ImageFormat.YUV_420_888);
        boolean raw=false,swapped=false;long minimum=-1;
        if(available!=null)for(Size s:available){sizes.put(s.getWidth()+"x"+s.getHeight());if(s.getWidth()==1280&&s.getHeight()==720){raw=true;minimum=map.getOutputMinFrameDuration(ImageFormat.YUV_420_888,s);}if(s.getWidth()==720&&s.getHeight()==1280)swapped=true;}
        Range<Integer>[] fps=c.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES);if(fps!=null)for(Range<Integer> f:fps)rates.put(f.getLower()+".."+f.getUpper());
        int[] capabilities=c.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES);if(capabilities!=null)for(int v:capabilities)caps.put(v);
        return new JSONObject().put("camera",camera).put("orientation",info[3]).put("timestampSource",info[4])
            .put("requestedOutputWidth",info[0]).put("requestedOutputHeight",info[1]).put("requestedFps",30)
            .put("explicitFixtureProfile",true).put("raw1280x720Advertised",raw).put("raw720x1280Advertised",swapped).put("rawMinimumFrameDurationNs",minimum)
            .put("yuvSizes",sizes).put("fpsRanges",rates).put("capabilities",caps).put("capabilitiesPresent",capabilities!=null);
    }
    public long localTakeCameraActivityGeneration(){return activity.generation;}
    private static native void localTakeCameraChanged(long wake,long activity,long capture);
    public CameraCapture localTakeOpenCamera(String selected,int width,int height,int fps,long wake)throws Exception{
        int[] info=localTakeCamera2Info();
        synchronized(setupLock){openAttempts++;
            openGate=!valid?"invalid":!resumed?"not-resumed":Build.VERSION.SDK_INT>=29&&!topResumed?"not-top-resumed":capture!=null?"owner-exists":!camera.equals(selected)?"camera":wake<=0?"wake":width!=info[0]||height!=info[1]||fps!=30?"profile":"allowed";
        }
        setupEvent(8);if(!"allowed".equals(openGate))return null;
        capture=CameraCapture.open(this,activity,()->valid&&resumed,selected,width,height,fps,
            c->localTakeCameraChanged(wake,c.activityGeneration(),c.generation()),c->{},true);
        if(capture==null){synchronized(setupLock){openGate="ownership-refused";}}
        return capture;
    }
    private JSONObject captureState()throws Exception{
        CameraCapture c=capture;JSONObject state=new JSONObject().put("ownerExists",c!=null);
        if(c!=null)state.put("prepared",c.prepared()).put("running",c.running()).put("error",c.error())
            .put("rawWidth",c.rawWidth()).put("rawHeight",c.rawHeight()).put("orientation",c.sensorOrientation()).put("timestampSource",c.timestampSource())
            .put("fixedOrientation",c.fixedOrientation()).put("untransformed",c.untransformed()).put("deviceClosedCallback",c.deviceClosedCallback())
            .put("readerClosed",c.readerClosed()).put("eventsJoined",c.joined()).put("captureGeneration",c.generation()).put("activityGeneration",c.activityGeneration());
        if(c!=null&&c.joined()){
            JSONArray trace=new JSONArray();for(long v:c.diagnostics())trace.put(v);
            JSONArray packing=new JSONArray();for(long v:c.packingDiagnostics())packing.put(v);
            state.put("mailboxTrace",trace).put("mailboxHeader","version,capacity,eventCount,storedRows,closed,error")
                .put("mailboxColumns","event,javaMonotonicNanos,sequence,pending,leasedSequence,writingSequence,copyNanos,error")
                .put("mailboxEvents","begin1,publish2,poll3,release4,close5,overrun6")
                .put("packingTrace",packing).put("packingHeader","version,capacity,eventCount,storedRows")
                .put("packingColumns","sequence,wallNs,eventThreadCpuNs(-1unsupported)");
        }
        return state;
    }
    public void localTakeCamera2Ready(boolean running)throws Exception{
        write(id+"-ready.json",new JSONObject().put("prepared",true).put("running",running).put("pid",android.os.Process.myPid()).put("captureState",captureState()).toString());
    }
    public void localTakeCamera2Complete(String json)throws Exception{
        JSONObject result=new JSONObject(json).put("pid",android.os.Process.myPid()).put("captureState",captureState())
            .put("actualProductionCamera2",true).put("syntheticJavaCameraReplacement",false).put("rawMediaSaved",false).put("softwareOnly",true)
            .put("setup",setup()).put("nativeTrace",nativeTrace==null?JSONObject.NULL:nativeTrace);
        if(!"metadata".equals(mode)&&!clockMode()&&nativeTrace==null)result.put("phase","failed").put("traceMissing",true);
        try{result.put("metadata",metadata());}catch(Exception e){result.put("metadataError",e.getClass().getSimpleName());}
        write(id+".json",result.toString());runOnUiThread(this::finish);
    }
    private void write(String name,String json)throws Exception{
        if(!valid||json.length()>32768||new File(getFilesDir(),name).exists())throw new IllegalStateException("Probe budget/identity");
        AtomicFile file=new AtomicFile(new File(getFilesDir(),name));FileOutputStream out=null;
        try{out=file.startWrite();out.write(json.getBytes(StandardCharsets.UTF_8));out.getFD().sync();file.finishWrite(out);}
        catch(Exception e){if(out!=null)file.failWrite(out);throw e;}
    }
}
