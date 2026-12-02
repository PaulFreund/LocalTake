package org.localtake.studio;
import android.graphics.ImageFormat;
import android.graphics.Rect;
import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.media.MediaFormat;
import android.os.Build;
import java.nio.ByteBuffer;

/** Synchronous receive worker owns all codec calls and one exact output lease.
 * No Surface, devices, callbacks, private thread, network or file access. */
public final class VideoDecoder {
    private final Thread owner=Thread.currentThread();
    private final MediaCodec codec;
    private final int width,height;
    private Output output;
    private long lastToken=-1;
    private boolean started,failed,closed;
    /** Live goes up to the source quality (screens up to 4K); the device's own
     * decoder capabilities decide below. The former 1280x720 bound refused
     * every Full-HD camera and ramped-up browser stream (Paul, 02.12.). */
    private static final int MAX_LONG=3840,MAX_SHORT=2160,ALIGN=64;
    private static boolean outside(int w,int h){return Math.max(w,h)>MAX_LONG+ALIGN||Math.min(w,h)>MAX_SHORT+ALIGN;}
    private VideoDecoder(MediaCodec codec,int width,int height){this.codec=codec;this.width=width;this.height=height;}
    public static VideoDecoder open(int width,int height,byte[] sps,byte[] pps)throws Exception {
        if(width<48||height<48||Math.max(width,height)>MAX_LONG||Math.min(width,height)>MAX_SHORT||(width&1)!=0||(height&1)!=0
                ||sps==null||pps==null||sps.length<4||sps.length>4096||pps.length<1||pps.length>4096
                ||(sps[0]&31)!=7||(sps[1]&255)!=66||(pps[0]&31)!=8)
            throw new IllegalArgumentException("Decoder Baseline format");
        MediaFormat format=MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC,width,height);
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT,MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
        format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE,VideoDecoderInput.MAX_INPUT);
        format.setByteBuffer("csd-0",parameter(sps));format.setByteBuffer("csd-1",parameter(pps));
        if(Build.VERSION.SDK_INT>=30)format.setInteger(MediaFormat.KEY_LOW_LATENCY,1);
        String name=null;MediaCodecInfo[] infos=new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos();
        if(infos.length>256)throw new IllegalStateException("Decoder inventory budget");
        for(MediaCodecInfo info:infos) {
            if(info.isEncoder()||(Build.VERSION.SDK_INT>=29&&!info.isHardwareAccelerated()))continue;
            try{if(info.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC).isFormatSupported(format)){name=info.getName();break;}}
            catch(IllegalArgumentException unsupported){}
        }
        if(name==null||name.length()==0||name.length()>256)throw new IllegalStateException("AVC Image decoder unavailable");
        VideoDecoder result=new VideoDecoder(MediaCodec.createByCodecName(name),width,height);
        try {
            result.codec.configure(format,null,null,0);result.codec.start();result.started=true;return result;
        } catch(Exception|Error error) {
            result.failed=true;
            // Partial opens retain their exact component until actual release.
            while(!result.closed){try{result.close();}catch(Exception|Error cleanup){if(result.closed)break;}if(!result.closed)pause();}
            throw error;
        }
    }
    private static ByteBuffer parameter(byte[] bytes){byte[] framed=new byte[bytes.length+4];framed[3]=1;System.arraycopy(bytes,0,framed,4,bytes.length);return ByteBuffer.wrap(framed);}
    private static void pause(){try{Thread.sleep(100);}catch(InterruptedException ignored){}}
    private void thread(){if(Thread.currentThread()!=owner)throw new IllegalStateException("Decoder worker");}
    private void active(){thread();if(failed||closed)throw new IllegalStateException("Decoder failed/closed");}
    public boolean queue(byte[] avc,long token) {
        active();if(avc==null||avc.length<1||avc.length>VideoDecoderInput.MAX_INPUT||token<0||token<=lastToken)
            throw new IllegalArgumentException("Decoder input/token");
        try {
            // Up to 20 ms: a codec opened for a new keyframe (e.g. after a
            // quality change) may not offer input at once; two immediate
            // refusals ended the picture (TASK-0260, 27.11.).
            int index=codec.dequeueInputBuffer(20000);if(index==MediaCodec.INFO_TRY_AGAIN_LATER)return false;
            if(index<0)throw new IllegalStateException("Decoder input status");
            ByteBuffer destination=codec.getInputBuffer(index);if(destination==null)throw new IllegalStateException("Decoder input memory");
            destination.clear();VideoDecoderInput.copy(destination,avc);
            // Tokens are opaque labels, not RTP/source or playout timestamps.
            codec.queueInputBuffer(index,0,destination.position(),token,0);lastToken=token;return true;
        } catch(Exception|Error error){failed=true;throw error;}
    }
    public static final class Output {
        public final int kind,standard,range,transfer;
        public final long token;
        public final Image image;
        private final int index;
        private Output(int kind,int index,long token,Image image,int standard,int range,int transfer){
            this.kind=kind;this.index=index;this.token=token;this.image=image;this.standard=standard;this.range=range;this.transfer=transfer;
        }
    }
    private void format(MediaFormat format){
        int w=format.getInteger(MediaFormat.KEY_WIDTH),h=format.getInteger(MediaFormat.KEY_HEIGHT);
        if(w<width||h<height||outside(w,h)||(w&1)!=0||(h&1)!=0)throw new IllegalStateException("Decoder changed dimensions");
    }
    private static int color(MediaFormat format,String key){return format.containsKey(key)?format.getInteger(key):0;}
    public Output pollOutput() {
        active();if(output!=null)throw new IllegalStateException("Decoder output lease");
        int acquired=-1;Image image=null;
        try {
            MediaCodec.BufferInfo info=new MediaCodec.BufferInfo();int index=codec.dequeueOutputBuffer(info,0);
            if(index==MediaCodec.INFO_TRY_AGAIN_LATER)return null;
            if(index==MediaCodec.INFO_OUTPUT_FORMAT_CHANGED){format(codec.getOutputFormat());output=new Output(1,-1,0,null,0,0,0);return output;}
            if(index==MediaCodec.INFO_OUTPUT_BUFFERS_CHANGED){output=new Output(1,-1,0,null,0,0,0);return output;}
            if(index<0)throw new IllegalStateException("Decoder output status");
            acquired=index;
            // 4K YUV 4:2:0 with alignment padding is about 12.5 MB; the former
            // 4 MiB bound refused every output above 1080p (Astra 02.12.).
            if(info.size<0||info.size>16*1024*1024||info.offset<0||(info.flags&~MediaCodec.BUFFER_FLAG_KEY_FRAME)!=0)
                throw new IllegalStateException("Decoder output flags/bounds");
            if(info.size==0){int empty=acquired;acquired=-1;codec.releaseOutputBuffer(empty,false);output=new Output(1,-1,0,null,0,0,0);return output;}
            MediaFormat actual=codec.getOutputFormat(index);format(actual);
            image=codec.getOutputImage(index);
            if(image==null||image.getFormat()!=ImageFormat.YUV_420_888||image.getWidth()<width
                    ||image.getHeight()<height||outside(image.getWidth(),image.getHeight()))throw new IllegalStateException("Decoder YUV Image unavailable");
            Rect crop=image.getCropRect();
            if(crop.left<0||crop.top<0||(crop.left&1)!=0||(crop.top&1)!=0||crop.width()!=width||crop.height()!=height
                    ||crop.right>image.getWidth()||crop.bottom>image.getHeight())throw new IllegalStateException("Decoder crop");
            output=new Output(2,index,info.presentationTimeUs,image,color(actual,MediaFormat.KEY_COLOR_STANDARD),
                    color(actual,MediaFormat.KEY_COLOR_RANGE),color(actual,MediaFormat.KEY_COLOR_TRANSFER));
            acquired=-1;image=null;return output;
        } catch(Exception|Error error){
            failed=true;
            if(image!=null)try{image.close();}catch(Exception|Error cleanup){error.addSuppressed(cleanup);}
            if(acquired>=0)try{codec.releaseOutputBuffer(acquired,false);}catch(Exception|Error cleanup){error.addSuppressed(cleanup);}
            throw error;
        }
    }
    public void release(Output exact) {
        thread();if(closed||exact==null||exact!=output)throw new IllegalArgumentException("Exact decoder output");
        output=null;Throwable first=null;
        try{if(exact.image!=null)exact.image.close();}catch(Exception|Error error){first=error;}
        try{if(exact.index>=0)codec.releaseOutputBuffer(exact.index,false);}catch(Exception|Error error){if(first==null)first=error;}
        if(first!=null){failed=true;throw new IllegalStateException("Decoder output release",first);}
    }
    public boolean closed(){thread();return closed;}
    public void close() {
        thread();if(closed)return;Throwable first=null;
        try{if(output!=null)release(output);}catch(Exception|Error error){first=error;}
        try{if(started){codec.stop();started=false;}}catch(Exception|Error error){if(first==null)first=error;}
        try{codec.release();closed=true;}catch(Exception|Error error){if(first==null)first=error;}
        if(first!=null)throw new IllegalStateException("Decoder cleanup",first);
    }
}
