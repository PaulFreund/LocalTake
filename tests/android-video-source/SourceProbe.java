package org.localtake.studio;
import android.app.NativeActivity;
import android.os.Build;
import android.os.Bundle;
import android.util.AtomicFile;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.IdentityHashMap;
import org.json.JSONObject;
import org.json.JSONArray;
/** Permission-free native source/codec/file fixture, restricted to owned AVD. */
public final class SourceProbe extends NativeActivity {
    private volatile boolean valid;
    private String id,mode;
    private long startNs;
    private CameraCapture capture;
    private CameraOwnership.Activity cameraActivity;
    private volatile boolean resumed,recreateRequested,recreateCalled,completed;
    private int generation=1;
    private long oldWake,oldActivity,oldCapture;
    private final IdentityHashMap<VideoEncoder,Integer> opened=new IdentityHashMap<>();
    private final JSONArray codecReceipts=new JSONArray();
    private int openCount,closeCount,liveOpenAttempts;
    private boolean liveOpenFault;
    private boolean liveOutputFault,liveOutputReleased;
    private int faultOutputCount,faultReleaseCount;
    private final JSONArray stageTrace=new JSONArray(),lifecycleTrace=new JSONArray();
    private long traceSequence;
    private boolean stageOverflow,lifecycleOverflow,traceEnded;
    private String nativeError="";
    private int diagnosticMisses,originalOpenAttempts,intentionalFault;
    private long[] sourceOpenArguments=new long[0];
    private final java.util.concurrent.CountDownLatch capacityGate=new java.util.concurrent.CountDownLatch(1);
    private boolean capacityHeld,capacityReleaseRequested,capacityOutputReleased;
    private VideoEncoder capacityCodec;
    private int capacityOutputs,capacityReleases;
    private static String bounded(String value){return value==null?"":value.substring(0,Math.min(value.length(),384));}
    // In-memory preparation/lifecycle evidence only; no per-frame trace or I/O.
    private synchronized JSONArray point(String event){
        return new JSONArray().put(++traceSequence).put(android.os.SystemClock.elapsedRealtimeNanos()).put(event)
            .put(Thread.currentThread().getId()).put(valid).put(resumed).put(localTakeCameraActivityGeneration())
            .put(CameraCapture.activityAllowed(cameraActivity)).put(recreateRequested).put(capture!=null).put(originalOpenAttempts);
    }
    private synchronized void event(String event){
        if(!recreation())return;
        if(lifecycleTrace.length()>=24){lifecycleOverflow=true;return;}
        lifecycleTrace.put(point(event));
    }
    public synchronized void localTakeSourceProbeStage(String stage,String worker,String source,String context,String result)throws Exception{
        if(!valid||!recreation()||traceEnded)throw new IllegalStateException("Stage trace identity");
        if(stageTrace.length()>=12){stageOverflow=true;return;}
        stageTrace.put(new JSONObject().put("point",point(bounded(stage))).put("worker",bounded(worker)).put("source",bounded(source))
            .put("context",bounded(context)).put("result",bounded(result)));
    }
    public synchronized void localTakeSourceProbeTraceEnd(String error,int missed){
        nativeError=bounded(error);diagnosticMisses=missed;traceEnded=true;
    }
    public synchronized int localTakeSourceProbeFault(){return intentionalFault;}
    private synchronized JSONObject traces(JSONObject value)throws Exception{
        return value.put("stageTrace",new JSONArray(stageTrace.toString())).put("lifecycleTrace",new JSONArray(lifecycleTrace.toString()))
            .put("traceColumns",new JSONArray(new String[]{"sequence","elapsedNanos","event","thread","valid","resumed","activityGeneration","allowed","recreateRequested","capturePresent","originalOpenAttempts"}))
            .put("stageOverflow",stageOverflow).put("lifecycleOverflow",lifecycleOverflow).put("traceEnded",traceEnded)
            .put("nativeError",nativeError).put("diagnosticMisses",diagnosticMisses).put("intentionalFault",intentionalFault).put("originalOpenAttempts",originalOpenAttempts)
            .put("sourceOpenArguments",new JSONArray(sourceOpenArguments));
    }
    private boolean recreation(){return mode!=null&&mode.startsWith("recreate-");}
    private boolean activeAbort(){return "recreate-controller-active-abort".equals(mode);}
    private boolean rawAbort(){return "recreate-controller-raw-abort".equals(mode);}
    private boolean processRestart(){return rawAbort()||activeAbort()||"recreate-controller-process-live".equals(mode)||"recreate-controller-process-original".equals(mode);}
    private JSONObject previous(String suffix)throws Exception{
        File file=new File(getFilesDir(),id+"-g1-"+suffix+".json");
        if(!file.isFile()||file.length()>16384||java.nio.file.Files.isSymbolicLink(file.toPath())||!file.getCanonicalFile().getParentFile().equals(getFilesDir().getCanonicalFile()))throw new IllegalStateException("Restart receipt scope");
        return new JSONObject(new String(java.nio.file.Files.readAllBytes(file.toPath()),StandardCharsets.UTF_8));
    }
    private String prefix(){return id+"-g"+generation;}
    @Override public void onCreate(Bundle state){
        id=getIntent().getStringExtra("id");mode=getIntent().getStringExtra("mode");
        valid=id!=null&&id.matches("[0-9a-f-]{36}")&&mode!=null
            &&("record".equals(mode)||"live".equals(mode)||"live-source-error".equals(mode)||"unknown".equals(mode)||"changed-color".equals(mode)||"orientation".equals(mode)||"future".equals(mode)||"stop-prepared".equals(mode)||"jfif".equals(mode)||"jfif-switch".equals(mode)||"jfif-unconfirmed".equals(mode)||"jfif-live".equals(mode)||"rotate-90".equals(mode)||"rotate-180".equals(mode)||"rotate-270".equals(mode)||"jfif-rotate-270".equals(mode)||"recreate-prepared".equals(mode)||"recreate-running".equals(mode)||"recreate-stopped".equals(mode)||"recreate-live".equals(mode)||"recreate-combined".equals(mode)||"recreate-combined-live-error".equals(mode)||"recreate-combined-live-encode-error".equals(mode)||"recreate-original-control".equals(mode)||"recreate-original-prepare-fault".equals(mode)||"recreate-source-open-fault".equals(mode)||"recreate-controller-original".equals(mode)||"recreate-controller-live".equals(mode)||processRestart()||"recreate-controller-live-diagnostic".equals(mode)||"recreate-controller-capacity-diagnostic".equals(mode)||"recreate-controller-capacity-consumer".equals(mode)||"recreate-controller-live-consumer".equals(mode))
            &&"ranchu".equals(Build.HARDWARE)&&Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")&&!new File(getFilesDir(),id+".json").exists();
        if(valid)try{
            String restart=getIntent().getStringExtra("restart");
            if((activeAbort()||rawAbort())&&restart!=null){
                JSONObject old=previous("active-checkpoint");int oldPid=old.getInt("pid");
                valid=state==null&&"active-resume".equals(restart)&&id.equals(old.getString("id"))&&mode.equals(old.getString("mode"))
                    &&old.getInt("generation")==1&&old.getBoolean("activeProcessAbort")&&oldPid!=android.os.Process.myPid()
                    &&!new File("/proc/"+oldPid).exists()&&"recording".equals(old.getJSONObject("recorderSnapshot").getString("phase"));
                for(String suffix:new String[]{"result","destroyed","native-ended","controller-failure"})valid=valid&&!new File(getFilesDir(),id+"-g1-"+suffix+".json").exists();
                generation=2;
                if(rawAbort())valid=valid&&old.getBoolean("directSyntheticNv12")&&!old.getBoolean("cameraSourceExercised")&&!old.getBoolean("androidCameraClockExercised");
                else{JSONArray ownership=old.getJSONArray("sourceOwnership");oldWake=ownership.getLong(0);oldActivity=ownership.getLong(1);oldCapture=ownership.getLong(2);}
            }else if(processRestart()&&restart!=null){
                JSONObject result=previous("result"),destroyed=previous("destroyed"),ended=previous("native-ended");
                valid=state==null&&"resume".equals(restart)&&id.equals(result.getString("id"))&&mode.equals(result.getString("mode"))
                    &&result.getInt("generation")==1&&"succeeded".equals(result.getString("phase"))&&result.getBoolean("outerWorkerJoined")
                    &&result.getInt("pid")!=android.os.Process.myPid()&&id.equals(destroyed.getString("id"))&&mode.equals(destroyed.getString("mode"))
                    &&destroyed.getInt("pid")==result.getInt("pid")&&destroyed.getBoolean("nativeActivityDestroyed")&&destroyed.getBoolean("completed")&&!destroyed.getBoolean("changingConfigurations")
                    &&id.equals(ended.getString("id"))&&mode.equals(ended.getString("mode"))&&ended.getBoolean("nativeDestroyObserved")&&ended.getBoolean("outerWorkerJoined")&&ended.getBoolean("resultPublished");
                generation=2;JSONArray old=result.getJSONArray("sourceOwnership");oldWake=old.getLong(0);oldActivity=old.getLong(1);oldCapture=old.getLong(2);
            }else if(restart!=null||processRestart()&&state!=null){valid=false;}
            else if(recreation()&&state!=null){
                generation=state.getInt("sourceProbeGeneration",0)+1;
                valid=generation==2&&id.equals(state.getString("sourceProbeId"))
                    &&new File(getFilesDir(),id+"-g1-result.json").isFile()&&new File(getFilesDir(),id+"-g1-destroyed.json").isFile();
                oldWake=state.getLong("oldWake");oldActivity=state.getLong("oldActivity");oldCapture=state.getLong("oldCapture");
            }
            if(valid){cameraActivity=CameraCapture.activityCreated();
                if(recreation()){
                    valid=cameraActivity.generation==(processRestart()?1:generation)&&!new File(getFilesDir(),prefix()+"-created.json").exists();
                    if(valid)write(prefix()+"-created.json",stamp().put("savedInstanceState",state!=null).put("explicitProcessResume",processRestart()&&generation==2).toString());
                }
            }
        }catch(Exception error){valid=false;android.util.Log.e("SourceProbe","Recreation identity failed",error);}
        event("create-native-call");super.onCreate(state);if(!valid)finish();
    }
    public String[] localTakeSourceProbeArgs(){return valid?new String[]{id,mode}:new String[0];}
    public void localTakeSyntheticStart(long nanos){if(!valid||nanos<=0)throw new IllegalStateException("Synthetic start");if(capture!=null)capture.setStart(nanos);startNs=nanos;}
    public long localTakeCameraActivityGeneration(){return cameraActivity==null?0:cameraActivity.generation;}
    public int localTakeSourceProbeGeneration(){return valid?generation:0;}
    public boolean localTakeSourceProbeReady(){return valid&&resumed&&CameraCapture.activityAllowed(cameraActivity);}
    private static native void localTakeCameraChanged(long wake,long activity,long capture);
    static void changed(long wake,long activity,long capture){localTakeCameraChanged(wake,activity,capture);}
    public synchronized CameraCapture localTakeOpenCamera(String id,int width,int height,int fps,long wake)throws Exception{
        sourceOpenArguments=new long[]{wake,width,height,fps};
        event("source-open-call");
        if(!valid||!"synthetic".equals(id)||capture!=null)return null;
        String inputMode=activeAbort()&&generation==1?"active-abort":("recreate-combined".equals(mode)||"recreate-combined-live-error".equals(mode)||"recreate-combined-live-encode-error".equals(mode)||"recreate-original-control".equals(mode)||mode.startsWith("recreate-controller-"))?"combined":recreation()?(mode.endsWith("live")?"live":"record"):mode;
        if("recreate-source-open-fault".equals(mode)&&generation==2){
            if(intentionalFault!=0||wake<=0||width!=1280||height!=720||fps!=10||!localTakeSourceProbeReady()||opened.size()!=1)throw new IllegalStateException("Source open fault checkpoint");
            intentionalFault=2;event("source-open-intentional-fault");
            write(prefix()+"-source-open-fault.json",stamp().put("ownerThread",Thread.currentThread().getId()).put("wake",wake)
                .put("width",width).put("height",height).put("fps",fps).put("resumed",resumed).put("allowed",CameraCapture.activityAllowed(cameraActivity))
                .put("javaCaptureCreated",false).put("remainingCodecs",opened.size()).toString());
            throw new IllegalStateException("Intentional fixture source open failure before Java capture");
        }
        try{capture=new CameraCapture(inputMode,width,height,fps,wake,startNs,cameraActivity);event("source-open-returned");return capture;}
        catch(RuntimeException|Error error){event("source-open-threw:"+error.getClass().getSimpleName());throw error;}
    }
    public long[] localTakeSourceProbeTokens(){if(!valid||capture==null)throw new IllegalStateException("Source token identity");return new long[]{oldWake,oldActivity,oldCapture,capture.wakeToken(),capture.activityGeneration(),capture.generation()};}
    public void localTakeSyntheticFail(){if(!valid||!"live-source-error".equals(mode)||capture==null)throw new IllegalStateException("Synthetic failure identity");capture.probeFailure();}
    public void localTakeSourceProbeInject(boolean current){
        if(!valid||generation!=2||capture==null||oldWake<=0||oldActivity<=0||oldCapture<=0)throw new IllegalStateException("Retired source identity");
        if(current)changed(capture.wakeToken(),capture.activityGeneration(),capture.generation());
        else{
            changed(oldWake,oldActivity,oldCapture);
            changed(capture.wakeToken(),oldActivity,capture.generation());
            changed(capture.wakeToken(),capture.activityGeneration(),oldCapture);
            changed(oldWake,capture.activityGeneration(),capture.generation());
        }
    }
    public synchronized void localTakeSourceRecreate(String checkpoint)throws Exception{
        if(!valid||!recreation()||generation!=1||recreateRequested||capture==null)throw new IllegalStateException("Source recreation checkpoint");
        recreateRequested=true;write(prefix()+"-requested.json",stamp().put("checkpoint",checkpoint).put("captureStats",new JSONArray(capture.stats())).put("ownership",new JSONArray(capture.ownershipStats())).toString());
        runOnUiThread(()->{try{if(recreateCalled)throw new IllegalStateException("Duplicate source recreation");recreateCalled=true;
            write(prefix()+"-recreate-called.json",stamp().put("actualActivityRecreate",!processRestart()).put("actualActivityFinish",processRestart()).toString());
            if(processRestart())finish();else recreate();
        }catch(Exception error){android.util.Log.e("SourceProbe","Actual source recreation failed",error);finish();}});
    }
    public synchronized void localTakeActiveAbortCheckpoint(String json)throws Exception{
        if(!valid||!activeAbort()||generation!=1||completed||recreateRequested||!resumed||capture==null||!CameraCapture.activityAllowed(cameraActivity)
            ||openCount!=2||closeCount!=1||opened.size()!=1||traceEnded||!capture.activeAbortPollHeld())throw new IllegalStateException("Active abort checkpoint state");
        long[] stats=capture.stats(),ownership=capture.ownershipStats();
        if(stats.length!=6||stats[0]!=1||stats[1]!=32||stats[2]!=32||stats[3]!=0||stats[4]!=0||stats[5]!=32
            ||ownership[3]!=1||ownership[4]!=1||ownership[6]!=0)throw new IllegalStateException("Active abort source not running");
        JSONObject result=new JSONObject(json);if(!result.getBoolean("activeProcessAbort"))throw new IllegalStateException("Active abort receipt identity");
        JSONObject stamp=stamp();for(java.util.Iterator<String> keys=stamp.keys();keys.hasNext();){String key=keys.next();result.put(key,stamp.get(key));}
        result.put("captureStats",new JSONArray(stats)).put("sourceOwnership",new JSONArray(ownership)).put("resumed",resumed)
            .put("syntheticPollHeld",capture.activeAbortPollHeld()).put("pollHoldDeadlineNs",capture.activeAbortPollDeadlineNs())
            .put("completed",false).put("recreateRequested",false).put("codecOpens",openCount).put("codecCloses",closeCount)
            .put("remainingCodecs",opened.size()).put("closedCodecReceipts",new JSONArray(codecReceipts.toString()));
        write(prefix()+"-active-checkpoint.json",traces(result).toString());
    }
    public synchronized void localTakeRawAbortCheckpoint(String json)throws Exception{
        if(!valid||!rawAbort()||generation!=1||completed||recreateRequested||!resumed||capture!=null||sourceOpenArguments.length!=0
            ||openCount!=2||closeCount!=1||opened.size()!=1||traceEnded)throw new IllegalStateException("Direct input checkpoint state");
        JSONObject result=new JSONObject(json);
        if(!result.getBoolean("activeProcessAbort")||!result.getBoolean("directSyntheticNv12")||result.getBoolean("cameraSourceExercised")
            ||result.getBoolean("androidCameraClockExercised")||!"recording".equals(result.getJSONObject("recorderSnapshot").getString("phase")))throw new IllegalStateException("Direct input checkpoint identity");
        JSONObject stamp=stamp();for(java.util.Iterator<String> keys=stamp.keys();keys.hasNext();){String key=keys.next();result.put(key,stamp.get(key));}
        result.put("abortWindowDeadlineNs",android.os.SystemClock.elapsedRealtimeNanos()+45000000000L).put("resumed",resumed)
            .put("completed",false).put("recreateRequested",false).put("captureStats",new JSONArray()).put("sourceOwnership",new JSONArray())
            .put("codecOpens",openCount).put("codecCloses",closeCount).put("remainingCodecs",opened.size()).put("closedCodecReceipts",new JSONArray(codecReceipts.toString()));
        write(prefix()+"-active-checkpoint.json",traces(result).toString());
    }
    public synchronized void localTakeSourceRecreateComplete(String json)throws Exception{
        if(!valid||!recreation()||completed)throw new IllegalStateException("Source completion identity");
        JSONObject result=new JSONObject(json).put("pid",android.os.Process.myPid()).put("activityGeneration",localTakeCameraActivityGeneration())
            .put("captureStats",new JSONArray(capture==null?new long[0]:capture.stats())).put("sourceOwnership",new JSONArray(capture==null?new long[0]:capture.ownershipStats()));
        codecSummary(result);
        traces(result);
        write(prefix()+"-result.json",result.toString());completed=true;
        if(generation==2||!recreateRequested)runOnUiThread(this::finish);
    }
    public synchronized VideoEncoder localTakeOpenVideoEncoder(int w,int h,int fps,int bitrate,String name)throws Exception{
        if(!valid)throw new IllegalStateException("Probe identity");originalOpenAttempts++;
        if("recreate-original-prepare-fault".equals(mode)&&generation==2&&originalOpenAttempts==2){
            if(intentionalFault!=0||openCount!=1||closeCount!=1||!opened.isEmpty()||w!=1280||h!=720||fps!=10||bitrate!=2000000||!localTakeSourceProbeReady())throw new IllegalStateException("Original prepare fault checkpoint");
            intentionalFault=1;event("original-open-intentional-fault");
            write(prefix()+"-original-open-fault.json",stamp().put("attempt",originalOpenAttempts).put("ownerThread",Thread.currentThread().getId())
                .put("width",w).put("height",h).put("fps",fps).put("bitrate",bitrate).put("codecAllocated",false)
                .put("resumed",resumed).put("allowed",CameraCapture.activityAllowed(cameraActivity)).put("remainingCodecs",opened.size()).toString());
            throw new IllegalStateException("Intentional fixture original encoder reopen failure");
        }
        try{return track(VideoEncoder.open(w,h,fps,bitrate,name));}
        catch(Exception|Error error){event("original-open-threw:"+error.getClass().getSimpleName());throw error;}
    }
    public synchronized VideoEncoder localTakeOpenLiveVideoEncoder(int w,int h,int fps,int bitrate,String name)throws Exception{
        if(!valid)throw new IllegalStateException("Probe identity");liveOpenAttempts++;
        if("recreate-combined-live-error".equals(mode)&&generation==1&&liveOpenAttempts==3){
            if(liveOpenFault||capture==null||capture.stats()[2]<21||w!=640||h!=360||fps!=15||bitrate!=750000)throw new IllegalStateException("Live open fault checkpoint");
            liveOpenFault=true;
            write(prefix()+"-live-open-fault.json",stamp().put("attempt",liveOpenAttempts).put("ownerThread",Thread.currentThread().getId())
                .put("width",w).put("height",h).put("fps",fps).put("bitrate",bitrate).put("codecAllocated",false)
                .put("captureStats",new JSONArray(capture.stats())).put("sourceOwnership",new JSONArray(capture.ownershipStats())).put("remainingCodecs",opened.size()).toString());
            throw new IllegalStateException("Intentional fixture live encoder open failure");
        }
        return track(VideoEncoder.openLive(w,h,fps,bitrate,name));
    }
    private synchronized VideoEncoder track(VideoEncoder codec)throws Exception{
        if(codec==null)return null;
        if(openCount>=8||opened.containsKey(codec)){codec.close();throw new IllegalStateException("Source codec receipt budget");}
        opened.put(codec,++openCount);event("codec-open:"+openCount);return codec;
    }
    private boolean capacityDiagnostic(){return "recreate-controller-capacity-diagnostic".equals(mode)||"recreate-controller-capacity-consumer".equals(mode);}
    public boolean localTakeOriginalOutputProbe(){return valid&&capacityDiagnostic();}
    private void capacityHold(VideoEncoder codec,VideoEncoder.Output output)throws Exception{
        if(!capacityDiagnostic())return;
        boolean wait=false;
        synchronized(this){
            Integer ordinal=opened.get(codec);
            if(!valid||ordinal==null||codec.closed())throw new IllegalStateException("Capacity codec identity");
            if(!capacityHeld&&ordinal==2&&output.kind==2&&(output.flags&6)==0&&output.size>0&&capture.stats()[2]>=4){
                if(codec.outputs()-codec.releases()!=1)throw new IllegalStateException("Capacity output lease");
                capacityHeld=true;capacityCodec=codec;capacityOutputs=codec.outputs();capacityReleases=codec.releases();wait=true;
                write(prefix()+"-capacity-held.json",stamp().put("ordinal",ordinal).put("ownerThread",Thread.currentThread().getId())
                    .put("inputs",codec.inputs()).put("outputs",capacityOutputs).put("releases",capacityReleases).put("closed",codec.closed())
                    .put("size",output.size).put("flags",output.flags).put("kind",output.kind).put("captureStats",new JSONArray(capture.stats())).toString());
            }
        }
        // Never hold the Activity monitor while the real original owner waits.
        if(wait&&!capacityGate.await(15,java.util.concurrent.TimeUnit.SECONDS))throw new IllegalStateException("Capacity gate deadline");
    }
    public synchronized void localTakeCapacityRelease()throws Exception{
        if(!capacityDiagnostic())throw new IllegalStateException("Capacity release mode");
        if(capacityHeld&&!capacityReleaseRequested){capacityReleaseRequested=true;
            write(prefix()+"-capacity-release-request.json",stamp().put("captureStats",new JSONArray(capture.stats())).toString());capacityGate.countDown();}
    }
    public void localTakeEncoderProbeOutput(VideoEncoder codec,VideoEncoder.Output output)throws Exception{
        capacityHold(codec,output);existingOutputProbe(codec,output);
    }
    private synchronized void existingOutputProbe(VideoEncoder codec,VideoEncoder.Output output)throws Exception{
        Integer ordinal=opened.get(codec);
        if(!valid||ordinal==null||codec.closed()||output.kind!=2)throw new IllegalStateException("Source output lease identity");
        if(!"recreate-combined-live-encode-error".equals(mode)||generation!=1||liveOutputFault||ordinal!=6)return;
        long[] stats=capture.stats();
        if(stats[2]<27||(output.flags&6)!=0||output.size<=0||codec.inputs()<3||codec.releases()<1)return;
        if(stats[2]>=30||liveOpenAttempts!=4||codec.outputs()-codec.releases()!=1||opened.size()!=2)throw new IllegalStateException("Live output fault checkpoint");
        liveOutputFault=true;faultOutputCount=codec.outputs();faultReleaseCount=codec.releases();
        write(prefix()+"-live-output-fault.json",stamp().put("ordinal",ordinal).put("ownerThread",Thread.currentThread().getId())
            .put("liveOpenAttempts",liveOpenAttempts).put("inputs",codec.inputs()).put("outputs",faultOutputCount).put("releases",faultReleaseCount)
            .put("kind",output.kind).put("flags",output.flags).put("size",output.size).put("ptsUs",output.ptsUs).put("closed",codec.closed())
            .put("captureStats",new JSONArray(stats)).put("sourceOwnership",new JSONArray(capture.ownershipStats())).put("remainingCodecs",opened.size()).toString());
        throw new IllegalStateException("Intentional fixture live output failure with leased buffer");
    }
    public synchronized void localTakeEncoderProbeReleased(VideoEncoder codec)throws Exception{
        Integer ordinal=opened.get(codec);
        if(!valid||ordinal==null)throw new IllegalStateException("Source released output identity");
        if(codec==capacityCodec&&capacityReleaseRequested&&!capacityOutputReleased){
            if(codec.closed()||codec.outputs()!=capacityOutputs||codec.releases()!=capacityReleases+1)throw new IllegalStateException("Capacity output release checkpoint");
            capacityOutputReleased=true;write(prefix()+"-capacity-output-released.json",stamp().put("ownerThread",Thread.currentThread().getId())
                .put("ordinal",ordinal).put("inputs",codec.inputs()).put("outputs",codec.outputs()).put("releases",codec.releases()).put("closed",codec.closed()).toString());
        }
        if(!liveOutputFault||liveOutputReleased||ordinal!=6)return;
        if(codec.closed()||codec.outputs()!=faultOutputCount||codec.releases()!=faultReleaseCount+1||codec.outputs()!=codec.releases())throw new IllegalStateException("Live output release before close");
        liveOutputReleased=true;
        write(prefix()+"-live-output-released.json",stamp().put("ordinal",ordinal).put("ownerThread",Thread.currentThread().getId())
            .put("inputs",codec.inputs()).put("outputs",codec.outputs()).put("releases",codec.releases()).put("closed",codec.closed()).put("remainingCodecs",opened.size()).toString());
    }
    public synchronized void localTakeEncoderProbeClosed(VideoEncoder codec)throws Exception{
        Integer ordinal=opened.remove(codec);
        if(!valid||ordinal==null||!codec.closed()||codec.outputs()!=codec.releases())throw new IllegalStateException("Source codec close identity/leases");
        if(liveOutputFault&&ordinal==6&&(!liveOutputReleased||codec.outputs()!=faultOutputCount||codec.releases()!=faultReleaseCount+1))throw new IllegalStateException("Failed codec output lease retirement");
        codecReceipts.put(new JSONObject().put("ordinal",ordinal).put("generation",generation).put("ownerThread",Thread.currentThread().getId())
            .put("codec",codec.codecName()).put("inputs",codec.inputs()).put("outputs",codec.outputs()).put("releases",codec.releases()).put("closed",true));closeCount++;event("codec-close:"+ordinal);
    }
    private synchronized void codecSummary(JSONObject result)throws Exception{
        boolean joined=opened.isEmpty()&&(openCount>0||rawAbort()||"live-source-error".equals(mode))&&openCount==closeCount;
        result.put("codecOpens",openCount).put("codecCloses",closeCount).put("remainingCodecs",opened.size()).put("codecOwnershipConfirmed",joined).put("codecReceipts",codecReceipts)
            .put("liveOpenAttempts",liveOpenAttempts).put("liveOpenFault",liveOpenFault).put("liveOutputFault",liveOutputFault).put("liveOutputReleased",liveOutputReleased);
        if(rawAbort())result.put("codecNeverAllocated",openCount==0);
        if(!joined)result.put("phase","failed").put("codecOwnershipError",true);
    }
    public long[] localTakeSyntheticStats(){return capture==null?new long[0]:capture.stats();}
    public boolean localTakeColorContracts(){
        if(!valid||!NativeCameraCopy.available())return false;
        java.nio.ByteBuffer y=java.nio.ByteBuffer.allocateDirect(256),u=java.nio.ByteBuffer.allocateDirect(64),v=java.nio.ByteBuffer.allocateDirect(64),owned=java.nio.ByteBuffer.allocateDirect(384);
        for(int i=0;i<256;i++)y.put(i,(byte)61);for(int i=0;i<64;i++){u.put(i,(byte)96);v.put(i,(byte)160);}
        if(!NativeCameraCopy.copy(16,16,new CameraFrame.Plane(y,16,1),new CameraFrame.Plane(u,8,1),new CameraFrame.Plane(v,8,1),owned))return false;
        for(int i=0;i<384;i++)if((owned.get(i)&255)!=(i<256?61:((i&1)==0?96:160)))return false;
        java.nio.ByteBuffer table=java.nio.ByteBuffer.allocateDirect(4097*4).order(java.nio.ByteOrder.nativeOrder());
        for(int i=0;i<4097;i++)table.putInt(i*4,i*16);
        for(int i=0;i<384;i++)owned.put(i,(byte)61);
        if(NativeCameraCopy.cameraJfif(16,16,owned.asReadOnlyBuffer(),table))return false;
        java.nio.ByteBuffer shorted=owned.duplicate();shorted.limit(383);
        if(NativeCameraCopy.cameraJfif(16,16,shorted,table))return false;
        java.nio.ByteBuffer alias=table.duplicate();alias.limit(384);
        if(NativeCameraCopy.cameraJfif(16,16,alias,table))return false;
        java.nio.ByteBuffer unaligned=java.nio.ByteBuffer.allocateDirect(16389);unaligned.position(1);
        if(NativeCameraCopy.cameraJfif(16,16,owned,unaligned))return false;
        if(NativeCameraCopy.cameraJfif(16,16,java.nio.ByteBuffer.allocate(384),table))return false;
        table.putInt(4096*4,65535);
        if(NativeCameraCopy.cameraJfif(16,16,owned,table))return false;
        table.putInt(4096*4,65536);
        for(int i=0;i<384;i++)if(owned.get(i)!=(byte)61)return false;
        for(int i=0;i<4097;i++)if(table.getInt(i*4)!=i*16)return false;
        // Read-only native-word LUT is valid; writable image is owned by caller.
        return NativeCameraCopy.cameraJfif(16,16,owned,table.asReadOnlyBuffer());
    }
    public int localTakeStoredCheck(String path)throws Exception{
        if(!valid||!new File(path).getCanonicalPath().startsWith(new File(getFilesDir(),"synthetic-archives").getCanonicalPath()+File.separator))throw new IllegalStateException("Synthetic archive");
        boolean all="jfif".equals(mode)||"jfif-rotate-270".equals(mode);
        boolean[] converted={all,mode.startsWith("jfif"),all,mode.startsWith("jfif")};
        int rotation="rotate-90".equals(mode)?90:"rotate-180".equals(mode)?180:("rotate-270".equals(mode)||"jfif-rotate-270".equals(mode))?270:0;
        try{return DecoderCheck.stored(path,new long[]{0,100000,200000,300000},converted,rotation);}catch(Exception|Error error){android.util.Log.e("SourceProbe","Synthetic stored decode failed",error);throw error;}
    }
    public int localTakeStoredPrefixCheck(String path,int count)throws Exception{
        if(!valid||!recreation()||count<1||count>4||!new File(path).getCanonicalPath().startsWith(new File(getFilesDir(),"synthetic-archives").getCanonicalPath()+File.separator))throw new IllegalStateException("Source prefix archive");
        long[] pts=new long[count];for(int i=0;i<count;i++)pts[i]=i*100000L;
        try{return DecoderCheck.stored(path,pts,new boolean[count]);}catch(Exception|Error error){android.util.Log.e("SourceProbe","Synthetic prefix decode failed",error);throw error;}
    }
    public int localTakeStoredCycleCheck(String path,int first,int count)throws Exception{
        if(!valid||(!"recreate-combined".equals(mode)&&!"recreate-combined-live-error".equals(mode)&&!"recreate-combined-live-encode-error".equals(mode)&&!"recreate-original-control".equals(mode)&&!mode.startsWith("recreate-controller-"))||!new File(path).getCanonicalPath().startsWith(new File(getFilesDir(),"synthetic-archives").getCanonicalPath()+File.separator))throw new IllegalStateException("Source cycle archive");
        try{return DecoderCheck.storedCycles(path,first,count);}catch(Exception|Error error){android.util.Log.e("SourceProbe","Synthetic cycle decode failed",error);throw error;}
    }
    public void localTakeSourceProbeComplete(String json)throws Exception{JSONObject result=new JSONObject(json).put("pid",android.os.Process.myPid())
        .put("captureStats",new JSONArray(capture==null?new long[0]:capture.stats())).put("sourceOwnership",new JSONArray(capture==null?new long[0]:capture.ownershipStats()));
        codecSummary(result);write(id+".json",result.toString());runOnUiThread(this::finish);}
    @Override public void onResume(){super.onResume();if(valid){CameraCapture.activityResumed(cameraActivity);resumed=true;event("resume-granted");}}
    @Override public void onSaveInstanceState(Bundle state){
        if(valid&&recreation()){
            event("save-state");
            state.putString("sourceProbeId",id);state.putInt("sourceProbeGeneration",generation);
            if(capture!=null){state.putLong("oldWake",capture.wakeToken());state.putLong("oldActivity",capture.activityGeneration());state.putLong("oldCapture",capture.generation());}
        }super.onSaveInstanceState(state);
    }
    @Override public void onPause(){
        resumed=false;if(valid){CameraCapture.activityPaused(cameraActivity,false);
            event("pause-revoked");
            if(recreation())try{write(prefix()+"-paused.json",stamp().put("recreateCalled",recreateCalled).toString());}catch(Exception error){android.util.Log.e("SourceProbe","Pause receipt failed",error);}
        }super.onPause();event("pause-native-returned");
    }
    @Override public void onDestroy(){
        if(valid)CameraCapture.activityPaused(cameraActivity,true);event("destroy-revoked");super.onDestroy();event("destroy-native-returned");
        if(valid)try{
            if(recreation())write(prefix()+"-destroyed.json",traces(stamp().put("nativeActivityDestroyed",true).put("changingConfigurations",isChangingConfigurations()).put("completed",completed)
                .put("captureStats",new JSONArray(capture==null?new long[0]:capture.stats())).put("sourceOwnership",new JSONArray(capture==null?new long[0]:capture.ownershipStats()))).toString());
            else write(id+"-destroyed.json","{\"nativeActivityDestroyed\":true,\"pid\":"+android.os.Process.myPid()+"}");
        }catch(Exception error){android.util.Log.e("SourceProbe","Destroy receipt failed",error);}
    }
    private JSONObject stamp()throws Exception{return new JSONObject().put("id",id).put("mode",mode).put("generation",generation).put("cameraActivity",localTakeCameraActivityGeneration()).put("pid",android.os.Process.myPid()).put("elapsedNanos",android.os.SystemClock.elapsedRealtimeNanos());}
    private void write(String name,String json)throws Exception{
        if(!valid||json.length()>16384||new File(getFilesDir(),name).exists())throw new IllegalStateException("Probe output budget/identity");
        AtomicFile file=new AtomicFile(new File(getFilesDir(),name));FileOutputStream out=null;
        try{out=file.startWrite();out.write(json.getBytes(StandardCharsets.UTF_8));out.getFD().sync();file.finishWrite(out);}catch(Exception error){if(out!=null)file.failWrite(out);throw error;}
    }
}
