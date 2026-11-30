package org.localtake.studio;

import java.nio.ByteBuffer;

/** Explicit synchronous bounded copy. No Java fallback after a native failure. */
final class NativeCameraCopy {
    private static volatile boolean available=load();
    private static boolean load() {
        try{System.loadLibrary("localtake_camera_copy");return true;}
        catch(LinkageError|SecurityException failure){return false;}
    }
    static boolean available(){return available;}
    static boolean copy(int width,int height,CameraFrame.Plane y,CameraFrame.Plane u,CameraFrame.Plane v,ByteBuffer out) {
        if(!available)throw new IllegalStateException("Native camera copy unavailable");
        try{return nativePack(width,height,y.data,y.row,y.pixel,u.data,u.row,u.pixel,v.data,v.row,v.pixel,out);}
        catch(LinkageError failure){available=false;throw new IllegalStateException("Native camera copy unavailable",failure);}
    }
    private static native boolean nativePack(int width,int height,
        ByteBuffer y,int yRow,int yPixel,ByteBuffer u,int uRow,int uPixel,
        ByteBuffer v,int vRow,int vPixel,ByteBuffer destination);
    static boolean cameraJfif(int width,int height,ByteBuffer owned,ByteBuffer transfer) {
        if(!available)throw new IllegalStateException("Native camera color unavailable");
        // Synchronous only: no field, callback or retained buffer/reference.
        return nativeColor(width,height,owned,transfer);
    }
    private static native boolean nativeColor(int width,int height,ByteBuffer owned,ByteBuffer transfer);
    static boolean rotate(int width,int height,int angle,ByteBuffer input,ByteBuffer output) {
        if(!available)throw new IllegalStateException("Native camera orientation unavailable");
        return nativeRotate(width,height,angle,input,output);
    }
    private static native boolean nativeRotate(int width,int height,int angle,ByteBuffer input,ByteBuffer output);
}
