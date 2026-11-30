package org.localtake.studio;

import android.app.NativeActivity;
import android.Manifest;
import android.content.pm.PackageManager;
import android.content.pm.ApplicationInfo;
import android.content.Intent;
import android.content.res.Configuration;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.View;
import android.view.WindowInsetsController;

/** Narrow OS window/permission/inventory bridge and explicit camera owner slot. */
public final class LocalTakeActivity extends NativeActivity {
    private static final int MICROPHONE_REQUEST = 15501;
    private final Object permissionLock = new Object();
    private final CameraPermission cameraPermission = new CameraPermission();
    private final ScreenConsent screenConsent = new ScreenConsent(this);
    private final MicrophoneActivity microphoneActivity = new MicrophoneActivity();
    private volatile boolean microphonePending;
    private volatile boolean microphoneDenied;
    private volatile boolean activityResumed;
    private volatile boolean activityDestroyed;
    boolean storageResumed() { return activityResumed&&!activityDestroyed; }
    public int localTakeScreenStatus(long token) { return screenConsent.status(token); }
    public long localTakeRequestScreen() {
        synchronized(permissionLock) {
            if(microphonePending||cameraPermission.pending())return 0;
            return screenConsent.request();
        }
    }
    public long localTakeScreenToken() { return screenConsent.token(); }
    public ScreenCapture localTakeOpenScreen(long expectedToken) { return screenConsent.claim(expectedToken); }
    public void localTakeCancelScreen(long token) { screenConsent.cancel(token); }
    private final CameraOwnership.Activity cameraActivity = CameraCapture.activityCreated();
    public VideoEncoder localTakeOpenVideoEncoder(int width,int height,int fps,int bitrate,String exactName) throws Exception {
        if(!storageResumed())throw new IllegalStateException("Activity unavailable");
        return VideoEncoder.open(width,height,fps,bitrate,exactName);
    }
    public VideoEncoder localTakeOpenLiveVideoEncoder(int width,int height,int fps,int bitrate,String exactName) throws Exception {
        if(!storageResumed())throw new IllegalStateException("Activity unavailable");
        return VideoEncoder.openLive(width,height,fps,bitrate,exactName);
    }
    public VideoEncoder localTakeOpenScreenVideoEncoder(int width,int height,int fps,int bitrate,String exactName) throws Exception {
        if(!storageResumed())throw new IllegalStateException("Activity unavailable");
        return VideoEncoder.openScreen(width,height,fps,bitrate,exactName);
    }
    public VideoEncoder localTakeOpenScreenLiveVideoEncoder(int width,int height,int fps,int bitrate,String exactName) throws Exception {
        if(!storageResumed())throw new IllegalStateException("Activity unavailable");
        return VideoEncoder.openScreenLive(width,height,fps,bitrate,exactName);
    }
    public VideoDecoder localTakeOpenVideoDecoder(int width,int height,byte[] sps,byte[] pps) throws Exception {
        if(!storageResumed())throw new IllegalStateException("Activity unavailable");
        return VideoDecoder.open(width,height,sps,pps);
    }
    public CameraCapture localTakeOpenCamera(String id,int width,int height,int fps) {
        if(!storageResumed()||cameraPermissionStatus()!=2)return null;
        return CameraCapture.open(this,cameraActivity,this::storageResumed,id,width,height,fps,closed -> {});
    }
    public long localTakeCameraActivityGeneration() { return cameraActivity.generation; }
    private static native void localTakeCameraChanged(long wake,long activity,long capture);
    public CameraCapture localTakeOpenCamera(String id,int width,int height,int fps,long wake) {
        if(wake<=0||!storageResumed()||cameraPermissionStatus()!=2)return null;
        return CameraCapture.open(this,cameraActivity,this::storageResumed,id,width,height,fps,
            value -> localTakeCameraChanged(wake,value.activityGeneration(),value.generation()),closed -> {});
    }
    public String localTakePrivateDirectory(int kind) { return DocumentExport.directory(this,kind).getAbsolutePath(); }
    public String[] localTakeDocumentState() { return DocumentExport.get(this).state(); }
    public boolean localTakeSaveDocument(String source) { return DocumentExport.get(this).save(this,source); }
    public boolean localTakeResumeDocument() { return DocumentExport.get(this).resume(this); }
    public boolean localTakeForgetDocument() { return DocumentExport.get(this).forget(this); }
    public void localTakeCancelDocument() { DocumentExport.get(this).cancel(this); }
    public void localTakeCloseDocument() { DocumentExport.get(this).shutdown(this); }

    @Override protected void onActivityResult(int requestCode,int resultCode,Intent result) {
        if(screenConsent.result(requestCode,resultCode,result))return;
        if(!DocumentExport.get(this).result(this,requestCode,resultCode,result))super.onActivityResult(requestCode,resultCode,result);
    }
    private final Object focusLock = new Object();
    private AudioFocusRequest playbackFocus;
    private AudioManager playbackManager;
    private long playbackToken;

