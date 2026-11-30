package org.localtake.studio;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.util.AtomicFile;
import org.json.JSONObject;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

/** Owned software AVD only. One worker survives real Activity.recreate(), keeps
 * the original production owner until join, then opens from the new Activity. */
public final class CameraGenerationProbe extends Activity {
    private final CameraOwnership.Activity cameraActivity=CameraCapture.activityCreated();
    private volatile boolean resumed,destroyed;
    private static Transition transition;
    private Transition work;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);String id=getIntent().getStringExtra("id");
        if(id==null||!id.matches("[0-9a-f-]{36}")||!"generation".equals(getIntent().getStringExtra("mode"))
                ||!"ranchu".equals(Build.HARDWARE)||!Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")
                ||checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED
                ||new File(getFilesDir(),id+".json").exists()) {finish();return;}
        synchronized(CameraGenerationProbe.class) {
            if(transition==null||transition.done)transition=new Transition(id);
            if(!transition.id.equals(id)){finish();return;}
            work=transition;work.created.incrementAndGet();
        }
    }
    @Override public void onResume() {
        super.onResume();if(work==null)return;
        resumed=true;CameraCapture.activityResumed(cameraActivity);
        synchronized(work) {
            if(work.initial==null) {
                work.initial=this;new Thread(work::run,"localtake-camera-generation-probe").start();
            } else if(work.initial!=this) {
                work.replacement=this;work.replacementReady.countDown();
            }
        }
    }
    @Override public void onPause() {resumed=false;CameraCapture.activityPaused(cameraActivity,false);super.onPause();}
    @Override public void onDestroy() {
        destroyed=true;resumed=false;CameraCapture.activityPaused(cameraActivity,true);
        if(work!=null)work.destroyed.incrementAndGet();super.onDestroy();
    }
    private CameraCapture open(AtomicInteger retired) {
        return CameraCapture.open(this,cameraActivity,()->resumed&&!destroyed,"0",1280,720,30,c->retired.incrementAndGet());
    }
    private static void check(boolean value,String reason){if(!value)throw new IllegalStateException(reason);}
    private static String hex(byte[] bytes) {
        char[] out=new char[bytes.length*2];String digits="0123456789abcdef";
        for(int i=0;i<bytes.length;i++){out[i*2]=digits.charAt((bytes[i]&255)>>>4);out[i*2+1]=digits.charAt(bytes[i]&15);}
        return new String(out);
    }
    private static JSONObject owner(CameraCapture c,AtomicInteger retired) throws Exception {
        if(c==null)return new JSONObject().put("absent",true);
        return new JSONObject().put("captureGeneration",c.generation()).put("activityGeneration",c.activityGeneration())
            .put("error",c.error()).put("deviceClosedCallback",c.deviceClosedCallback()).put("readerClosed",c.readerClosed())
            .put("eventsJoined",c.joined()).put("retiredCount",retired.get());
    }
    private static final class Transition {
        final String id;
        final CountDownLatch replacementReady=new CountDownLatch(1);
        final AtomicInteger created=new AtomicInteger(),destroyed=new AtomicInteger();
        CameraGenerationProbe initial;
        volatile CameraGenerationProbe replacement;
        volatile boolean done;
        Transition(String id){this.id=id;}
        void run() {
            CameraCapture first=null,next=null;AtomicInteger firstRetired=new AtomicInteger(),nextRetired=new AtomicInteger();
            JSONObject frame=null;String problem=null;long preparedQuietNanos=0;
            boolean replacementBlocked=false,staleActivityRefused=false,staleJoinHarmless=false;
            AtomicInteger uiRejections=new AtomicInteger();
            try {
                MessageDigest digest=MessageDigest.getInstance("SHA-256");digest.digest(new byte[1024]);
                first=initial.open(firstRetired);check(first!=null,"FirstOwnerMissing");
                check(first.awaitPrepared(10000)&&first.prepared()&&!first.running(),"FirstPrepareMissing");
                long before=System.nanoTime();
                for(int i=0;i<3;i++)check(first.awaitFrame(900)==null&&first.error()==0&&first.prepared()&&!first.running(),"FrameBeforeExplicitStart");
                preparedQuietNanos=System.nanoTime()-before;
                check(preparedQuietNanos>=2500000000L,"PrepareObservationTooShort");
                check(initial.open(new AtomicInteger())==null,"SameActivityDuplicateOwner");
                final CameraCapture guarded=first;CountDownLatch uiDone=new CountDownLatch(1);AtomicReference<Exception> uiFailure=new AtomicReference<>();
                initial.runOnUiThread(()->{
                    try {
                        for(int kind=0;kind<5;kind++) {
                            try {
                                switch(kind){case 0:guarded.awaitPrepared(1);break;case 1:guarded.start();break;case 2:guarded.awaitFrame(1);break;case 3:guarded.closeAndJoin(1);break;default:initial.open(new AtomicInteger());}
                                throw new IllegalStateException("UI operation was accepted");
                            }catch(IllegalStateException expected) {
                                check("Camera wait on callback thread".equals(expected.getMessage())||"Camera open on UI thread".equals(expected.getMessage()),"UnexpectedUIFailure");uiRejections.incrementAndGet();
                            }
                        }
                    }catch(Exception failure){uiFailure.set(failure);}finally{uiDone.countDown();}
                });
                check(uiDone.await(5,TimeUnit.SECONDS)&&uiFailure.get()==null&&uiRejections.get()==5,"UIGuardsMissing");
                initial.runOnUiThread(initial::recreate);
                check(replacementReady.await(10,TimeUnit.SECONDS),"ActualRecreationMissing");
                CameraGenerationProbe current=replacement;
                check(current!=null&&current!=initial&&initial.destroyed&&current.resumed&&created.get()==2,"WrongActivityReplacement");
                check(first.error()==CameraCapture.LIFECYCLE&&!first.running()&&!first.prepared()&&!first.start(),"OldOwnerStillAuthorized");
                check(!first.joined(),"JoinWasNotExplicit");
                replacementBlocked=current.open(new AtomicInteger())==null;check(replacementBlocked,"ReplacementBeforeActualJoin");
                check(first.closeAndJoin(5000)&&firstRetired.get()==1&&first.deviceClosedCallback()&&first.readerClosed(),"OldOwnerNotJoined");
                next=current.open(nextRetired);check(next!=null,"NewOwnerMissingAfterJoin");
                check(next.generation()>first.generation()&&next.activityGeneration()>first.activityGeneration(),"GenerationNotAdvanced");
                check(next.awaitPrepared(10000),"ReplacementPrepareMissing");
                CameraCapture.activityPaused(initial.cameraActivity,true);CameraCapture.activityResumed(initial.cameraActivity);
                staleActivityRefused=initial.open(new AtomicInteger())==null;
                staleJoinHarmless=first.closeAndJoin(100)&&firstRetired.get()==1;
                check(staleActivityRefused&&staleJoinHarmless&&next.prepared()&&next.error()==0,"StaleActivityOrJoinChangedNewOwner");
                check(next.awaitFrame(250)==null&&next.start()&&!next.start(),"ReplacementExplicitStartMissing");
                CameraMailbox.Packet packet=null;long end=System.nanoTime()+10000000000L;
                while(packet==null&&next.error()==0&&System.nanoTime()<end)packet=next.awaitFrame(500);
                check(packet!=null,"ReplacementFrameMissingError"+next.error());
                long observed=CameraCapture.realtimeNanos();int bytes=packet.data.remaining();digest.update(packet.data.duplicate());byte[] sha=digest.digest();
                check(next.releaseFrame(packet.sequence),"ReplacementReleaseFailed");
                frame=new JSONObject().put("bytes",bytes).put("timestampNanos",packet.timestampNanos)
                    .put("sha256",hex(sha)).put("copyNanos",packet.copyNanos).put("signedAgeNanos",observed-packet.timestampNanos);
                check(bytes==1382400&&packet.timestampNanos>0&&next.running(),"ReplacementFrameContract");
            }catch(Exception failure){problem=failure.getClass().getSimpleName()+":"+failure.getMessage();}
            finally {
                for(CameraCapture c:new CameraCapture[]{first,next})if(c!=null) {
                    try{check(c.closeAndJoin(5000),"OwnerCloseNotJoined");}
                    catch(Exception failure){if(problem==null)problem=failure.getClass().getSimpleName()+":"+failure.getMessage();}
                }
            }
            try {
                check(first!=null&&next!=null&&firstRetired.get()==1&&nextRetired.get()==1&&first.joined()&&next.joined(),"RetirementNotExactlyOnce");
                check(next.error()==0&&next.deviceClosedCallback()&&next.readerClosed(),"ReplacementStopFailed");
                check(initial.open(new AtomicInteger())==null,"OldActivityReopenedAfterNewJoin");
            }catch(Exception failure){if(problem==null)problem=failure.getClass().getSimpleName()+":"+failure.getMessage();}
            try {
                JSONObject result=new JSONObject().put("id",id).put("mode","generation").put("phase",problem==null?"succeeded":"failed")
                    .put("error",problem==null?JSONObject.NULL:problem).put("pid",android.os.Process.myPid())
                    .put("sharedProductionOwner",true).put("rawMediaSaved",false).put("rustClockCorrelationClaimed",false)
                    .put("actualActivityRecreated",replacement!=null&&initial.destroyed).put("activitiesCreated",created.get())
                    .put("activitiesDestroyedBeforeFinish",destroyed.get()).put("preparedQuietNanos",preparedQuietNanos)
                    .put("replacementBlockedUntilJoin",replacementBlocked).put("staleActivityRefused",staleActivityRefused)
                    .put("staleJoinHarmless",staleJoinHarmless).put("uiWaitStartJoinRejections",uiRejections.get())
                    .put("first",owner(first,firstRetired)).put("replacement",owner(next,nextRetired))
                    .put("frame",frame==null?JSONObject.NULL:frame);
                CameraGenerationProbe writer=replacement==null?initial:replacement;
                AtomicFile file=new AtomicFile(new File(writer.getFilesDir(),id+".json"));FileOutputStream stream=null;
                try{stream=file.startWrite();stream.write(result.toString().getBytes(StandardCharsets.UTF_8));stream.getFD().sync();file.finishWrite(stream);}
                catch(Exception failure){if(stream!=null)file.failWrite(stream);throw failure;}
            }catch(Exception ignored){}
            done=true;CameraGenerationProbe current=replacement==null?initial:replacement;current.runOnUiThread(current::finish);
        }
    }
}
