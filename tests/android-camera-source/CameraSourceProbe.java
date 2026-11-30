package org.localtake.studio;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Debug;
import android.util.AtomicFile;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.nio.ByteBuffer;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

/** Explicit owned-AVD test. Every device/session/reader/packet comes from the
 * production CameraCapture. No raw frames, microphone, network or room. */
public final class CameraSourceProbe extends Activity {
    private final CameraOwnership.Activity cameraActivity=CameraCapture.activityCreated();
    private volatile boolean resumed,finished;
    private volatile CameraCapture active;
    private boolean started;
    private String id,mode;
    private MessageDigest frameDigest;
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);id=getIntent().getStringExtra("id");mode=getIntent().getStringExtra("mode");
        if(id==null||!id.matches("[0-9a-f-]{36}")||!("suite".equals(mode)||"lifecycle".equals(mode)||"cadence".equals(mode)||"budget".equals(mode))
                ||!"ranchu".equals(Build.HARDWARE)||!Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")
                ||checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED
                ||new File(getFilesDir(),id+".json").exists()||new File(getFilesDir(),id+".trace").exists()) {finished=true;finish();}
    }
    @Override public void onResume(){super.onResume();resumed=true;CameraCapture.activityResumed(cameraActivity);if(!started&&!finished){started=true;new Thread(this::run,"localtake-camera-source-probe").start();}}
    @Override public void onPause(){resumed=false;CameraCapture.activityPaused(cameraActivity,false);super.onPause();}
    @Override public void onDestroy(){resumed=false;CameraCapture.activityPaused(cameraActivity,true);super.onDestroy();}
    private static void check(boolean value,String reason){if(!value)throw new IllegalStateException(reason);}
    private static String digest(ByteBuffer data) throws Exception {
        MessageDigest digest=MessageDigest.getInstance("SHA-256");digest.update(data.duplicate());return hex(digest.digest());
    }
    private static String hex(byte[] bytes) {
        char[] out=new char[bytes.length*2];String digits="0123456789abcdef";
        for(int i=0;i<bytes.length;i++){out[2*i]=digits.charAt((bytes[i]&255)>>>4);out[2*i+1]=digits.charAt(bytes[i]&15);}
        return new String(out);
    }
    private void write(String name,JSONObject value) throws Exception {
        AtomicFile file=new AtomicFile(new File(getFilesDir(),name));FileOutputStream stream=null;
        try{stream=file.startWrite();stream.write(value.toString().getBytes(StandardCharsets.UTF_8));stream.getFD().sync();file.finishWrite(stream);}
        catch(Exception failure){if(stream!=null)file.failWrite(stream);throw failure;}
    }
    private JSONObject test(String kind,String camera) throws Exception {
        AtomicInteger joined=new AtomicInteger();
        CameraCapture c=CameraCapture.open(this,cameraActivity,()->resumed&&!finished&&!"not-allowed".equals(kind),camera,
                "invalid".equals(kind)?16:1280,"invalid".equals(kind)?16:720,30,value->joined.incrementAndGet());
        check(c!=null,"ProcessSlotUnavailable");
        active=c;JSONArray frames=new JSONArray();boolean heldUnchanged=false,released=false,preparedNoFrames=false,explicitStart=false;
        CameraMailbox.Packet held=null;byte[] heldDigest=null;String problem=null;
        long[] times=new long[4],observed=new long[4],copies=new long[4],digestsNanos=new long[4];
        byte[][] digests=new byte[4][];int frameCount=0;
        JSONObject readyMessage=new JSONObject().put("id",id).put("frameSeen",true).put("pid",android.os.Process.myPid());
        Thread readinessWriter=null;AtomicReference<Exception> readinessFailure=new AtomicReference<>();
        boolean noDevice="invalid".equals(kind)||"not-allowed".equals(kind);
        try {
            if("stop-opening".equals(kind))c.stop();
            else if(noDevice) {
                long end=System.nanoTime()+5000000000L;
                while(c.error()==0&&System.nanoTime()<end){check(c.awaitFrame(100)==null,"UnexpectedFrame");}
                check(c.error()==("invalid".equals(kind)?CameraCapture.FORMAT:CameraCapture.ACCESS),"ValidationError");
            } else {
                check(c.awaitPrepared(10000),"PrepareMissingError"+c.error());
                check(c.prepared()&&!c.running(),"ImplicitStart");
                check(c.awaitFrame(250)==null&&c.error()==0,"FrameBeforeStart");
                preparedNoFrames=true;
                explicitStart=c.start();check(explicitStart&&!c.start(),"ExplicitStartMissingOrRepeated");
                long previous=0;
                int count="normal".equals(kind)?4:1;
                for(int i=0;i<count;i++) {
                    CameraMailbox.Packet packet=null;
                    // Camera2 open/configuration is asynchronous; the first
                    // frame has a separate finite 10s preparation budget.
                    long end=System.nanoTime()+(i==0?10000000000L:2000000000L);
                    while(packet==null&&c.error()==0&&System.nanoTime()<end)packet=c.awaitFrame(500);
                    check(packet!=null,"FrameMissingError"+c.error());
                    long now=CameraCapture.realtimeNanos();frameDigest.update(packet.data.duplicate());byte[] hash=frameDigest.digest();
                    check(packet.timestampNanos>previous&&packet.data.remaining()==1382400&&packet.data.isDirect()&&packet.data.isReadOnly(),"FrameContract");
                    previous=packet.timestampNanos;
                    if("normal".equals(kind)||"lifecycle".equals(kind))check(c.releaseFrame(packet.sequence),"Release");
                    long processed=CameraCapture.realtimeNanos();
                    if("overrun".equals(kind)){held=packet;heldDigest=hash;}
                    // Report signed sensor/elapsedRealtime difference. The
                    // Java format/owner test does not claim Rust correlation
                    // or assume an undocumented 5ms device-clock accuracy.
                    // Formatting/report allocation follows actual camera join.
                    // The active test consumer only hashes/releases and stores
                    // bounded primitive metadata (at most four frames).
                    times[frameCount]=packet.timestampNanos;observed[frameCount]=now;copies[frameCount]=packet.copyNanos;
                    digestsNanos[frameCount]=processed-now;digests[frameCount]=hash;frameCount++;
                }
                if("lifecycle".equals(kind)) {
                    // Metadata fsync must not occupy the frame consumer. The
                    // production owner never writes this test-only sentinel.
                    readinessWriter=new Thread(()->{
                        try{write(id+"-ready.json",readyMessage);}
                        catch(Exception failure){readinessFailure.set(failure);}
                    },"localtake-probe-ready");readinessWriter.start();
                }
                if("overrun".equals(kind)||"lifecycle".equals(kind)) {
                    // Overrun holds its packet. Lifecycle consumes promptly
                    // until the host causes an actual Activity onPause.
                    if("lifecycle".equals(kind)) {
                        long end=System.nanoTime()+15000000000L;
                        while(resumed&&c.error()==0&&readinessFailure.get()==null&&System.nanoTime()<end) {
                            CameraMailbox.Packet packet=c.awaitFrame(500);
                            if(packet!=null)check(c.releaseFrame(packet.sequence),"LifecycleRelease");
                        }
                        check(!resumed&&(c.error()==CameraCapture.LIFECYCLE||c.error()==CameraCapture.ACCESS),"RealPauseMissing");
                    } else {
                        long end=System.nanoTime()+2000000000L;
                        while(c.error()==0&&System.nanoTime()<end)Thread.sleep(5);
                        check(c.error()==CameraMailbox.OVERRUN,"OverrunMissing");
                    }
                }
            }
        } catch(Exception failure) {problem=failure.getClass().getSimpleName()+":"+failure.getMessage();}
        finally {
            check(c.closeAndJoin(5000),"CloseNotJoined");
            if(readinessWriter!=null){readinessWriter.join(3000);check(!readinessWriter.isAlive(),"MetadataWriterNotJoined");check(readinessFailure.get()==null,"MetadataWriteFailed");}
            if(held!=null){heldUnchanged=hex(heldDigest).equals(digest(held.data));released=c.releaseFrame(held.sequence);}
            active=null;
        }
        for(int i=0;i<frameCount;i++)frames.put(new JSONObject().put("timestampNanos",times[i]).put("bytes",1382400).put("sha256",hex(digests[i]))
            .put("observedRealtimeNanos",observed[i]).put("signedAgeNanos",observed[i]-times[i]).put("consumerDigestNanos",digestsNanos[i])
            .put("copyNanos",copies[i]));
        try {
        check(c.joined()&&c.readerClosed()&&joined.get()==1&&c.closeAndJoin(100)&&joined.get()==1,"OwnerNotRetiredExactlyOnce");
        if(noDevice)check(!c.deviceClosedCallback(),"InvalidDeviceOpened");
        else if(!"stop-opening".equals(kind))check(c.deviceClosedCallback(),"DeviceCloseMissing");
        if("normal".equals(kind)||"stop-opening".equals(kind))check(c.error()==0,"UnexpectedStopError"+c.error());
        if("overrun".equals(kind))check(heldUnchanged&&released,"HeldFrameChanged");
        }catch(Exception failure){if(problem==null)problem=failure.getClass().getSimpleName()+":"+failure.getMessage();}
        return new JSONObject().put("kind",kind).put("camera",camera).put("frames",frames).put("failure",problem==null?JSONObject.NULL:problem)
            .put("requestedFps",30).put("nv12SlotBudget",2).put("actualActivityPaused","lifecycle".equals(kind)&&!resumed)
            .put("preparedWithoutFrames",preparedNoFrames).put("explicitStart",explicitStart)
            .put("captureGeneration",c.generation()).put("activityGeneration",c.activityGeneration())
            .put("timestampSource",c.timestampSource()).put("orientation",c.sensorOrientation()).put("error",c.error())
            .put("deviceClosedCallback",c.deviceClosedCallback()).put("readerClosed",c.readerClosed()).put("eventsJoined",c.joined())
            .put("retiredExactlyOnce",joined.get()==1).put("heldFrameUnchanged",heldUnchanged).put("lateReleaseAccepted",released);
    }
    private void testInto(JSONArray cases,String kind,String camera) throws Exception {
        JSONObject result=test(kind,camera);cases.put(result);
    }
    private JSONObject cadence() throws Exception {
        AtomicInteger retired=new AtomicInteger();CameraCapture c=CameraCapture.open(this,cameraActivity,()->resumed&&!finished,"0",1280,720,30,value->retired.incrementAndGet());
        check(c!=null,"CadenceOwnerUnavailable");active=c;String problem=null;
        final int count=120;long[] timestamps=new long[count],copies=new long[count],ages=new long[count];int received=0;
        boolean measured="budget".equals(mode);
        long[] waits=measured?new long[count]:null,waitCpu=measured?new long[count]:null,consumes=measured?new long[count]:null,consumeCpu=measured?new long[count]:null;
        try {
            check(c.awaitPrepared(10000)&&c.awaitFrame(250)==null&&c.start(),"CadenceExplicitStartMissing");
            long end=System.nanoTime()+20000000000L,previous=0;
            while(received<count&&System.nanoTime()<end&&c.error()==0){
                long before=measured?System.nanoTime():0,cpu=measured?Debug.threadCpuTimeNanos():0;
                CameraMailbox.Packet packet=c.awaitFrame(500);if(packet==null)continue;
                long after=measured?System.nanoTime():0,afterCpu=measured?Debug.threadCpuTimeNanos():0;int index=received;
                try {
                    check(packet.sequence==received+1&&packet.timestampNanos>previous&&packet.data.remaining()==1382400&&packet.data.isDirect()&&packet.data.isReadOnly(),"CadencePacketContract");
                    timestamps[received]=packet.timestampNanos;copies[received]=packet.copyNanos;ages[received]=CameraCapture.realtimeNanos()-packet.timestampNanos;
                    previous=packet.timestampNanos;received++;
                }finally{check(c.releaseFrame(packet.sequence),"CadenceRelease");}
                if(measured){waits[index]=after-before;waitCpu[index]=afterCpu-cpu;consumes[index]=System.nanoTime()-after;consumeCpu[index]=Debug.threadCpuTimeNanos()-afterCpu;}
            }
            check(received==count&&c.error()==0,"CadenceIncompleteError"+c.error());
        }catch(Exception failure){problem=failure.getClass().getSimpleName()+":"+failure.getMessage();}
        finally{check(c.closeAndJoin(5000),"CadenceCloseNotJoined");active=null;}
        try{check(c.error()==0&&c.deviceClosedCallback()&&c.readerClosed()&&c.joined()&&retired.get()==1,"CadenceOwnerNotRetired");}
        catch(Exception failure){if(problem==null)problem=failure.getClass().getSimpleName()+":"+failure.getMessage();}
        JSONArray ts=new JSONArray(),copy=new JSONArray(),age=new JSONArray();for(int i=0;i<received;i++){ts.put(timestamps[i]);copy.put(copies[i]);age.put(ages[i]);}
        JSONObject result=new JSONObject().put("kind","cadence").put("camera","0").put("received",received).put("requested",count)
            .put("failure",problem==null?JSONObject.NULL:problem).put("error",c.error()).put("timestampsNanos",ts).put("copiesNanos",copy).put("signedAgesNanos",age)
            .put("deviceClosedCallback",c.deviceClosedCallback()).put("readerClosed",c.readerClosed()).put("eventsJoined",c.joined()).put("retiredExactlyOnce",retired.get()==1)
            .put("rustClockCorrelationClaimed",false).put("physicalRateClaimed",false).put("consumerTimingEnabled",measured);
        if(measured){JSONArray w=new JSONArray(),wc=new JSONArray(),cwall=new JSONArray(),ccpu=new JSONArray();for(int i=0;i<received;i++){w.put(waits[i]);wc.put(waitCpu[i]);cwall.put(consumes[i]);ccpu.put(consumeCpu[i]);}result.put("consumerWaitWallNanos",w).put("consumerWaitCpuNanos",wc).put("consumerUseWallNanos",cwall).put("consumerUseCpuNanos",ccpu);}
        return result;
    }
    private void run() {
        JSONArray cases=new JSONArray();String error=null,traceError=null;boolean tracing=false;
        File trace="budget".equals(mode)?new File(getFilesDir(),id+".trace"):null;
        try {
            // Initialize the test digest provider before reserving a live
            // production packet. Hex/JSON formatting happens after release.
            frameDigest=MessageDigest.getInstance("SHA-256");frameDigest.digest(new byte[1024]);
            if(trace!=null){Debug.startMethodTracingSampling(trace.getAbsolutePath(),4*1024*1024,1000);tracing=true;}
            if("cadence".equals(mode)||"budget".equals(mode))cases.put(cadence());
            else if("lifecycle".equals(mode))testInto(cases,"lifecycle","1");
            else {
                testInto(cases,"normal","0");testInto(cases,"normal","1");
                testInto(cases,"overrun","0");testInto(cases,"invalid","0");
                testInto(cases,"stop-opening","0");testInto(cases,"not-allowed","0");
            }
            for(int i=0;i<cases.length();i++)check(cases.getJSONObject(i).isNull("failure"),cases.getJSONObject(i).optString("failure"));
        }catch(Exception failure){error=failure.getClass().getSimpleName()+":"+failure.getMessage();}
        finally{if(tracing)try{Debug.stopMethodTracing();}catch(Exception failure){traceError=failure.getClass().getSimpleName()+":"+failure.getMessage();}}
        if(trace!=null&&(traceError!=null||!trace.isFile()||trace.length()==0||trace.length()>6*1024*1024)){if(error==null)error="TraceNotConfirmed";}
        try{write(id+".json",new JSONObject().put("id",id).put("mode",mode).put("phase",error==null?"succeeded":"failed")
            .put("error",error==null?JSONObject.NULL:error).put("cases",cases).put("pid",android.os.Process.myPid())
            .put("sharedProductionOwner",true).put("rawMediaSaved",false).put("rustClockCorrelationClaimed",false)
            .put("testOnlySampling",trace!=null).put("samplingIntervalMicros",trace==null?0:1000).put("traceBufferBytes",trace==null?0:4*1024*1024)
            .put("traceFile",trace==null?JSONObject.NULL:trace.getName()).put("traceBytes",trace==null?0:trace.length()).put("traceError",traceError==null?JSONObject.NULL:traceError));}catch(Exception ignored){}
        finished=true;runOnUiThread(this::finish);
    }
}
