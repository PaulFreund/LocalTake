package org.localtake.studio;

import android.app.Activity;
import android.os.Bundle;
import android.os.Build;
import android.os.Debug;
import android.os.Looper;
import android.util.AtomicFile;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;

/** Software-only synthetic C/JNI ABI control. No device, Rust or media source. */
public final class Camera2SourceProbe extends Activity {
    private String id,mode,abi;private boolean valid;private volatile boolean resumed,top,done;
    private Thread worker;private final Object gate=new Object();
    private static native long[] nativeColorProbe(int width,int height,ByteBuffer bytes,ByteBuffer table,boolean reference);
    private static native long[] nativeClockProbe(boolean reverse);
    @Override public void onCreate(Bundle state){
        super.onCreate(state);id=getIntent().getStringExtra("id");mode=getIntent().getStringExtra("mode");abi=getIntent().getStringExtra("abi");
        valid=id!=null&&id.matches("[0-9a-f-]{36}")&&("clock-forward".equals(mode)||"clock-reverse".equals(mode)||"kernel-forward".equals(mode)||"kernel-reverse".equals(mode))
            &&("arm64-v8a".equals(abi)||"x86_64".equals(abi))&&"emulated".equals(getIntent().getStringExtra("softwareOnly"))
            &&"ranchu".equals(Build.HARDWARE)&&Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")
            &&getApplicationInfo().nativeLibraryDir.endsWith("arm64-v8a".equals(abi)?"/arm64":"/x86_64")
            &&!new File(getFilesDir(),id+".json").exists();
        if(!valid){finish();return;}worker=new Thread(this::runProbe,"localtake-abi-control");worker.start();
    }
    @Override public void onResume(){super.onResume();resumed=true;synchronized(gate){gate.notifyAll();}}
    @Override public void onPause(){resumed=false;super.onPause();}
    @Override public void onTopResumedActivityChanged(boolean value){super.onTopResumedActivityChanged(value);top=value;synchronized(gate){gate.notifyAll();}}
    private void guard(){if(!valid||!resumed||Build.VERSION.SDK_INT>=29&&!top||Looper.myLooper()==Looper.getMainLooper())throw new IllegalStateException("Software/foreground/worker guard");}
    private static JSONArray arr(long[] a){JSONArray out=new JSONArray();for(long v:a)out.put(v);return out;}
    private static long[] end(long wall,long cpu){long ce=Debug.threadCpuTimeNanos(),we=System.nanoTime();return new long[]{wall,cpu,ce,we,we>=wall?we-wall:-1,ce>=cpu?ce-cpu:-1};}
    private static boolean span(long[] a){return a[0]>=0&&a[1]>=0&&a[2]>=a[1]&&a[3]>=a[0]&&a[4]>=0&&a[5]>=0&&a[5]<=a[4];}
    private static boolean exact(ByteBuffer b,byte[] expected){if(b.capacity()!=expected.length)return false;for(int i=0;i<expected.length;i++)if(b.get(i)!=expected[i])return false;return true;}
    private static void reset(ByteBuffer b,byte[] values){b.clear();b.put(values);b.rewind();}
    private byte[] asset(String name,int size)throws Exception{try(InputStream in=getAssets().open(name);ByteArrayOutputStream out=new ByteArrayOutputStream()){byte[] b=new byte[8192];int n;while((n=in.read(b))!=-1){if(out.size()+n>size)throw new IllegalStateException("Asset bound");out.write(b,0,n);}byte[] v=out.toByteArray();if(v.length!=size)throw new IllegalStateException("Asset length");return v;}}
    private JSONObject kernels()throws Exception{
        final int w=1280,h=720,n=w*h*3/2;boolean reverse="kernel-reverse".equals(mode);int pixel=reverse?2:1;
        byte[] raw=asset("raw.bin",n),expected=asset("expected-color.bin",n),rotated=asset("expected-rotate.bin",n);
        ByteBuffer table=ByteBuffer.allocateDirect(16388).order(ByteOrder.nativeOrder());reset(table,asset("table.bin",16388));
        ByteBuffer y=ByteBuffer.allocateDirect(w*h),u=ByteBuffer.allocateDirect(w/2*h/2*pixel),v=ByteBuffer.allocateDirect(w/2*h/2*pixel);
        for(int i=0;i<w*h;i++)y.put(i,raw[i]);for(int i=0;i<w*h/4;i++){u.put(i*pixel,raw[w*h+2*i]);v.put(i*pixel,raw[w*h+2*i+1]);}
        CameraFrame.Plane yp=new CameraFrame.Plane(y,w,1),up=new CameraFrame.Plane(u,w/2*pixel,pixel),vp=new CameraFrame.Plane(v,w/2*pixel,pixel);
        ByteBuffer packed=ByteBuffer.allocateDirect(n),ordinary=ByteBuffer.allocateDirect(n),measured=ByteBuffer.allocateDirect(n),rotation=ByteBuffer.allocateDirect(n);
        JSONArray rows=new JSONArray();boolean clocks=true,bytes=true;
        for(int round=0;round<4;round++){
            guard();long wall=System.nanoTime(),cpu=Debug.threadCpuTimeNanos();boolean p=NativeCameraCopy.copy(w,h,yp,up,vp,packed);long[] pt=end(wall,cpu);boolean pe=p&&exact(packed,raw);
            reset(ordinary,raw);reset(measured,raw);boolean first=(round%2==0)!=reverse;boolean normal;long[] nt,it,report;
            if(first){wall=System.nanoTime();cpu=Debug.threadCpuTimeNanos();report=nativeColorProbe(w,h,measured,table.asReadOnlyBuffer(),true);it=end(wall,cpu);wall=System.nanoTime();cpu=Debug.threadCpuTimeNanos();normal=NativeCameraCopy.cameraJfif(w,h,ordinary,table.asReadOnlyBuffer());nt=end(wall,cpu);}
            else{wall=System.nanoTime();cpu=Debug.threadCpuTimeNanos();normal=NativeCameraCopy.cameraJfif(w,h,ordinary,table.asReadOnlyBuffer());nt=end(wall,cpu);wall=System.nanoTime();cpu=Debug.threadCpuTimeNanos();report=nativeColorProbe(w,h,measured,table.asReadOnlyBuffer(),true);it=end(wall,cpu);}
            if(report==null||report.length!=18)throw new IllegalStateException("C report shape");
            boolean ne=normal&&exact(ordinary,expected),ie=report[9]==1&&exact(measured,expected);
            wall=System.nanoTime();cpu=Debug.threadCpuTimeNanos();boolean r=NativeCameraCopy.rotate(w,h,90,ordinary.asReadOnlyBuffer(),rotation);long[] rt=end(wall,cpu);boolean re=r&&exact(rotation,rotated);
            boolean cv=report[8]==1&&report[9]==1&&report[10]==1&&report[11]==3&&report[12]==0&&report[13]==-1;
            for(int k=0;k<8;k+=2)cv&=report[k]>=0&&report[k+1]>=0&&report[k+1]<=report[k];
            cv&=report[2]+report[4]+report[6]<=report[0]&&report[3]+report[5]+report[7]<=report[1];
            boolean nesting=report[0]>=0&&report[1]>=0&&report[0]<=it[4]&&report[1]<=it[5];
            boolean jv=span(pt)&&span(nt)&&span(it)&&span(rt);clocks&=cv&&nesting&&jv;bytes&=pe&&ne&&ie&&re;
            rows.put(new JSONObject().put("round",round).put("pixelStride",pixel).put("firstInstrumented",first).put("pack",arr(pt)).put("ordinary",arr(nt)).put("instrumented",arr(it)).put("rotate",arr(rt)).put("cReport",arr(report)).put("cSpansValid",cv).put("outerNestingValid",nesting).put("javaSpansValid",jv).put("packExact",pe).put("ordinaryExact",ne).put("instrumentedExact",ie).put("rotationExact",re));
        }
        return new JSONObject().put("kind","synthetic-kernels").put("executionComplete",true).put("capacity",4).put("rounds",rows).put("allOutputBytesExact",bytes).put("allClockSpansValid",clocks).put("benchmarkQualified",bytes&&clocks).put("partialOutputsQualified",false).put("inputBytes",n).put("outputsPerRound",4).put("javaSpanColumns","wallStart,cpuStart,cpuEnd,wallEnd,wallDelta,cpuDelta");
    }
    private JSONObject clocks()throws Exception{guard();long[] a=nativeClockProbe("clock-reverse".equals(mode));if(a==null||a.length!=336)throw new IllegalStateException("Clock shape");boolean valid=true;for(int i=0;i<32;i++)valid&=a[16+i*10+8]==1&&a[16+i*10+9]==0;return new JSONObject().put("kind","clock-only").put("executionComplete",true).put("values",arr(a)).put("allClockSpansValid",valid).put("benchmarkQualified",false);}
    private void runProbe(){
        JSONObject result=new JSONObject();try{
            long deadline=System.nanoTime()+10_000_000_000L;synchronized(gate){while((!resumed||Build.VERSION.SDK_INT>=29&&!top)&&System.nanoTime()<deadline)gate.wait(100);}
            guard();if(!NativeCameraCopy.available())throw new IllegalStateException("Native library unavailable");JSONObject facts=mode.startsWith("clock-")?clocks():kernels();
            result.put("facts",facts).put("phase",facts.getBoolean("allClockSpansValid")&&(!facts.has("allOutputBytesExact")||facts.getBoolean("allOutputBytesExact"))?"succeeded":"failed");
        }catch(Throwable e){try{result.put("phase","failed").put("error",e.toString());}catch(Exception ignored){}}
        try{result.put("id",id).put("mode",mode).put("abi",abi).put("pid",android.os.Process.myPid()).put("nativeLibraryDir",getApplicationInfo().nativeLibraryDir).put("softwareOnly",true).put("syntheticOnly",true).put("cameraOpened",false).put("rustSourceUsed",false).put("rawMediaSaved",false).put("publicCaptureSupported",false);write(id+".json",result.toString());}
        catch(Exception e){android.util.Log.e("LocalTakeAbiControl","Result write failed",e);}finally{done=true;runOnUiThread(this::finish);}
    }
    private void write(String name,String json)throws Exception{if(!valid||json.length()>32768||new File(getFilesDir(),name).exists())throw new IllegalStateException("Bound/identity");AtomicFile f=new AtomicFile(new File(getFilesDir(),name));FileOutputStream out=null;try{out=f.startWrite();out.write(json.getBytes(StandardCharsets.UTF_8));out.getFD().sync();f.finishWrite(out);}catch(Exception e){if(out!=null)f.failWrite(out);throw e;}}
    @Override public void onDestroy(){try{if(worker!=null)worker.join(5000);if(valid)write(id+"-destroyed.json",new JSONObject().put("pid",android.os.Process.myPid()).put("activityDestroyed",true).put("workerDone",done).put("workerJoined",worker!=null&&!worker.isAlive()).toString());}catch(Exception e){android.util.Log.e("LocalTakeAbiControl","Join receipt failed",e);}super.onDestroy();}
}
