package org.localtake.studio;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.util.AtomicFile;
import java.io.File;
import java.io.FileOutputStream;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Random;
import java.util.concurrent.atomic.AtomicInteger;
import org.json.JSONArray;
import org.json.JSONObject;

/** Exact ARM64 production copier in the owned software AVD. Synthetic buffers
 * only; the missing-library case must stop before opening a device. */
public final class CameraCopyProbe extends Activity {
    private final CameraOwnership.Activity cameraActivity=CameraCapture.activityCreated();
    private volatile boolean resumed;
    private boolean started,valid;
    private String id,mode;
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);id=getIntent().getStringExtra("id");mode=getIntent().getStringExtra("mode");
        if(id==null||!id.matches("[0-9a-f-]{36}")||!("native".equals(mode)||"missing".equals(mode))
                ||!"ranchu".equals(Build.HARDWARE)||!Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")
                ||checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED
                ||new File(getFilesDir(),id+".json").exists()){finish();return;}
        valid=true;
    }
    @Override public void onResume(){super.onResume();resumed=true;CameraCapture.activityResumed(cameraActivity);if(!started&&valid){started=true;new Thread(this::run,"localtake-native-copy-probe").start();}}
    @Override public void onPause(){resumed=false;CameraCapture.activityPaused(cameraActivity,false);super.onPause();}
    @Override public void onDestroy(){resumed=false;CameraCapture.activityPaused(cameraActivity,true);super.onDestroy();}
    private static void check(boolean value,String message){if(!value)throw new IllegalStateException(message);}
    private static ByteBuffer filled(int size,int value){ByteBuffer b=ByteBuffer.allocateDirect(size);for(int i=0;i<size;i++)b.put(i,(byte)value);return b;}
    private static ByteBuffer view(ByteBuffer b,int first,int end){ByteBuffer d=b.duplicate();d.position(first);d.limit(end);return d;}
    private static byte[] snapshot(ByteBuffer b){byte[] a=new byte[b.remaining()];b.duplicate().get(a);return a;}
    private static final class Layout {
        final int width,height;
        final CameraFrame.Plane y,u,v;
        Layout(int width,int height,int pixel,int padding,int offset,boolean alias) {
            this.width=width;this.height=height;int yr=width+padding,uvr=(width/2-1)*pixel+1+padding;
            ByteBuffer yy=filled(offset+(height-1)*yr+width,0x6d);
            ByteBuffer uu,vv;int vOffset=offset,uOffset=offset;
            if(alias){uvr=width+padding;vv=filled(offset+(height/2-1)*uvr+width,0x6d);uu=vv;uOffset++;}
            else {uu=filled(offset+(height/2-1)*uvr+(width/2-1)*pixel+1,0x6d);vv=filled(uu.capacity(),0x6d);}
            for(int r=0;r<height;r++)for(int c=0;c<width;c++)yy.put(offset+r*yr+c,(byte)(r*17+c*7+11));
            for(int r=0;r<height/2;r++)for(int c=0;c<width/2;c++){uu.put(uOffset+r*uvr+c*pixel,(byte)(r*13+c*5+71));vv.put(vOffset+r*uvr+c*pixel,(byte)(r*19+c*3+139));}
            y=new CameraFrame.Plane(view(yy,offset,yy.capacity()),yr,1);
            u=new CameraFrame.Plane(view(uu,uOffset,uOffset+(height/2-1)*uvr+(width/2-1)*pixel+1),uvr,pixel);
            v=new CameraFrame.Plane(view(vv,vOffset,vOffset+(height/2-1)*uvr+(width/2-1)*pixel+1),uvr,pixel);
        }
        byte[] expected(){byte[] a=new byte[CameraFrame.bytes(width,height)];int at=0;for(int r=0;r<height;r++)for(int c=0;c<width;c++)a[at++]=(byte)(r*17+c*7+11);for(int r=0;r<height/2;r++)for(int c=0;c<width/2;c++){a[at++]=(byte)(r*13+c*5+71);a[at++]=(byte)(r*19+c*3+139);}return a;}
    }
    private static void compare(Layout layout) {
        byte[] expected=layout.expected(),reference=new byte[expected.length];
        CameraFrame.pack(layout.width,layout.height,layout.y,layout.u,layout.v,reference);
        check(Arrays.equals(expected,reference),"ReferenceDisagreesWithIndependentPattern");
        ByteBuffer root=filled(expected.length+18,0x5a),out=view(root,7,7+expected.length);
        CameraFrame.packNative(layout.width,layout.height,layout.y,layout.u,layout.v,out);
        check(Arrays.equals(expected,snapshot(out)),"NativeBytesDiffer");
        check(out.position()==7&&out.remaining()==expected.length,"OutputViewMoved");
        for(int i=0;i<root.capacity();i++)if(i<7||i>=7+expected.length)check(root.get(i)==0x5a,"CanaryChanged");
    }
    private static Method rawMethod() throws Exception {
        Method m=NativeCameraCopy.class.getDeclaredMethod("nativePack",int.class,int.class,ByteBuffer.class,int.class,int.class,ByteBuffer.class,int.class,int.class,ByteBuffer.class,int.class,int.class,ByteBuffer.class);m.setAccessible(true);return m;
    }
    private static Object[] args(Layout l,ByteBuffer out){return new Object[]{l.width,l.height,l.y.data,l.y.row,l.y.pixel,l.u.data,l.u.row,l.u.pixel,l.v.data,l.v.row,l.v.pixel,out};}
    private static int rawRejections() throws Exception {
        Layout l=new Layout(16,16,1,0,0,false);Method m=rawMethod();int count=0;
        for(int kind=0;kind<20;kind++) {
            ByteBuffer root=filled(384,0x5a);Object[] a=args(l,root);
            switch(kind){
                case 0:a[0]=15;break;case 1:a[0]=3842;break;case 2:a[1]=2162;break;
                case 3:a[3]=15;break;case 4:a[3]=Integer.MAX_VALUE;break;case 5:a[4]=2;break;
                case 6:a[7]=3;break;case 7:a[10]=2;break;case 8:a[9]=9;break;
                case 9:a[2]=ByteBuffer.allocate(256);break;case 10:a[5]=null;break;
                case 11:a[8]=view(l.v.data,l.v.data.position(),l.v.data.limit()-1);break;
                case 12:a[11]=root.asReadOnlyBuffer();break;case 13:a[11]=view(root,0,383);break;
                case 14:a[11]=ByteBuffer.allocate(384);break;case 15:a[11]=null;break;
                case 16:a[6]=-1;break;case 17:a[6]=Integer.MAX_VALUE;a[9]=Integer.MAX_VALUE;break;
                case 18:a[0]=-16;break;default:a[1]=17;
            }
            check(Boolean.FALSE.equals(m.invoke(null,a)),"RawJNIValidationAccepted"+kind);
            for(int i=0;i<root.capacity();i++)check(root.get(i)==0x5a,"RawJNIWroteBeforeValidation"+kind);count++;
        }
        return count;
    }
    private static int javaRejections() {
        Layout l=new Layout(16,16,1,0,0,false);int count=0;
        for(int kind=0;kind<5;kind++){
            ByteBuffer root=filled(384,0x5a),out=root;CameraFrame.Plane y=l.y,u=l.u,v=l.v;
            switch(kind){case 0:out=root.asReadOnlyBuffer();break;case 1:out=view(root,0,383);break;case 2:y=null;break;case 3:u=new CameraFrame.Plane(l.u.data,7,1);break;default:v=new CameraFrame.Plane(l.v.data,8,2);}
            try{CameraFrame.packNative(16,16,y,u,v,out);throw new IllegalStateException("JavaValidationAccepted");}catch(IllegalArgumentException expected){}
            for(int i=0;i<root.capacity();i++)check(root.get(i)==0x5a,"JavaWroteBeforeValidation");count++;
        }
        return count;
    }
    private static void aliasRejection() throws Exception {
        Layout l=new Layout(16,16,1,0,0,false);ByteBuffer root=filled(384,0x5a);
        CameraFrame.Plane y=new CameraFrame.Plane(view(root,0,256),16,1);
        check(Boolean.FALSE.equals(rawMethod().invoke(null,16,16,y.data,16,1,l.u.data,8,1,l.v.data,8,1,root)),"OutputAliasAccepted");
        for(int i=0;i<384;i++)check(root.get(i)==0x5a,"AliasWroteBeforeValidation");
    }
    private static JSONArray timings(boolean nativeCopy,Layout l) {
        ByteBuffer out=ByteBuffer.allocateDirect(CameraFrame.bytes(l.width,l.height));byte[] array=new byte[out.capacity()];CameraFrame.Workspace workspace=new CameraFrame.Workspace(l.width);JSONArray times=new JSONArray();
        for(int i=0;i<18;i++){long before=System.nanoTime();if(nativeCopy)CameraFrame.packNative(l.width,l.height,l.y,l.u,l.v,out);else CameraFrame.pack(l.width,l.height,l.y,l.u,l.v,array,workspace);long took=System.nanoTime()-before;if(i>=2)times.put(took);}
        return times;
    }
    private JSONObject nativeChecks() throws Exception {
        check(NativeCameraCopy.available(),"ProductionNativeLibraryUnavailable");Random random=new Random(0x155c);
        for(int i=0;i<64;i++){boolean alias=i%3==2;int pixel=alias?2:1+i%2;compare(new Layout(16+2*random.nextInt(16),16+2*random.nextInt(12),pixel,random.nextInt(8),random.nextInt(12),alias));}
        int raw=rawRejections(),java=javaRejections();aliasRejection();compare(new Layout(3840,2160,2,0,0,true));
        Layout sample=new Layout(1280,720,2,16,5,true);JSONArray reference=timings(false,sample),nativeTimes=timings(true,sample);
        return new JSONObject().put("groups",6).put("layoutComparisons",65).put("rawJNIRejections",raw).put("javaRejections",java)
            .put("outputAliasRejected",true).put("maximumNv12Bytes",12441600).put("referenceNanos",reference).put("nativeNanos",nativeTimes)
            .put("benchmarkWidth",1280).put("benchmarkHeight",720).put("cameraOpened",false).put("sustainedCaptureClaimed",false);
    }
    private JSONObject missing() throws Exception {
        check(!NativeCameraCopy.available(),"MissingFixtureUnexpectedlyLoadedLibrary");AtomicInteger retired=new AtomicInteger();
        CameraCapture c=CameraCapture.open(this,cameraActivity,()->resumed,"0",1280,720,30,value->retired.incrementAndGet());check(c!=null,"MissingOwnerUnavailable");
        try{check(!c.awaitPrepared(5000)&&c.error()==CameraCapture.NATIVE&&!c.start(),"MissingCopyWasNotRefused");}
        finally{check(c.closeAndJoin(5000),"MissingOwnerNotJoined");}
        check(c.readerClosed()&&c.joined()&&!c.deviceClosedCallback()&&retired.get()==1,"MissingCopyOpenedDevice");
        return new JSONObject().put("nativeUnavailableRefused",true).put("error",c.error()).put("cameraOpened",false).put("readerClosed",c.readerClosed()).put("eventsJoined",c.joined()).put("retiredCount",retired.get());
    }
    private void run() {
        JSONObject result=new JSONObject();String error=null;
        try{result="native".equals(mode)?nativeChecks():missing();}catch(Exception failure){error=failure.getClass().getSimpleName()+":"+failure.getMessage();}
        try {
            result.put("id",id).put("mode",mode).put("phase",error==null?"succeeded":"failed").put("errorMessage",error==null?JSONObject.NULL:error)
                .put("pid",android.os.Process.myPid()).put("sharedProductionNativeCopy",true).put("rawMediaSaved",false);
            AtomicFile file=new AtomicFile(new File(getFilesDir(),id+".json"));FileOutputStream stream=null;
            try{stream=file.startWrite();stream.write(result.toString().getBytes(StandardCharsets.UTF_8));stream.getFD().sync();file.finishWrite(stream);}
            catch(Exception failure){if(stream!=null)file.failWrite(stream);throw failure;}
        }catch(Exception ignored){}
        runOnUiThread(this::finish);
    }
}
