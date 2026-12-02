package org.localtake.studio;

import android.Manifest;
import android.content.Context;
import android.content.pm.PackageManager;
import android.graphics.ImageFormat;
import android.hardware.camera2.*;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.hardware.camera2.params.OutputConfiguration;
import android.media.Image;
import android.media.ImageReader;
import android.os.Handler;
import android.os.Build;
import android.os.HandlerThread;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Range;
import android.util.Size;
import java.util.Arrays;
import java.util.Collections;
import java.util.Objects;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;
import java.util.function.Consumer;

/** Explicit Camera2 owner. No permission request, fallback, encoder or file I/O.
 * Two fixed NV12 slots absorb a queued callback and a held consumer packet.
 * UI callbacks signal stop; the native worker must confirm closeAndJoin. */
public final class CameraCapture {
    public static final int ACCESS=1, FORMAT=4, DEVICE=5, SESSION=6, LIFECYCLE=7, STOP=8, NATIVE=9;
    private static final CameraOwnership<CameraCapture> OWNERS=new CameraOwnership<>();
    private static final Object OPEN_LOCK=new Object();
    static CameraOwnership.Activity activityCreated() {
        CameraCapture previous;CameraOwnership.Activity value;
        synchronized(OWNERS){previous=OWNERS.owner();value=OWNERS.createActivity();}
        if(previous!=null)previous.lifecycleStop();
        return value;
    }
    static void activityResumed(CameraOwnership.Activity value) {OWNERS.resume(value);}
    static void activityPaused(CameraOwnership.Activity value,boolean destroyed) {
        CameraCapture previous=OWNERS.pause(value,destroyed);
        if(previous!=null)previous.lifecycleStop();
    }
    static CameraCapture open(Context context,CameraOwnership.Activity activity,BooleanSupplier allowed,
            String id,int width,int height,int fps,Consumer<CameraCapture> joinedCallback) {
        return open(context,activity,allowed,id,width,height,fps,value->{},joinedCallback);
    }
    static CameraCapture open(Context context,CameraOwnership.Activity activity,BooleanSupplier allowed,
            String id,int width,int height,int fps,Consumer<CameraCapture> changedCallback,Consumer<CameraCapture> joinedCallback) {
        return open(context,activity,allowed,id,width,height,fps,changedCallback,joinedCallback,false);
    }
    static CameraCapture open(Context context,CameraOwnership.Activity activity,BooleanSupplier allowed,
            String id,int width,int height,int fps,Consumer<CameraCapture> changedCallback,Consumer<CameraCapture> joinedCallback,boolean diagnostics) {
        if(Looper.myLooper()==Looper.getMainLooper())throw new IllegalStateException("Camera open on UI thread");
        // Allocation/OS work never holds the lifecycle registry lock.
        synchronized(OPEN_LOCK) {
            if(!OWNERS.activityAllowed(activity)||OWNERS.owner()!=null)return null;
            CameraCapture value=new CameraCapture(context,activity,allowed,id,width,height,fps,changedCallback,joinedCallback,diagnostics);
            value.generation=OWNERS.claim(activity,value);
            if(value.generation==0)return null;
            value.begin();return value;
        }
    }
    private final Context context;
    private final CameraOwnership.Activity activity;
    private final BooleanSupplier allowed;
    private final Consumer<CameraCapture> joinedCallback;
    private final Consumer<CameraCapture> changedCallback;
    private final String id;
    private final int width,height,fps;
    private final CameraMailbox mailbox;
    private final boolean diagnostics;
    private final CameraState state=new CameraState();
    private long generation;
    private final HandlerThread events=new HandlerThread("localtake-camera-events");
    private volatile Handler handler;
    private final CountDownLatch closed=new CountDownLatch(1);
    private final Object stopLock=new Object();
    private volatile boolean stopping, joined, readerClosed, deviceClosed;
    private volatile int orientation=-1, timestampSource=-1;
    private volatile boolean explicitCoordinates;
    private volatile CameraCoordinates coordinates;
    // Only the camera event thread touches these OS objects.
    private CameraDevice device;
    private CameraCaptureSession session;
    private ImageReader reader;
    private CaptureRequest repeating;
    private boolean opening, closeRequested;