    // Explicit RegisterNatives from the loaded Rust owner precedes requests.
    private static native void localTakeAudioFocusChanged(long token, int change);

    public boolean localTakeRequestAudioFocus(long token) {
        synchronized (focusLock) {
            if (token <= 0 || activityDestroyed || !activityResumed
                    || playbackFocus != null) return false;
            AudioManager manager = (AudioManager) getSystemService(AUDIO_SERVICE);
            if (manager == null) return false;
            AudioFocusRequest request = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                    .setAcceptsDelayedFocusGain(false)
                    .setWillPauseWhenDucked(true)
                    .setOnAudioFocusChangeListener(change -> {
                        synchronized (focusLock) {
                            if (playbackToken != token || playbackFocus == null) return;
                        }
                        // No device calls; Rust also fences the token/revision.
                        focusDiagnostic("change token=" + token + " change=" + change);
                        localTakeAudioFocusChanged(token, change);
                    }, new Handler(Looper.getMainLooper())).build();
            playbackToken = token;
            playbackFocus = request;
            playbackManager = manager;
            try {
                int result = manager.requestAudioFocus(request);
                focusDiagnostic("request token=" + token + " result=" + result);
                return result == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            } catch (RuntimeException failure) {
                // The owner still abandons this exact request on failure.
                return false;
            }
        }
    }

    public void localTakeAbandonAudioFocus(long token) {
        synchronized (focusLock) {
            if (playbackToken != token || playbackFocus == null) return;
            try {
                int result = playbackManager.abandonAudioFocusRequest(playbackFocus);
                focusDiagnostic("abandon token=" + token + " result=" + result);
            } finally {
                playbackToken = 0;
                playbackFocus = null;
                playbackManager = null;
            }
        }
    }

    private void stopPlaybackForLifecycle() {
        long token;
        synchronized (focusLock) { token = playbackToken; }
        if (token != 0) {
            focusDiagnostic("lifecycle token=" + token);
            localTakeAudioFocusChanged(token, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT);
        }
        // Abandon follows actual native close, never this UI callback.
    }

    private void focusDiagnostic(String message) {
        if ((getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0)
            Log.w("LocalTakeAudio", "focus " + message);
    }

    // 0 required, 1 pending, 2 granted, 3 declined, 4 unavailable. Always recheck
    // the actual OS grant: a remembered response is never capture authority.
    public int microphonePermissionStatus() {
        if (activityDestroyed) return 4;
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                == PackageManager.PERMISSION_GRANTED) return 2;
        return microphonePending ? 1 : microphoneDenied ? 3 : 0;
    }

    // Permission UI and capture admission are distinct. Even the app's own
    // translucent system picker stops microphone acquisition while paused.
    public long localTakeMicrophoneCaptureEpoch() {
        return microphoneActivity.current(microphonePermissionStatus() == 2);
    }

    public void requestMicrophonePermission() {
        synchronized (permissionLock) {
            if (activityDestroyed || !activityResumed || microphonePending || cameraPermission.pending() || screenConsent.pending()
                    || microphonePermissionStatus() == 2) return;
            microphonePending = true;
        }
        runOnUiThread(() -> {
            synchronized (permissionLock) {
                if (activityDestroyed || !activityResumed) {
                    microphonePending = false;
                    return;
                }
                try {
                    requestPermissions(new String[] { Manifest.permission.RECORD_AUDIO },
                            MICROPHONE_REQUEST);
                } catch (RuntimeException failure) {
                    microphonePending = false;
                    microphoneDenied = true;
                }
            }
        });
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions,
            int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        synchronized (permissionLock) {
            cameraPermission.result(requestCode,
                    permissions != null && permissions.length == 1
                        && Manifest.permission.CAMERA.equals(permissions[0])
                        && grantResults != null && grantResults.length == 1,
                    grantResults != null && grantResults.length == 1
                        && grantResults[0] == PackageManager.PERMISSION_GRANTED);
        }
        if (requestCode == MICROPHONE_REQUEST) {
            synchronized (permissionLock) {
                microphonePending = false;
                microphoneDenied = permissions.length != 1 || grantResults.length != 1
                        || !Manifest.permission.RECORD_AUDIO.equals(permissions[0])
                        || grantResults[0] != PackageManager.PERMISSION_GRANTED;
            }
        }
    }

