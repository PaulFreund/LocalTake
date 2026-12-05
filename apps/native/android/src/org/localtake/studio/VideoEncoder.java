package org.localtake.studio;

import android.graphics.ImageFormat;
import android.graphics.Rect;
import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.media.MediaFormat;
import android.os.Build;
import android.os.Bundle;
import java.nio.ByteBuffer;

/** Synchronous worker-owned codec. No devices, files, callbacks or private thread.
 * Input Image planes are written by the Rust owner before exact queue ownership
 * transfer. Output memory is valid only through the exact Output lease.
 * Open returns null only when no encoder supports the exact requested profile;
 * any codec created for that check is released before returning null.
 * Operational/configuration/cleanup failures still throw. No profile fallback. */
public final class VideoEncoder {
    private static final int MAX_PACKET=16*1024*1024, MAX_CONFIG=65536;
    private final Thread owner=Thread.currentThread();
    private final MediaCodec codec;
    private final int width,height,frameBytes;
    private final String name;
    private int inputIndex=-1;
    private Image inputImage;
    private Output output;
    private long lastPts=-1;
    private boolean failed,endSent,endSeen,closed;
    private int inputs,outputs,releases;
    private VideoEncoder(MediaCodec codec,int width,int height,String name) {
        this.codec=codec;this.width=width;this.height=height;this.name=name;
        frameBytes=width*height*3/2;
    }
    public static VideoEncoder open(int width,int height,int fps,int bitrate,String exactName) throws Exception {
        return open(width,height,fps,bitrate,exactName,false,false);
    }
    // The live bounds follow the adaptive steps in live_camera.rs: the encoder
    // rate follows the link and the size steps up (Paul, 25.11.); cameras send
    // 30 fps (03.12.). The old fixed 640x360/15 fps/750 kbit/s guard refused
    // every adapted or recreated live encoder on the Pixel 8 (02./03.12.).
    public static VideoEncoder openLive(int width,int height,int fps,int bitrate,String exactName) throws Exception {
        if(Math.max(width,height)>1920||Math.min(width,height)>1080||fps!=30
                ||bitrate<150000||bitrate>5000000)throw new IllegalArgumentException("Live profile");
        return open(width,height,fps,bitrate,exactName,true,false);
    }
    public static VideoEncoder openScreen(int width,int height,int fps,int bitrate,String exactName) throws Exception {
        return open(width,height,fps,bitrate,exactName,false,true);
    }
    public static VideoEncoder openScreenLive(int width,int height,int fps,int bitrate,String exactName) throws Exception {
        if(Math.max(width,height)>3840||Math.min(width,height)>2160||fps!=15
                ||bitrate<300000||bitrate>16000000)throw new IllegalArgumentException("Screen Live profile");
        return open(width,height,fps,bitrate,exactName,true,true);
    }
    /** Smallest AVC level carrying this picture size and rate (the room admits up to 5.1). */
    static int liveLevel(int width,int height,int fps) {
        long frame=(long)((width+15)/16)*((height+15)/16), rate=frame*fps;
        if(frame<=3600&&rate<=108000)return MediaCodecInfo.CodecProfileLevel.AVCLevel31;
        if(frame<=5120&&rate<=216000)return MediaCodecInfo.CodecProfileLevel.AVCLevel32;
        if(frame<=8192&&rate<=245760)return MediaCodecInfo.CodecProfileLevel.AVCLevel4;
        if(frame<=8704&&rate<=522240)return MediaCodecInfo.CodecProfileLevel.AVCLevel42;
        if(frame<=22080&&rate<=589824)return MediaCodecInfo.CodecProfileLevel.AVCLevel5;
        return MediaCodecInfo.CodecProfileLevel.AVCLevel51;
    }
    private static VideoEncoder open(int width,int height,int fps,int bitrate,String exactName,boolean live,boolean screen) throws Exception {
        // Screen and camera quarter-turns use the same UHD pixel/plane budget;
        // an upright phone camera is portrait (TASK-0260).
        if(width<16||height<16||Math.max(width,height)>3840||Math.min(width,height)>2160
                ||(width&1)!=0||(height&1)!=0
                ||fps<1||fps>60||bitrate<100000||bitrate>100000000)throw new IllegalArgumentException("Encoder format");
        MediaFormat format=MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC,width,height);
        format.setInteger(MediaFormat.KEY_FRAME_RATE,fps);
        format.setInteger(MediaFormat.KEY_BIT_RATE,bitrate);
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT,MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
        format.setInteger(MediaFormat.KEY_PROFILE,MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline);
        // This is a codec hint, never proof: the live Source still admits the
        // actual SPS constraint bits and level <= 5.1 before publishing a frame.
        if(live)format.setInteger(MediaFormat.KEY_LEVEL,liveLevel(width,height,fps));
        format.setInteger(MediaFormat.KEY_BITRATE_MODE,MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR);
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL,2);
        format.setInteger(MediaFormat.KEY_COLOR_STANDARD,MediaFormat.COLOR_STANDARD_BT709);
        format.setInteger(MediaFormat.KEY_COLOR_RANGE,MediaFormat.COLOR_RANGE_LIMITED);
        format.setInteger(MediaFormat.KEY_COLOR_TRANSFER,MediaFormat.COLOR_TRANSFER_SDR_VIDEO);
        if(Build.VERSION.SDK_INT>=29)format.setInteger(MediaFormat.KEY_MAX_B_FRAMES,0);
        String selected=exactName;
        if(selected==null)selected=new MediaCodecList(MediaCodecList.REGULAR_CODECS).findEncoderForFormat(format);
        if(selected==null)return null;
        if(selected.length()==0||selected.length()>256)throw new IllegalArgumentException("Invalid AVC codec name");
        MediaCodec codec=MediaCodec.createByCodecName(selected);
        try {
            MediaCodecInfo info=codec.getCodecInfo();
            if(!info.isEncoder()||!info.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC).isFormatSupported(format)) {
                codec.release();
                return null;
            }
            codec.configure(format,null,null,MediaCodec.CONFIGURE_FLAG_ENCODE);
            MediaFormat actual=codec.getInputFormat();
            require(actual,MediaFormat.KEY_WIDTH,width);require(actual,MediaFormat.KEY_HEIGHT,height);
            require(actual,MediaFormat.KEY_COLOR_FORMAT,MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
            codec.start();
            return new VideoEncoder(codec,width,height,selected);
        } catch(Exception|Error error) {
            try{codec.release();}catch(Exception|Error ignored){}
            throw error;
        }
    }
    private static void require(MediaFormat format,String key,int expected) {
        if(!format.containsKey(key)||format.getInteger(key)!=expected)throw new IllegalStateException("Unconfirmed codec format");
    }
    private void thread(){if(Thread.currentThread()!=owner)throw new IllegalStateException("Encoder worker");}
    private void active(){thread();if(closed||failed)throw new IllegalStateException("Encoder closed/failed");}
    private static void timeout(long us){if(us<0||us>10000)throw new IllegalArgumentException("Codec wait budget");}
    public String codecName(){thread();return name;}
    public void requestKeyFrame(boolean required){
        active();
        try {
            Bundle parameters=new Bundle();
            parameters.putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME,0);
            codec.setParameters(parameters);
        }catch(Exception|Error error){
            if(required)failed=true;
            throw error;
        }
    }
    public int hardwareAccelerated(){active();return Build.VERSION.SDK_INT>=29?(codec.getCodecInfo().isHardwareAccelerated()?1:0):-1;}
    public Image acquireInput(long timeoutUs) {
        active();timeout(timeoutUs);
        if(endSent||inputIndex>=0)throw new IllegalStateException("Input lease");
        try {
            int index=codec.dequeueInputBuffer(timeoutUs);
            if(index==MediaCodec.INFO_TRY_AGAIN_LATER)return null;
            if(index<0)throw new IllegalStateException("Input status");
            inputIndex=index;inputImage=codec.getInputImage(index);
            if(inputImage==null||inputImage.getFormat()!=ImageFormat.YUV_420_888
                    ||inputImage.getWidth()!=width||inputImage.getHeight()!=height
                    ||!inputImage.getCropRect().equals(new Rect(0,0,width,height)))
                throw new IllegalStateException("Writable YUV Image unavailable");
            return inputImage;
        }catch(Exception|Error error){failed=true;throw error;}
    }
    public void queue(Image exact,long ptsUs) {
        active();
        if(exact==null||exact!=inputImage||inputIndex<0||ptsUs<0||ptsUs>9007199254740991L||ptsUs<=lastPts)
            throw new IllegalArgumentException("Exact input/time");
        try {
            int index=inputIndex;
            // No Image/plane reference may be accessed after this transfer.
            inputImage.close();inputImage=null;inputIndex=-1;
            codec.queueInputBuffer(index,0,frameBytes,ptsUs,0);
            lastPts=ptsUs;inputs++;
        }catch(Exception|Error error){failed=true;throw error;}
    }
    public boolean queueEnd(long timeoutUs) {
        active();timeout(timeoutUs);
        if(endSent||inputIndex>=0)throw new IllegalStateException("End/input lease");
        try {
            int index=codec.dequeueInputBuffer(timeoutUs);
            if(index==MediaCodec.INFO_TRY_AGAIN_LATER)return false;
            if(index<0)throw new IllegalStateException("End input status");
            codec.queueInputBuffer(index,0,0,0,MediaCodec.BUFFER_FLAG_END_OF_STREAM);
            endSent=true;return true;
        }catch(Exception|Error error){failed=true;throw error;}
    }
    public static final class Output {
        public final int kind,flags,size;
        public final long ptsUs;
        public final ByteBuffer data;
        public final byte[] configuration;
        private final int index;
        private Output(int kind,int index,int flags,long ptsUs,int size,ByteBuffer data,byte[] configuration){
            this.kind=kind;this.index=index;this.flags=flags;this.ptsUs=ptsUs;this.size=size;this.data=data;this.configuration=configuration;
        }
    }
    private byte[] configuration(MediaFormat format) {
        if(!MediaFormat.MIMETYPE_VIDEO_AVC.equals(format.getString(MediaFormat.KEY_MIME)))throw new IllegalStateException("Output MIME");
        require(format,MediaFormat.KEY_WIDTH,width);require(format,MediaFormat.KEY_HEIGHT,height);
        require(format,MediaFormat.KEY_COLOR_STANDARD,MediaFormat.COLOR_STANDARD_BT709);
        require(format,MediaFormat.KEY_COLOR_RANGE,MediaFormat.COLOR_RANGE_LIMITED);
        require(format,MediaFormat.KEY_COLOR_TRANSFER,MediaFormat.COLOR_TRANSFER_SDR_VIDEO);
        ByteBuffer a=format.getByteBuffer("csd-0"),b=format.getByteBuffer("csd-1");
        int na=a==null?0:a.remaining(),nb=b==null?0:b.remaining();
        if(na>MAX_CONFIG||nb>MAX_CONFIG||na+nb<=0||na+nb>MAX_CONFIG)throw new IllegalStateException("AVC configuration budget");
        byte[] bytes=new byte[na+nb];if(a!=null)a.duplicate().get(bytes,0,na);if(b!=null)b.duplicate().get(bytes,na,nb);return bytes;
    }
    public Output pollOutput(long timeoutUs) {
        active();timeout(timeoutUs);
        if(output!=null||endSeen)throw new IllegalStateException("Output lease/end");
        int acquired=-1;
        try {
            MediaCodec.BufferInfo info=new MediaCodec.BufferInfo();
            int index=codec.dequeueOutputBuffer(info,timeoutUs);
            if(index==MediaCodec.INFO_TRY_AGAIN_LATER)return null;
            if(index==MediaCodec.INFO_OUTPUT_FORMAT_CHANGED){
                output=new Output(1,-1,0,0,0,null,configuration(codec.getOutputFormat()));return output;
            }
            if(index==MediaCodec.INFO_OUTPUT_BUFFERS_CHANGED){output=new Output(0,-1,0,0,0,null,null);return output;}
            if(index<0)throw new IllegalStateException("Output status");
            acquired=index;
            if(info.size<0||info.size>MAX_PACKET||info.offset<0||(info.flags&~7)!=0)
                throw new IllegalStateException("Output bounds/partial frame");
            ByteBuffer data=null;
            if(info.size>0){
                ByteBuffer buffer=codec.getOutputBuffer(index);
                if(buffer==null||(long)info.offset+info.size>buffer.capacity())throw new IllegalStateException("Output range");
                ByteBuffer view=buffer.duplicate();view.clear();view.position(info.offset);view.limit(info.offset+info.size);
                data=view.slice().asReadOnlyBuffer();
            }
            output=new Output(2,index,info.flags,info.presentationTimeUs,info.size,data,null);
            acquired=-1;outputs++;return output;
        }catch(Exception|Error error){
            failed=true;
            if(acquired>=0)try{codec.releaseOutputBuffer(acquired,false);releases++;outputs++;}catch(Exception|Error cleanup){error.addSuppressed(cleanup);}
            throw error;
        }
    }
    public void release(Output exact) {
        thread();
        if(closed||exact==null||exact!=output)throw new IllegalArgumentException("Exact output");
        output=null;
        if(exact.index<0)return;
        try {
            codec.releaseOutputBuffer(exact.index,false);releases++;
            if((exact.flags&MediaCodec.BUFFER_FLAG_END_OF_STREAM)!=0){if(!endSent)throw new IllegalStateException("Unrequested end");endSeen=true;}
        }catch(Exception|Error error){failed=true;throw error;}
    }
    public boolean ended(){thread();return endSeen;}
    public int inputs(){thread();return inputs;}
    public int outputs(){thread();return outputs;}
    public int releases(){thread();return releases;}
    public boolean closed(){thread();return closed;}
    public void close() {
        thread();if(closed)return;
        Throwable first=null;
        try{if(inputImage!=null)inputImage.close();}catch(Exception|Error error){first=error;}
        inputImage=null;inputIndex=-1;
        try{if(output!=null&&output.index>=0){codec.releaseOutputBuffer(output.index,false);releases++;}}
        catch(Exception|Error error){if(first==null)first=error;}
        output=null;
        try{codec.stop();}catch(Exception|Error error){if(first==null)first=error;}
        try{codec.release();closed=true;}catch(Exception|Error error){if(first==null)first=error;}
        if(first!=null)throw new IllegalStateException("Encoder cleanup",first);
    }
}