    private CameraCapture(Context context,CameraOwnership.Activity activity,BooleanSupplier allowed,String id,int width,int height,
            int fps,Consumer<CameraCapture> changedCallback,Consumer<CameraCapture> joinedCallback,boolean diagnostics) {
        CameraInventory.row(id,null);
        if(fps<1||fps>60)throw new IllegalArgumentException("Camera frame rate");
        this.context=Objects.requireNonNull(context);this.activity=activity;
        this.allowed=Objects.requireNonNull(allowed);this.id=id;this.width=width;this.height=height;
        this.fps=fps;this.changedCallback=Objects.requireNonNull(changedCallback);
        this.joinedCallback=Objects.requireNonNull(joinedCallback);mailbox=new CameraMailbox(width,height);
        this.diagnostics=diagnostics;
        if(diagnostics)mailbox.enableDiagnostics();
    }
    private void begin() {
        if(stopping){readerClosed=true;closed.countDown();return;}
        try {
            events.start();handler=new Handler(events.getLooper());
            if(!handler.post(this::open))throw new IllegalStateException("Camera event thread unavailable");
        }catch(RuntimeException failure) {
            requestStop(SESSION);readerClosed=true;closed.countDown();events.quitSafely();
        }
    }
    /** Live captures only, before frames flow: skip instead of overrun. */
    public void liveDropWhenFull() {mailbox.dropWhenFull();}
    /** Refusal sub-reasons, so the room can name the failing fact instead of a
     * bare code 4 (Paul 02.12.: Android camera stayed empty without a reason). */
    public static final int FORMAT_ORIENTATION=41, FORMAT_PLAN=42, FORMAT_TIMEBASE=43, FORMAT_SIZE=44, FORMAT_RATE=45, FORMAT_DURATION=46;
    private void formatStop(String detail) {formatStop(FORMAT,detail);}
    private void formatStop(int reason,String detail) {
        android.util.Log.w("LocalTakeCamera", "Camera "+id+" format refused: "+detail);
        requestStop(reason);
    }
    private boolean authorized() {
        return !stopping&&OWNERS.allowed(generation,this)&&allowed.getAsBoolean()
            &&context.checkSelfPermission(Manifest.permission.CAMERA)==PackageManager.PERMISSION_GRANTED;
    }
    private void requireWorker() {
        if(Looper.myLooper()==Looper.getMainLooper()||Thread.currentThread()==events)
            throw new IllegalStateException("Camera wait on callback thread");
    }
    public long generation() {return generation;}
    public long activityGeneration() {return activity.generation;}
    public boolean prepared() {return state.prepared()&&!stopping;}
    public boolean awaitPrepared(int timeoutMillis) throws InterruptedException {
        requireWorker();
        if(!state.awaitPrepared(timeoutMillis))return false;
        if(!authorized()){requestStop(ACCESS);return false;}
        return true;
    }
    /** Enqueues exactly one repeating request after preparation, never on Resume. */
    public boolean start() {
        requireWorker();
        if(stopping)return false;
        if(!authorized()){requestStop(ACCESS);return false;}
        if(!state.requestStart())return false;
        Handler value=handler;
        if(value==null||!value.post(this::startOnEvents)){requestStop(SESSION);return false;}
        return true;
    }
    public CameraMailbox.Packet awaitFrame(int timeoutMillis) throws InterruptedException {
        requireWorker();
        return mailbox.await(timeoutMillis);
    }
    public CameraMailbox.Packet pollFrame() {requireWorker();return mailbox.poll();}
    public boolean releasePacket(CameraMailbox.Packet packet) {requireWorker();return mailbox.release(packet);}
    public boolean releaseFrame(long sequence) {return mailbox.release(sequence);}
    public int error() {return mailbox.error();}
    public boolean running() {return state.running()&&!stopping;}
    public int sensorOrientation() {return orientation;}
    public int rawWidth() {CameraCoordinates c=coordinates;return c==null?0:c.width;}
    public int rawHeight() {CameraCoordinates c=coordinates;return c==null?0:c.height;}
    public boolean fixedOrientation() {return coordinates!=null;}
    /** Sensor orientations of the physical cameras behind a logical camera, or
     * null when there are none or any of them cannot be read. */
    private static int[] physicalOrientations(CameraManager manager,CameraCharacteristics logical) {
        if(Build.VERSION.SDK_INT<28)return null;
        try {
            java.util.Set<String> ids=logical.getPhysicalCameraIds();
            if(ids==null||ids.isEmpty()||ids.size()>16)return null;
            int[] out=new int[ids.size()];int i=0;
            for(String id:ids) {
                Integer value=manager.getCameraCharacteristics(id).get(CameraCharacteristics.SENSOR_ORIENTATION);
                if(value==null)return null;
                out[i++]=value;
            }
            return out;
        } catch(Exception|Error unreadable) {return null;}
    }
    public boolean untransformed() {return explicitCoordinates;}
    /** This owner only creates default YUV sessions: no custom color space or
     * camera extension/reprocessing. Camera2 documents JFIF-to-RGB as sRGB. */
    public boolean defaultSrgb() {return true;}
    public boolean convertOwnedJfif(java.nio.ByteBuffer owned,java.nio.ByteBuffer transfer) {
        requireWorker();CameraCoordinates c=Objects.requireNonNull(coordinates);
        return NativeCameraCopy.cameraJfif(c.width,c.height,owned,transfer);
    }
    public boolean rotateOwnedNv12(java.nio.ByteBuffer input,java.nio.ByteBuffer output) {
        requireWorker();CameraCoordinates c=Objects.requireNonNull(coordinates);
        return NativeCameraCopy.rotate(c.width,c.height,c.angle,input,output);
    }
    public int timestampSource() {return timestampSource;}
    public static long realtimeNanos() {return SystemClock.elapsedRealtimeNanos();}
    public boolean deviceClosedCallback() {return deviceClosed;}
    public boolean readerClosed() {return readerClosed;}
    public boolean joined() {return joined;}
    long[] diagnostics() {
        if(!joined)throw new IllegalStateException("Camera diagnostics before join");
        return mailbox.diagnostics();
    }
    long[] packingDiagnostics() {
        if(!joined)throw new IllegalStateException("Camera diagnostics before join");
        return mailbox.packingDiagnostics();
    }

