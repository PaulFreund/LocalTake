package org.localtake.studio;
import android.os.SystemClock;
import java.nio.ByteBuffer;
/** TEST ONLY replacement of the Java Camera2 endpoint. Uses the actual
 * CameraMailbox, an explicitly paced synthetic producer and no Android camera.
 * This class must NEVER be included in a normal product build. */
public final class CameraCapture {
    private static final CameraOwnership<CameraCapture> OWNERS=new CameraOwnership<>();
    static CameraOwnership.Activity activityCreated(){
        CameraCapture previous;CameraOwnership.Activity value;
        synchronized(OWNERS){previous=OWNERS.owner();value=OWNERS.createActivity();}
        if(previous!=null)previous.lifecycleStop();return value;
    }
    static void activityResumed(CameraOwnership.Activity activity){OWNERS.resume(activity);}
    static void activityPaused(CameraOwnership.Activity activity,boolean destroyed){CameraCapture old=OWNERS.pause(activity,destroyed);if(old!=null)old.lifecycleStop();}
    static boolean activityAllowed(CameraOwnership.Activity activity){return OWNERS.activityAllowed(activity);}
    private final CameraOwnership.Activity activity;
    private final long generation,wake,periodNs;
    private final Thread owner=Thread.currentThread();
    private volatile long startNs;
    private final String mode;
    private final CameraMailbox box;
    private final int width,height,rawWidth,rawHeight,rotation;
    private final byte[][] pictures=new byte[4][];
    private final Object gate=new Object();
    private final java.util.concurrent.CountDownLatch abortPoll=new java.util.concurrent.CountDownLatch(1);
    private volatile boolean abortPollHeld;
    private volatile long abortPollDeadlineNs;
    private volatile boolean stopping,joined;
    private volatile int starts,produced,released,leased,joinCount,badRelease;
    private Thread thread;
    CameraCapture(String mode,int width,int height,int fps,long wake,long startNs,CameraOwnership.Activity activity){
        if(!"record".equals(mode)&&!"combined".equals(mode)&&!"active-abort".equals(mode)&&!"live".equals(mode)&&!"live-source-error".equals(mode)&&!"unknown".equals(mode)&&!"changed-color".equals(mode)&&!"orientation".equals(mode)&&!"future".equals(mode)&&!"stop-prepared".equals(mode)&&!"jfif".equals(mode)&&!"jfif-switch".equals(mode)&&!"jfif-unconfirmed".equals(mode)&&!"jfif-live".equals(mode)&&!"rotate-90".equals(mode)&&!"rotate-180".equals(mode)&&!"rotate-270".equals(mode)&&!"jfif-rotate-270".equals(mode))throw new IllegalArgumentException("Synthetic mode");
        if(width!=1280||height!=720||(fps!=10&&fps!=30)||wake<=0||startNs<=0)throw new IllegalArgumentException("Synthetic format");
        this.activity=activity;
        if(!OWNERS.activityAllowed(activity)||OWNERS.owner()!=null)throw new IllegalStateException("Synthetic Activity authority");
        this.mode=mode;this.width=width;this.height=height;this.wake=wake;this.startNs=startNs;periodNs=1000000000L/fps;box=new CameraMailbox(width,height);
        rotation="rotate-90".equals(mode)?90:"rotate-180".equals(mode)?180:("rotate-270".equals(mode)||"jfif-rotate-270".equals(mode))?270:0;
        rawWidth=rotation%180==0?width:height;rawHeight=rotation%180==0?height:width;
        int y=width*height;
        for(int i=0;i<4;i++){byte[] b=new byte[y*3/2];java.util.Arrays.fill(b,0,y,(byte)(32+i*32));for(int p=y;p<b.length;p+=2){b[p]=96;b[p+1]=(byte)160;}pictures[i]=b;}
        if(rotation!=0){
            // Asymmetric4x4 raw-sensor cells, constant over each2x2 chroma
            // footprint. Decoder expectation independently maps output back
            // to raw coordinates; it never calls this producer or JNI kernel.
            for(int frame=0;frame<4;frame++){
                byte[] b=pictures[frame];
                for(int row=0;row<rawHeight;row++)for(int col=0;col<rawWidth;col++)
                    b[row*rawWidth+col]=(byte)(32+frame*8+(row*4/rawHeight)*24+(col*4/rawWidth)*4);
                for(int row=0;row<rawHeight/2;row++)for(int col=0;col<rawWidth/2;col++){
                    int at=y+row*rawWidth+col*2;
                    b[at]=(byte)(80+(col*8/rawWidth)*16);b[at+1]=(byte)(160-(row*8/rawHeight)*16);
                }
            }
        }
        generation=OWNERS.claim(activity,this);if(generation<=0)throw new IllegalStateException("Synthetic owner claim");
    }
    public long generation(){return generation;}
    public long activityGeneration(){return activity.generation;}
    long wakeToken(){return wake;}
    long ownerThread(){return owner.getId();}
    long[] ownershipStats(){return new long[]{wake,activity.generation,generation,OWNERS.allowed(generation,this)?1:0,OWNERS.owner()==this?1:0,owner.getId(),joinCount,badRelease,leased-released};}
    private void worker(){if(Thread.currentThread()!=owner)throw new IllegalStateException("Synthetic source owner thread");}
    public boolean prepared(){return !stopping;}
    public int timestampSource(){return 1;}
    public int sensorOrientation(){return "orientation".equals(mode)?90:rotation;}
    // The legacy orientation fault deliberately reports unswapped raw size.
    public int rawWidth(){return rawWidth;}
    public int rawHeight(){return rawHeight;}
    public boolean fixedOrientation(){return true;}
    public boolean untransformed(){return true;}
    public boolean defaultSrgb(){return !"jfif-unconfirmed".equals(mode);}
    public boolean convertOwnedJfif(ByteBuffer owned,ByteBuffer transfer){return NativeCameraCopy.cameraJfif(rawWidth,rawHeight,owned,transfer);}
    public boolean rotateOwnedNv12(ByteBuffer input,ByteBuffer output){return NativeCameraCopy.rotate(rawWidth,rawHeight,sensorOrientation(),input,output);}
    public int error(){return box.error();}
    public void setStart(long nanos){if(nanos<=0||thread!=null||starts!=0)throw new IllegalStateException("Synthetic schedule already armed");startNs=nanos;}
    public boolean start(){
        worker();if(stopping||thread!=null||!OWNERS.allowed(generation,this))return false;starts++;
        thread=new Thread(this::produce,"localtake-SYNTHETIC-source");thread.start();return true;
    }
    private void produce(){
        try{
            int limit="active-abort".equals(mode)?32:"live-source-error".equals(mode)?12:mode.endsWith("live")||"combined".equals(mode)?40:4;
            for(int i=0;i<limit&&!stopping;i++){
                // Deliberate pull pacing for deterministic contract tests.
                // It does not measure a free-running Camera2 queue or FPS.
                synchronized(gate){while(!stopping&&released<produced)gate.wait();}
                long target=startNs+i*periodNs;
                while(!stopping){long left=target-SystemClock.elapsedRealtimeNanos();if(left<=0)break;Thread.sleep(left/1000000L,(int)(left%1000000L));}
                if(stopping)break;
                long token=box.beginWrite();if(token<=0)break;
                ByteBuffer b=box.destination();b.clear();b.put(pictures[i%4]);b.clear();
                int space="unknown".equals(mode)||("changed-color".equals(mode)&&i==1)?0:0x10c10000;
                if(mode.startsWith("jfif")&&(!"jfif-switch".equals(mode)||(i&1)==1))space=0x08c20000;
                long pts="future".equals(mode)?SystemClock.elapsedRealtimeNanos()+500000000L:target;
                if(!box.publish(token,pts,0,space))break;
                produced++;
                SourceProbe.changed(wake,activity.generation,generation);
            }
            synchronized(gate){while(!stopping)gate.wait();}
        }catch(InterruptedException stop){if(!stopping)box.close(8);}
        catch(Exception|Error error){box.close(9);SourceProbe.changed(wake,activity.generation,generation);}
    }
    boolean activeAbortPollHeld(){return abortPollHeld;}
    long activeAbortPollDeadlineNs(){return abortPollDeadlineNs;}
    public CameraMailbox.Packet pollFrame(){
        worker();
        if("active-abort".equals(mode)&&produced==32&&released==32&&!stopping){
            abortPollDeadlineNs=SystemClock.elapsedRealtimeNanos()+30000000000L;abortPollHeld=true;
            try{if(!abortPoll.await(30,java.util.concurrent.TimeUnit.SECONDS))throw new IllegalStateException("Active abort poll deadline");}
            catch(InterruptedException error){Thread.currentThread().interrupt();throw new IllegalStateException("Active abort poll interrupted",error);}
            finally{abortPollHeld=false;}
        }
        CameraMailbox.Packet packet=box.poll();if(packet!=null)leased++;return packet;
    }
    public boolean releasePacket(CameraMailbox.Packet packet){worker();boolean ok=box.release(packet);if(ok){synchronized(gate){released++;gate.notifyAll();}}else badRelease++;return ok;}
    public void stop(){stop(0);}
    void probeFailure(){if(!"live-source-error".equals(mode)||starts!=1||produced!=12||released!=12||stopping)throw new IllegalStateException("Synthetic pending-wait checkpoint");stop(9);}
    private void lifecycleStop(){stop(7);}
    private void stop(int reason){
        boolean first;
        synchronized(gate){first=!stopping;if(first){stopping=true;box.close(reason);}gate.notifyAll();}
        abortPoll.countDown();
        if(thread!=null)thread.interrupt();if(first)SourceProbe.changed(wake,activity.generation,generation);
    }
    public boolean closeAndJoin(int timeout)throws Exception{
        worker();if(timeout<1||timeout>10000)throw new IllegalArgumentException("Synthetic join budget");if(joined)return true;
        stop();if(thread!=null)thread.join(timeout);joined=thread==null||!thread.isAlive();
        if(joined){if(!OWNERS.retire(generation,this))throw new IllegalStateException("Synthetic owner retirement");joinCount++;}return joined;
    }
    public long[] stats(){return new long[]{starts,produced,released,joined?1:0,box.error(),leased};}
}
