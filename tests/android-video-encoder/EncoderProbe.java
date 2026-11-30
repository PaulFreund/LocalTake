package org.localtake.studio;
import android.app.NativeActivity;
import android.os.Build;
import android.os.Bundle;
import android.util.AtomicFile;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.IdentityHashMap;
import org.json.JSONArray;
import org.json.JSONObject;
/** Permission-free fixture restricted to the explicitly owned software AVD. */
public final class EncoderProbe extends NativeActivity {
    private boolean valid;
    private String id,mode;
    private int generation=1;
    private boolean recreateRequested,recreateCalled,completed;
    private final IdentityHashMap<VideoEncoder,Integer> opened=new IdentityHashMap<>();
    private final JSONArray codecReceipts=new JSONArray();
    private int openCount,closeCount;
    private boolean recreation(){return mode!=null&&mode.startsWith("recreate-");}
    private String prefix(){return id+"-g"+generation;}
    @Override public void onCreate(Bundle state){
        id=getIntent().getStringExtra("id");mode=getIntent().getStringExtra("mode");
        valid=id!=null&&id.matches("[0-9a-f-]{36}")
            &&("normal".equals(mode)||"sink-error".equals(mode)||"sink-panic".equals(mode)||"invalid-time".equals(mode)||"jni-exception".equals(mode)||"worker-save".equals(mode)||"worker-interrupt".equals(mode)||"worker-live".equals(mode)||"recreate-prepared".equals(mode)||"recreate-running".equals(mode)||"recreate-stopped".equals(mode))
            &&"ranchu".equals(Build.HARDWARE)&&Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")
            &&!new File(getFilesDir(),id+".json").exists();
        if(valid&&recreation())try{
            if(state!=null){
                generation=state.getInt("encoderProbeGeneration",0)+1;
                valid=id.equals(state.getString("encoderProbeId"))&&generation==2
                    &&new File(getFilesDir(),id+"-g1-result.json").isFile()
                    &&new File(getFilesDir(),id+"-g1-destroyed.json").isFile();
            }
            if(valid){
                valid=!new File(getFilesDir(),prefix()+"-created.json").exists();
                if(valid)write(prefix()+"-created.json",stamp().put("savedInstanceState",state!=null).toString());
            }
        }catch(Exception error){valid=false;android.util.Log.e("EncoderProbe","Recreation identity failed",error);}
        super.onCreate(state);if(!valid)finish();
    }
    public String[] localTakeEncoderProbeArgs(){return valid?new String[]{id,mode}:new String[0];}
    public VideoEncoder localTakeOpenVideoEncoder(int width,int height,int fps,int bitrate,String exactName) throws Exception{
        if(!valid)throw new IllegalStateException("Probe identity");try{return track(VideoEncoder.open(width,height,fps,bitrate,exactName));}catch(Exception|Error error){android.util.Log.e("EncoderProbe","Synthetic encoder open failed",error);throw error;}
    }
    public VideoEncoder localTakeOpenLiveVideoEncoder(int width,int height,int fps,int bitrate,String exactName) throws Exception{
        if(!valid)throw new IllegalStateException("Probe identity");return track(VideoEncoder.openLive(width,height,fps,bitrate,exactName));
    }
    private synchronized VideoEncoder track(VideoEncoder codec)throws Exception{
        if(codec==null)return null;
        if(openCount>=8||opened.containsKey(codec)){codec.close();throw new IllegalStateException("Codec receipt budget");}
        opened.put(codec,++openCount);return codec;
    }
    public synchronized void localTakeEncoderProbeClosed(VideoEncoder codec)throws Exception{
        Integer ordinal=opened.remove(codec);
        if(!valid||ordinal==null||!codec.closed()||codec.outputs()!=codec.releases())throw new IllegalStateException("Codec close identity/leases");
        codecReceipts.put(new JSONObject().put("ordinal",ordinal).put("generation",generation)
            .put("ownerThread",Thread.currentThread().getId()).put("codec",codec.codecName())
            .put("inputs",codec.inputs()).put("outputs",codec.outputs()).put("releases",codec.releases()).put("closed",true));
        closeCount++;
    }
    public int localTakeEncoderProbeGeneration(){return valid?generation:0;}
    public synchronized void localTakeRecreate(String checkpoint)throws Exception{
        if(!valid||!recreation()||generation!=1||recreateRequested||openCount!=2||closeCount<1||closeCount>2)throw new IllegalStateException("Recreate checkpoint");
        recreateRequested=true;
        write(prefix()+"-requested.json",stamp().put("checkpoint",checkpoint).put("opens",openCount).put("closes",closeCount).toString());
        runOnUiThread(()->{
            try{
                synchronized(this){if(recreateCalled)throw new IllegalStateException("Duplicate recreation");recreateCalled=true;}
                write(prefix()+"-recreate-called.json",stamp().put("actualActivityRecreate",true).toString());
                recreate();
            }catch(Exception error){android.util.Log.e("EncoderProbe","Actual recreation failed",error);finish();}
        });
    }
    public synchronized void localTakeRecreateComplete(String json)throws Exception{
        if(!valid||!recreation()||completed)throw new IllegalStateException("Recreate completion identity");
        boolean ownership=opened.isEmpty()&&openCount==2&&closeCount==2;
        JSONObject result=new JSONObject(json).put("pid",android.os.Process.myPid()).put("activityGeneration",generation)
            .put("codecOpens",openCount).put("codecCloses",closeCount).put("remainingCodecs",opened.size()).put("codecOwnershipConfirmed",ownership).put("codecReceipts",codecReceipts);
        if(!ownership)result.put("phase","failed").put("codecOwnershipError",true);
        write(prefix()+"-result.json",result.toString());completed=true;
        if(generation==2||!recreateRequested)runOnUiThread(this::finish);
    }
    public int localTakeDecodeCheck(byte[] description,byte[][] packets,long[] pts) throws Exception{
        if(!valid)throw new IllegalStateException("Probe identity");try{return DecoderCheck.run(description,packets,pts);}catch(Exception|Error error){android.util.Log.e("EncoderProbe","Synthetic decode failed",error);throw error;}
    }
    public int localTakeStoredCheck(String path) throws Exception{
        if(!valid||!new File(path).getCanonicalPath().startsWith(new File(getFilesDir(),"worker-archives").getCanonicalPath()+File.separator))throw new IllegalStateException("Probe archive identity");
        try{return DecoderCheck.stored(path);}catch(Exception|Error error){android.util.Log.e("EncoderProbe","Stored synthetic decode failed",error);throw error;}
    }
    public void localTakeEncoderProbeComplete(String json,String codec) throws Exception {
        write(id+".json",new org.json.JSONObject(json).put("codec",codec).put("pid",android.os.Process.myPid()).toString());runOnUiThread(this::finish);
    }
    @Override public void onSaveInstanceState(Bundle state){if(valid&&recreation()){state.putString("encoderProbeId",id);state.putInt("encoderProbeGeneration",generation);}super.onSaveInstanceState(state);}
    @Override public void onPause(){if(valid&&recreation())try{write(prefix()+"-paused.json",stamp().put("recreateCalled",recreateCalled).toString());}catch(Exception error){android.util.Log.e("EncoderProbe","Pause receipt failed",error);}super.onPause();}
    @Override public void onDestroy(){
        super.onDestroy();
        if(valid)try{
            if(recreation())write(prefix()+"-destroyed.json",stamp().put("nativeActivityDestroyed",true).put("changingConfigurations",isChangingConfigurations())
                .put("completed",completed).put("codecOpens",openCount).put("codecCloses",closeCount).put("remainingCodecs",opened.size()).toString());
            else write(id+"-destroyed.json","{\"nativeActivityDestroyed\":true,\"pid\":"+android.os.Process.myPid()+"}");
        }catch(Exception error){android.util.Log.e("EncoderProbe","Destroy receipt failed",error);}
    }
    private JSONObject stamp()throws Exception{return new JSONObject().put("id",id).put("mode",mode).put("generation",generation).put("pid",android.os.Process.myPid()).put("elapsedNanos",android.os.SystemClock.elapsedRealtimeNanos());}
    private void write(String name,String text)throws Exception{
        if(!valid||text.length()>8192||new File(getFilesDir(),name).exists())throw new IllegalStateException("Probe output budget/identity");
        AtomicFile file=new AtomicFile(new File(getFilesDir(),name));FileOutputStream stream=null;
        try{stream=file.startWrite();stream.write(text.getBytes(StandardCharsets.UTF_8));stream.getFD().sync();file.finishWrite(stream);}
        catch(Exception error){if(stream!=null)file.failWrite(stream);throw error;}
    }
}