    public void stop() {requestStop(0);}
    void lifecycleStop() {requestStop(LIFECYCLE);}
    private void changed() {
        // A missing/broken native listener fails closed. The first-stop fence
        // bounds recursion and no exception escapes into a Camera2 callback.
        try {changedCallback.accept(this);}
        catch(RuntimeException|LinkageError failure){requestStop(NATIVE);}
    }
    private void requestStop(int reason) {
        boolean first=false;
        synchronized(stopLock) {
            if(!stopping){stopping=true;mailbox.close(reason);state.stop();first=true;}
        }
        Handler value=handler;if(value!=null)value.post(this::closeOnEvents);
        if(first)changed();
    }
    /** False leaves this owner retained, with its callback thread available for
     * late onOpened/onClosed. A timeout never means successful device release. */
    public synchronized boolean closeAndJoin(int timeoutMillis) throws InterruptedException {
        requireWorker();
        if(timeoutMillis<1||timeoutMillis>10000)throw new IllegalArgumentException("Camera join budget");
        if(joined)return true;
        stop();long end=System.nanoTime()+timeoutMillis*1000000L;
        if(!closed.await(timeoutMillis,TimeUnit.MILLISECONDS))return false;
        events.quitSafely();long left=end-System.nanoTime();
        if(left>0)events.join(Math.max(1,TimeUnit.NANOSECONDS.toMillis(left)));
        if(events.isAlive())return false;
        joined=true;
        if(!OWNERS.retire(generation,this))throw new IllegalStateException("Camera owner retirement mismatch");
        joinedCallback.accept(this);return true;
    }
    private void open() {
        if(stopping){closeOnEvents();return;}
        if(!authorized()){requestStop(ACCESS);return;}
        if(!NativeCameraCopy.available()){requestStop(NATIVE);return;}
        try {
            CameraManager manager=context.getSystemService(CameraManager.class);
            if(manager==null||!Arrays.asList(manager.getCameraIdList()).contains(id)) {
                requestStop(ACCESS);return;
            }
            CameraCharacteristics c=manager.getCameraCharacteristics(id);
            Integer source=c.get(CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE);
            Integer angle=c.get(CameraCharacteristics.SENSOR_ORIENTATION);
            StreamConfigurationMap map=c.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
            Range<Integer>[] rates=c.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES);
            if(angle==null){formatStop(FORMAT_ORIENTATION,"no sensor orientation");return;}
            CameraCoordinates chosen;
            try {chosen=CameraCoordinates.plan(width,height,angle,c.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES),physicalOrientations(manager,c));}
            catch(IllegalArgumentException failure){formatStop(FORMAT_PLAN,"plan "+width+"x"+height+" at "+angle+": "+failure.getMessage());return;}
            Size size=new Size(chosen.width,chosen.height);
            Size[] sizes=map==null?null:map.getOutputSizes(ImageFormat.YUV_420_888);
            Range<Integer> rate=new Range<>(fps,fps);
            if(source==null||source!=CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE_REALTIME
                    ||angle==null||!(angle==0||angle==90||angle==180||angle==270)
                    ||sizes==null||!Arrays.asList(sizes).contains(size)
                    ||rates==null||!Arrays.asList(rates).contains(rate)
                    ||map.getOutputMinFrameDuration(ImageFormat.YUV_420_888,size)>1000000000L/fps) {
                // Names the failing fact (TASK-0261: a camera stayed empty with only code 4).
                int reason=source==null||source!=CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE_REALTIME?FORMAT_TIMEBASE
                        :angle==null||!(angle==0||angle==90||angle==180||angle==270)?FORMAT_ORIENTATION
                        :sizes==null||!Arrays.asList(sizes).contains(size)?FORMAT_SIZE
                        :rates==null||!Arrays.asList(rates).contains(rate)?FORMAT_RATE:FORMAT_DURATION;
                formatStop(reason,"request "+width+"x"+height+"@"+fps+" raw "+size+" angle "+angle+" source "+source
                        +" sizes "+(sizes==null?"none":Arrays.toString(sizes))+" rates "+(rates==null?"none":Arrays.toString(rates))
                        +" minDuration "+(map==null||sizes==null||!Arrays.asList(sizes).contains(size)?-1:map.getOutputMinFrameDuration(ImageFormat.YUV_420_888,size)));
                return;
            }
            timestampSource=source;orientation=angle;coordinates=chosen;
            if(!authorized()){requestStop(ACCESS);return;}
            opening=true;
            manager.openCamera(id,new CameraDevice.StateCallback() {
                @Override public void onOpened(CameraDevice value) {
                    opening=false;device=value;
                    if(stopping){closeOnEvents();return;}
                    if(!authorized()){requestStop(ACCESS);return;}
                    configure();
                }
                @Override public void onDisconnected(CameraDevice value) {opening=false;device=value;requestStop(DEVICE);}
                @Override public void onError(CameraDevice value,int code) {opening=false;device=value;requestStop(DEVICE);}
                @Override public void onClosed(CameraDevice value) {
                    if(value!=device)return;
                    deviceClosed=true;closeReader();closed.countDown();
                }
            },handler);
        }catch(Exception failure){opening=false;requestStop(ACCESS);}
    }
    @SuppressWarnings("deprecation")
    private void configure() {
        try {
            CameraCoordinates chosen=Objects.requireNonNull(coordinates);
            reader=ImageReader.newInstance(chosen.width,chosen.height,ImageFormat.YUV_420_888,2);
            reader.setOnImageAvailableListener(this::image,handler);
            CameraCaptureSession.StateCallback callback=new CameraCaptureSession.StateCallback() {
                @Override public void onConfigured(CameraCaptureSession value) {
                    if(stopping){value.close();closeOnEvents();return;}
                    if(!authorized()){value.close();requestStop(ACCESS);return;}
                    session=value;
                    try {
                        CaptureRequest.Builder request=device.createCaptureRequest(CameraDevice.TEMPLATE_RECORD);
                        request.addTarget(reader.getSurface());
                        request.set(CaptureRequest.CONTROL_MODE,CaptureRequest.CONTROL_MODE_AUTO);
                        request.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE,new Range<>(fps,fps));
                        if(Build.VERSION.SDK_INT>=33) {
                            // API33 also exposes per-image dataspace. Pin raw
                            // coordinates rather than compatibility auto-rotation.
                            request.set(CaptureRequest.SCALER_ROTATE_AND_CROP,CaptureRequest.SCALER_ROTATE_AND_CROP_NONE);
                            explicitCoordinates=true;
                        }
                        repeating=request.build();if(state.configured())changed();
                    }catch(Exception failure){requestStop(SESSION);}
                }
                @Override public void onConfigureFailed(CameraCaptureSession value) {value.close();if(!stopping)requestStop(SESSION);}
            };
            if(Build.VERSION.SDK_INT>=33) {
                OutputConfiguration output=new OutputConfiguration(reader.getSurface());
                output.setMirrorMode(OutputConfiguration.MIRROR_MODE_NONE);
                output.setTimestampBase(OutputConfiguration.TIMESTAMP_BASE_SENSOR);
                if(Build.VERSION.SDK_INT>=34)output.setReadoutTimestampEnabled(false);
                device.createCaptureSessionByOutputConfigurations(Collections.singletonList(output),callback,handler);
            } else device.createCaptureSession(Collections.singletonList(reader.getSurface()),callback,handler);
        }catch(Exception failure){requestStop(SESSION);}
    }
    private void startOnEvents() {
        if(stopping)return;
        if(!authorized()){requestStop(ACCESS);return;}
        if(!state.starting()||session==null||repeating==null){requestStop(SESSION);return;}
        try {
            session.setRepeatingRequest(repeating,new CameraCaptureSession.CaptureCallback() {
                @Override public void onCaptureFailed(CameraCaptureSession s,CaptureRequest r,CaptureFailure failure) {
                    if(!stopping)requestStop(SESSION);
                }
            },handler);
            // Pause can race the binder call; STOPPED must never become RUNNING.
            state.started();
        }catch(Exception failure){requestStop(SESSION);}
    }
    private void image(ImageReader source) {
        if(stopping)return;
        try(Image image=source.acquireNextImage()) {
            if(image==null)return;
            if(!authorized()){requestStop(ACCESS);return;}
            if(!state.running()){requestStop(SESSION);return;}
            long token=mailbox.beginWrite();
            if(token==CameraMailbox.SKIP)return; // live: picture skipped, Image closes here
            if(token==0){requestStop(mailbox.error());return;}
            long before=System.nanoTime();
            long cpuBefore=diagnostics?android.os.Debug.threadCpuTimeNanos():-1;
            int dataSpace=Build.VERSION.SDK_INT>=33?image.getDataSpace():0;
            CameraCoordinates chosen=Objects.requireNonNull(coordinates);
            long timestamp=CameraFrame.copyNative(image,chosen.width,chosen.height,mailbox.destination());
            long cpuAfter=diagnostics?android.os.Debug.threadCpuTimeNanos():-1;
            long copyNanos=System.nanoTime()-before;
            if(diagnostics)mailbox.recordPacking(token,copyNanos,
                cpuBefore>=0&&cpuAfter>=cpuBefore?cpuAfter-cpuBefore:-1);
            if(!authorized()){requestStop(ACCESS);return;}
            long previous=mailbox.previousTimestamp();
            if(!mailbox.publish(token,timestamp,copyNanos,dataSpace)) {
                // One line at this terminal stop only; names the rejected pair.
                if(mailbox.error()==CameraMailbox.TIMESTAMP)
                    android.util.Log.w("LocalTakeCamera","timestamp "+timestamp+" after "+previous+" seq "+token);
                requestStop(mailbox.error());
            }
            else changed();
        }catch(Exception failure){requestStop(NativeCameraCopy.available()?FORMAT:NATIVE);}
        // requestStop posts close, so every acquired Image closes first.
    }
    private void closeReader() {
        if(reader!=null){reader.close();reader=null;}
        readerClosed=true;
    }
    private void closeOnEvents() {
        if(closeRequested)return;
        if(device==null) {
            if(opening)return;
            closeRequested=true;closeReader();closed.countDown();return;
        }
        closeRequested=true;
        if(session!=null) {
            try {session.stopRepeating();session.abortCaptures();}
            catch(Exception failure){mailbox.close(STOP);}
            session.close();session=null;
        }
        device.close(); // reader stays alive until the exact onClosed callback.
    }
}