    /** Sensor orientation (0/90/180/270) of a listed camera, or -1. Metadata only:
     * it decides whether the upright picture is portrait (TASK-0260). */
    public int cameraSensorOrientation(String id) {
        try {
            android.hardware.camera2.CameraManager manager =
                    getSystemService(android.hardware.camera2.CameraManager.class);
            if (manager == null || id == null) return -1;
            Integer angle = manager.getCameraCharacteristics(id)
                    .get(android.hardware.camera2.CameraCharacteristics.SENSOR_ORIENTATION);
            return angle == null ? -1 : angle;
        } catch (Exception failure) {
            return -1;
        }
    }

    public int cameraPermissionStatus() {
        synchronized (permissionLock) {
            if (activityDestroyed) return 4;
            return cameraPermission.status(checkSelfPermission(Manifest.permission.CAMERA)
                    == PackageManager.PERMISSION_GRANTED);
        }
    }

    public void requestCameraPermission() {
        final int code;
        synchronized (permissionLock) {
            if (activityDestroyed) return;
            code = cameraPermission.begin(activityResumed, microphonePending || screenConsent.pending(),
                    checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED);
            if (code == 0) return;
        }
        runOnUiThread(() -> {
            synchronized (permissionLock) {
                if (!cameraPermission.current(code)) return;
                if (activityDestroyed || !activityResumed
                        || checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                    cameraPermission.cancelQueued(code);
                    return;
                }
                try {
                    requestPermissions(new String[] { Manifest.permission.CAMERA }, code);
                } catch (RuntimeException failure) {
                    cameraPermission.failed(code);
                }
            }
        });
    }

    // Read-only inventory; availability is not the route of an active stream.
    public String[] localTakeAudioInputs() {
        if (activityDestroyed) throw new IllegalStateException("Activity destroyed");
        return AudioInventory.inputs(this);
    }

    public String[] localTakeAudioOutputs() {
        if (activityDestroyed) throw new IllegalStateException("Activity destroyed");
        return AudioInventory.outputs(this);
    }

    public String[] localTakeCameras() throws android.hardware.camera2.CameraAccessException {
        if (activityDestroyed) throw new IllegalStateException("Activity destroyed");
        return CameraInventory.query(this);
    }

    @Override
    public void onResume() {
        super.onResume();
        activityResumed = true;
        microphoneActivity.resumed();
        screenConsent.resumed();
        CameraCapture.activityResumed(cameraActivity);
    }

    @Override
    public void onPause() {
        activityResumed = false;
        microphoneActivity.paused();
        screenConsent.paused();
        CameraCapture.activityPaused(cameraActivity,false);
        DocumentExport.get(this).cancel(this,false);
        stopPlaybackForLifecycle();
        super.onPause();
    }

    @Override
    public void onDestroy() {
        activityDestroyed = true;
        microphoneActivity.destroyed();
        screenConsent.destroyed();
        CameraCapture.activityPaused(cameraActivity,true);
        synchronized (permissionLock) { cameraPermission.close(); }
        DocumentExport.get(this).cancel(this,true);
        microphonePending = false;
        stopPlaybackForLifecycle();
        super.onDestroy();
    }

    @Override
    public void onCreate(Bundle savedState) {
        super.onCreate(savedState);
        setVolumeControlStream(AudioManager.STREAM_MUSIC);
        applySystemBars();
        // A recreated Activity sees its original Intent again; apply it once.
        if (savedState == null) acceptLink(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        acceptLink(intent);
    }

    // Invitation link from an App Link (manifest: https://record.lvl3.org/join).
    // Native reads it once on resume and only fills the join form.
    private volatile String pendingLink;
    private void acceptLink(Intent intent) {
        if (intent == null || !Intent.ACTION_VIEW.equals(intent.getAction())) return;
        android.net.Uri uri = intent.getData();
        if (uri == null || !"https".equals(uri.getScheme()) || !"/join".equals(uri.getPath())) return;
        String link = uri.toString();
        if (link.length() <= 16384) pendingLink = link;
    }
    public String localTakeTakeLink() { String link = pendingLink; pendingLink = null; return link; }

    @Override
    public void onConfigurationChanged(Configuration configuration) {
        super.onConfigurationChanged(configuration);
        applySystemBars();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) applySystemBars();
    }

    // Activity callbacks run on the Android UI thread. Keep unrelated window
    // flags, inset delivery, keyboard handling and Slint's back callback intact.
    @SuppressWarnings("deprecation")
    private void applySystemBars() {
        boolean light = (getResources().getConfiguration().uiMode
                & Configuration.UI_MODE_NIGHT_MASK) != Configuration.UI_MODE_NIGHT_YES;
        View decor = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getInsetsController();
            if (controller != null) {
                int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                        | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                controller.setSystemBarsAppearance(light ? mask : 0, mask);
            }
        } else {
            int mask = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR
                    | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            int flags = decor.getSystemUiVisibility() & ~mask;
            decor.setSystemUiVisibility(light ? flags | mask : flags);
        }
    }
}
