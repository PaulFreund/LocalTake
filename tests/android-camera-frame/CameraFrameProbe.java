package org.localtake.studio;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.graphics.ImageFormat;
import android.graphics.Rect;
import android.hardware.camera2.*;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.os.*;
import android.util.AtomicFile;
import android.util.Size;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Collections;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Test only. Host must first verify the owned AVD uses emulated/emulated,
 * never webcam. One explicit camera, four frames, no raw media files/network.
 * The actual product CameraFrame handles every copied Image. */
public final class CameraFrameProbe extends Activity {
    private static final int WIDTH=1280, HEIGHT=720, FRAMES=4;
    private volatile Case active;
    private volatile boolean finished;
    private boolean started;
    private String id, camera;
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        id=getIntent().getStringExtra("id");camera=getIntent().getStringExtra("camera");
        if(id==null||!id.matches("[0-9a-f-]{36}")||!("0".equals(camera)||"1".equals(camera))
                ||!"ranchu".equals(Build.HARDWARE)||!Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/")
                ||checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED
                ||new File(getFilesDir(),id+".json").exists()) {finished=true;finish();}
    }
    @Override public void onResume() {
        super.onResume();if(started||finished)return;started=true;
        new Thread(this::run,"localtake-camera-frame-probe").start();
    }
    @Override public void onPause(){cancel();super.onPause();}
    @Override public void onDestroy(){cancel();super.onDestroy();}
    private void cancel(){Case c=active;if(!finished&&c!=null)c.handler.post(()->c.fail("ActivityPaused"));}

    private void run() {
        HandlerThread events=new HandlerThread("localtake-camera-probe-events");events.start();
        Case c=new Case(new Handler(events.getLooper()));active=c;
        c.handler.post(c::open);
        try {
            if(!c.done.await(20,TimeUnit.SECONDS)){
                c.handler.post(()->c.fail("FrameTimeout"));
                if(!c.done.await(5,TimeUnit.SECONDS))c.error="CloseNotConfirmed";
            }
            events.quitSafely();events.join(5000);
            c.threadJoined=!events.isAlive();
            if(!c.threadJoined)c.error="ThreadNotJoined";
        } catch(InterruptedException failure){Thread.currentThread().interrupt();c.error="Interrupted";}
        try {
            JSONObject out=new JSONObject().put("id",id).put("phase",c.error==null&&c.deviceClosed&&c.readerClosed&&c.threadJoined&&c.frames.length()==FRAMES?"succeeded":"failed")
                .put("kind",c.error==null?JSONObject.NULL:c.error).put("pid",android.os.Process.myPid())
                .put("width",WIDTH).put("height",HEIGHT).put("frameCount",c.frames.length()).put("frames",c.frames)
                .put("timestampSource",c.timestampSource).put("sensorOrientation",c.orientation)
                .put("deviceClosedCallback",c.deviceClosed).put("readerClosed",c.readerClosed).put("eventsThreadJoined",c.threadJoined)
                .put("croppedFrameRefusedBeforeWrite",c.cropRefused).put("rawMediaSaved",false).put("clockCorrelationClaimed",false)
                .put("nv12DestinationBuffers",1).put("imageReaderMaxImages",2);
            AtomicFile file=new AtomicFile(new File(getFilesDir(),id+".json"));FileOutputStream stream=null;
            try{stream=file.startWrite();stream.write(out.toString().getBytes(StandardCharsets.UTF_8));stream.getFD().sync();file.finishWrite(stream);}
            catch(Exception failure){if(stream!=null)file.failWrite(stream);}
        }catch(Exception ignored){}
        finished=true;active=null;runOnUiThread(this::finish);
    }

    private final class Case {
        final Handler handler;
        final CountDownLatch done=new CountDownLatch(1);
        final JSONArray frames=new JSONArray();
        final byte[] nv12=new byte[CameraFrame.bytes(WIDTH,HEIGHT)];
        volatile String error;
        CameraDevice device;CameraCaptureSession session;ImageReader reader;
        boolean stopping, closeRequested, opening, deviceClosed, readerClosed, threadJoined, cropRefused;
        int timestampSource=-1,orientation=-1;
        long previousTimestamp;
        Case(Handler handler){this.handler=handler;}
        void open(){
            try{
                CameraManager manager=getSystemService(CameraManager.class);
                if(manager==null||!Arrays.asList(manager.getCameraIdList()).contains(camera))throw new IllegalStateException();
                CameraCharacteristics characteristics=manager.getCameraCharacteristics(camera);
                Integer source=characteristics.get(CameraCharacteristics.SENSOR_INFO_TIMESTAMP_SOURCE),angle=characteristics.get(CameraCharacteristics.SENSOR_ORIENTATION);
                timestampSource=source==null?-1:source;orientation=angle==null?-1:angle;
                StreamConfigurationMap map=characteristics.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
                if(map==null||!Arrays.asList(map.getOutputSizes(ImageFormat.YUV_420_888)).contains(new Size(WIDTH,HEIGHT)))throw new IllegalStateException();
                opening=true;manager.openCamera(camera,new CameraDevice.StateCallback(){
                    @Override public void onOpened(CameraDevice value){opening=false;device=value;if(stopping){close();return;}configure();}
                    @Override public void onDisconnected(CameraDevice value){opening=false;device=value;fail("Disconnected");}
                    @Override public void onError(CameraDevice value,int code){opening=false;device=value;fail("DeviceError");}
                    @Override public void onClosed(CameraDevice value){
                        if(value!=device)return;deviceClosed=true;
                        if(reader!=null){reader.close();readerClosed=true;}else readerClosed=true;
                        done.countDown();
                    }
                },handler);
            }catch(Exception failure){opening=false;fail(failure.getClass().getSimpleName());}
        }
        void configure(){
            try{
                reader=ImageReader.newInstance(WIDTH,HEIGHT,ImageFormat.YUV_420_888,2);
                reader.setOnImageAvailableListener(this::image,handler);
                device.createCaptureSession(Collections.singletonList(reader.getSurface()),new CameraCaptureSession.StateCallback(){
                    @Override public void onConfigured(CameraCaptureSession value){
                        if(stopping){value.close();return;}session=value;
                        try{
                            CaptureRequest.Builder request=device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
                            request.addTarget(reader.getSurface());request.set(CaptureRequest.CONTROL_MODE,CaptureRequest.CONTROL_MODE_AUTO);
                            session.setRepeatingRequest(request.build(),new CameraCaptureSession.CaptureCallback(){
                                @Override public void onCaptureFailed(CameraCaptureSession s,CaptureRequest request,CaptureFailure failure){if(!stopping)fail("CaptureFailed");}
                            },handler);
                        }catch(Exception failure){fail(failure.getClass().getSimpleName());}
                    }
                    @Override public void onConfigureFailed(CameraCaptureSession value){value.close();fail("ConfigureFailed");}
                },handler);
            }catch(Exception failure){fail(failure.getClass().getSimpleName());}
        }
        void image(ImageReader source){
            if(stopping)return;
            try(Image image=source.acquireNextImage()){
                if(image==null)return;
                if(frames.length()==0){
                    Rect original=image.getCropRect();Arrays.fill(nv12,(byte)0x55);image.setCropRect(new Rect(0,0,WIDTH-2,HEIGHT));
                    try{CameraFrame.copy(image,WIDTH,HEIGHT,nv12);throw new IllegalStateException("CropAccepted");}
                    catch(IllegalArgumentException expected){for(byte b:nv12)if(b!=(byte)0x55)throw new IllegalStateException("InvalidWrite");cropRefused=true;}
                    finally{image.setCropRect(original);}
                }
                long timestamp=CameraFrame.copy(image,WIDTH,HEIGHT,nv12);
                if(timestamp!=image.getTimestamp()||timestamp<=previousTimestamp)throw new IllegalStateException("TimestampNotPreserved");previousTimestamp=timestamp;
                Image.Plane[] planes=image.getPlanes();
                // A few actual corner samples verify that the wrapper used the
                // SDK planes, without persisting pixel values or a second copy.
                int y0=planes[0].getBuffer().position(),u0=planes[1].getBuffer().position(),v0=planes[2].getBuffer().position();
                if(nv12[0]!=planes[0].getBuffer().get(y0)||nv12[WIDTH*HEIGHT]!=planes[1].getBuffer().get(u0)||nv12[WIDTH*HEIGHT+1]!=planes[2].getBuffer().get(v0))throw new IllegalStateException("SampleMismatch");
                if(nv12[nv12.length-1]!=planes[2].getBuffer().get(v0+(HEIGHT/2-1)*planes[2].getRowStride()+(WIDTH/2-1)*planes[2].getPixelStride()))throw new IllegalStateException("LastSampleMismatch");
                byte[] digest=MessageDigest.getInstance("SHA-256").digest(nv12);StringBuilder hex=new StringBuilder();for(byte b:digest)hex.append(String.format(java.util.Locale.ROOT,"%02x",b&255));
                JSONArray strides=new JSONArray();for(Image.Plane plane:planes)strides.put(new JSONArray().put(plane.getRowStride()).put(plane.getPixelStride()));
                frames.put(new JSONObject().put("timestampNanos",timestamp).put("nv12Bytes",nv12.length).put("sha256",hex.toString()).put("strides",strides).put("sdkCornerSamplesMatch",true));
                if(frames.length()==FRAMES)stopping=true;
            }catch(Exception failure){if(error==null)error=failure.getClass().getSimpleName();stopping=true;}
            // No Image remains acquired when session/device closing begins.
            if(stopping)close();
        }
        void fail(String kind){if(error==null)error=kind;stopping=true;close();}
        void close(){
            if(closeRequested)return;
            if(device==null){if(!opening){closeRequested=true;deviceClosed=true;if(reader!=null)reader.close();readerClosed=true;done.countDown();}return;}
            closeRequested=true;
            if(session!=null){try{session.stopRepeating();session.abortCaptures();}catch(Exception failure){if(error==null)error="StopFailed";}session.close();}
            device.close();
        }
    }
}
