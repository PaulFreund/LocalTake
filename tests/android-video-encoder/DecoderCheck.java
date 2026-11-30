package org.localtake.studio;
import android.graphics.ImageFormat;
import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import android.media.MediaExtractor;
import android.os.SystemClock;
import java.nio.ByteBuffer;
/** Independent test-only AVC-length parsing and real MediaCodec decode. */
final class DecoderCheck {
    static int stored(String path)throws Exception{
        return stored(path,new long[]{0,16667,66667,100000});
    }
    static int stored(String path,long[] pts)throws Exception{
        return stored(path,pts,new boolean[4]);
    }
    static int stored(String path,long[] pts,boolean[] cameraJfif)throws Exception{
        return stored(path,pts,cameraJfif,0);
    }
    static int stored(String path,long[] pts,boolean[] cameraJfif,int rotation)throws Exception{
        return stored(path,pts,cameraJfif,rotation,-1);
    }
    /** Only the two bounded Source graph cases repeat the four known colors. */
    static int storedCycles(String path,int first,int count)throws Exception{
        if(first<0||count<1||first>=40||count>40-first)throw new IllegalArgumentException("Stored cycle count");
        long[] pts=new long[count];for(int i=0;i<count;i++)pts[i]=i*100000L;
        return stored(path,pts,new boolean[count],0,first);
    }
    private static int stored(String path,long[] pts,boolean[] cameraJfif,int rotation,int cycleOffset)throws Exception{
        if(pts==null||pts.length<1||(cycleOffset<0&&pts.length>4)||(cycleOffset>=0&&(cycleOffset>=40||pts.length>40-cycleOffset)))throw new IllegalArgumentException("Stored times");
        final int count=pts.length;
        if(cameraJfif==null||cameraJfif.length!=count)throw new IllegalArgumentException("Stored colors");
        if(rotation!=0&&rotation!=90&&rotation!=180&&rotation!=270)throw new IllegalArgumentException("Stored orientation");
        MediaExtractor extractor=new MediaExtractor();MediaCodec codec=null;boolean started=false;
        int input=0,decoded=0;boolean endSent=false,endSeen=false;
        try{
            extractor.setDataSource(path);if(extractor.getTrackCount()!=1)throw new IllegalStateException("Stored track count");
            MediaFormat format=extractor.getTrackFormat(0);
            if(!MediaFormat.MIMETYPE_VIDEO_AVC.equals(format.getString(MediaFormat.KEY_MIME))||format.getInteger(MediaFormat.KEY_WIDTH)!=1280||format.getInteger(MediaFormat.KEY_HEIGHT)!=720)throw new IllegalStateException("Stored format");
            format.setInteger(MediaFormat.KEY_COLOR_FORMAT,MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
            extractor.selectTrack(0);codec=MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);codec.configure(format,null,null,0);codec.start();started=true;
            long deadline=SystemClock.elapsedRealtime()+15000;
            while(!endSeen){
                if(SystemClock.elapsedRealtime()>deadline)throw new IllegalStateException("Stored decode deadline");
                if(!endSent){int index=codec.dequeueInputBuffer(0);if(index>=0){
                    long time=extractor.getSampleTime();
                    if(time<0){if(input!=count)throw new IllegalStateException("Stored missing input");codec.queueInputBuffer(index,0,0,0,MediaCodec.BUFFER_FLAG_END_OF_STREAM);endSent=true;}
                    else{if(input>=count||time!=pts[input]||(input==0&&(extractor.getSampleFlags()&MediaExtractor.SAMPLE_FLAG_SYNC)==0))throw new IllegalStateException("Stored input time/key");
                        ByteBuffer dst=codec.getInputBuffer(index);if(dst==null)throw new IllegalStateException("Stored input");dst.clear();int size=extractor.readSampleData(dst,0);if(size<=0||size>65536)throw new IllegalStateException("Stored sample budget");codec.queueInputBuffer(index,0,size,time,0);input++;extractor.advance();}
                }}
                MediaCodec.BufferInfo info=new MediaCodec.BufferInfo();int index=codec.dequeueOutputBuffer(info,10000);
                if(index>=0){try{
                    if(info.size>0){if(decoded>=count||info.presentationTimeUs!=pts[decoded])throw new IllegalStateException("Stored output time/order");Image image=codec.getOutputImage(index);if(image==null)throw new IllegalStateException("Stored decoded image");try{check(image,cycleOffset>=0?(cycleOffset+decoded)%4:decoded,cameraJfif[decoded],rotation);}finally{image.close();}decoded++;}
                    if((info.flags&MediaCodec.BUFFER_FLAG_END_OF_STREAM)!=0)endSeen=true;
                }finally{codec.releaseOutputBuffer(index,false);}}
                else if(index!=MediaCodec.INFO_TRY_AGAIN_LATER&&index!=MediaCodec.INFO_OUTPUT_FORMAT_CHANGED&&index!=MediaCodec.INFO_OUTPUT_BUFFERS_CHANGED)throw new IllegalStateException("Stored output status");
            }
            if(decoded!=count)throw new IllegalStateException("Stored missing output");return decoded;
        }finally{try{if(codec!=null){try{if(started)codec.stop();}finally{codec.release();}}}finally{extractor.release();}}
    }
    static int run(byte[] avcc,byte[][] packets,long[] pts)throws Exception{
        if(avcc==null||avcc.length<11||avcc.length>65536||packets.length!=4||pts.length!=4)throw new IllegalArgumentException("Decode fixture budget");
        ByteBuffer config=ByteBuffer.wrap(avcc);
        if((config.get()&255)!=1||(config.get()&255)!=66)throw new IllegalArgumentException("AVC baseline");
        config.get();config.get();if((config.get()&3)!=3||(config.get()&31)!=1)throw new IllegalArgumentException("AVC lengths/SPS");
        int ns=config.getShort()&65535;if(ns<4||ns>config.remaining())throw new IllegalArgumentException("SPS bounds");byte[] sps=new byte[ns+4];sps[3]=1;config.get(sps,4,ns);
        if((config.get()&255)!=1)throw new IllegalArgumentException("PPS count");int np=config.getShort()&65535;if(np==0||np!=config.remaining())throw new IllegalArgumentException("PPS bounds");byte[] pps=new byte[np+4];pps[3]=1;config.get(pps,4,np);
        MediaFormat format=MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC,1280,720);
        format.setByteBuffer("csd-0",ByteBuffer.wrap(sps));format.setByteBuffer("csd-1",ByteBuffer.wrap(pps));
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT,MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
        MediaCodec codec=MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);
        boolean started=false;int input=0,decoded=0;boolean endSent=false,endSeen=false;
        try{
            codec.configure(format,null,null,0);codec.start();started=true;
            long deadline=SystemClock.elapsedRealtime()+15000;
            while(!endSeen){
                if(SystemClock.elapsedRealtime()>deadline)throw new IllegalStateException("Decode deadline");
                if(!endSent){int index=codec.dequeueInputBuffer(0);if(index>=0){
                    if(input==packets.length){codec.queueInputBuffer(index,0,0,0,MediaCodec.BUFFER_FLAG_END_OF_STREAM);endSent=true;}
                    else{byte[] bytes=packets[input];ByteBuffer dst=codec.getInputBuffer(index);if(dst==null)throw new IllegalStateException("Decode input");if(input==0)android.util.Log.i("EncoderProbe","Decoder input byte order: "+dst.order());dst.clear();annexB(dst,bytes);codec.queueInputBuffer(index,0,dst.position(),pts[input],0);input++;}
                }}
                MediaCodec.BufferInfo info=new MediaCodec.BufferInfo();int index=codec.dequeueOutputBuffer(info,10000);
                if(index>=0){try{
                    if(info.size>0){if(decoded>=4||info.presentationTimeUs!=pts[decoded])throw new IllegalStateException("Decoded PTS/order");Image image=codec.getOutputImage(index);if(image==null)throw new IllegalStateException("Decoded image");try{check(image,decoded);}finally{image.close();}decoded++;}
                    if((info.flags&MediaCodec.BUFFER_FLAG_END_OF_STREAM)!=0)endSeen=true;
                }finally{codec.releaseOutputBuffer(index,false);}}
                else if(index!=MediaCodec.INFO_TRY_AGAIN_LATER&&index!=MediaCodec.INFO_OUTPUT_FORMAT_CHANGED&&index!=MediaCodec.INFO_OUTPUT_BUFFERS_CHANGED)throw new IllegalStateException("Decode output status");
            }
            if(decoded!=4||input!=4)throw new IllegalStateException("Missing decoded frame: "+decoded+" from "+input);return decoded;
        }finally{try{if(started)codec.stop();}finally{codec.release();}}
    }
    static void annexB(ByteBuffer destination,byte[] bytes){
        if(bytes==null||bytes.length==0||bytes.length>65536||destination.remaining()<bytes.length)throw new IllegalArgumentException("Synthetic packet budget");
        ByteBuffer source=ByteBuffer.wrap(bytes);int count=0;
        while(source.hasRemaining()){
            if(++count>256||source.remaining()<4)throw new IllegalArgumentException("NAL length/count");
            int n=source.getInt();if(n<=0||n>source.remaining())throw new IllegalArgumentException("NAL range");
            // A codec ByteBuffer may use native little-endian order. Start
            // codes are byte sequences, never native-order integer values.
            destination.put((byte)0).put((byte)0).put((byte)0).put((byte)1);
            int old=source.limit();source.limit(source.position()+n);destination.put(source);source.limit(old);
        }
    }
    private static void check(Image image,int frame){
        check(image,frame,false);
    }
    /** Independent double-precision reference, never calls the Rust converter. */
    private static int[] cameraJfif(int frame){
        return cameraJfif(32+frame*32,96,160);
    }
    private static int[] cameraJfif(int yy,int uu,int vv){
        double y=yy/255.,u=(uu-128.)/255.,v=(vv-128.)/255.;
        double[] rgb={y+1.402*v,y-(.114*1.772/.587)*u-(.299*1.402/.587)*v,y+1.772*u};
        for(int i=0;i<3;i++){double s=Math.max(0.,Math.min(1.,rgb[i]));double l=s<=.04045?s/12.92:Math.pow((s+.055)/1.055,2.4);rgb[i]=l<.018?4.5*l:1.099*Math.pow(l,.45)-.099;}
        double luma=.2126*rgb[0]+.7152*rgb[1]+.0722*rgb[2];
        return new int[]{(int)Math.round(16.+219.*luma),(int)Math.round(128.+224.*(rgb[2]-luma)/1.8556),(int)Math.round(128.+224.*(rgb[0]-luma)/1.5748)};
    }
    private static void check(Image image,int frame,boolean converted){
        check(image,frame,converted,0);
    }
    private static void check(Image image,int frame,boolean converted,int rotation){
        if(image.getFormat()!=ImageFormat.YUV_420_888||image.getWidth()!=1280||image.getHeight()!=720
                ||image.getCropRect().left!=0||image.getCropRect().top!=0||image.getCropRect().right!=1280||image.getCropRect().bottom!=720)throw new IllegalStateException("Decoded dimensions/crop");
        Image.Plane[] planes=image.getPlanes();if(planes.length!=3)throw new IllegalStateException("Decoded planes");
        int[] reference=converted?cameraJfif(frame):new int[]{32+frame*32,96,160};
        for(int p=0;p<3;p++){
            int width=p==0?1280:640,height=p==0?720:360;
            ByteBuffer bytes=planes[p].getBuffer();int base=bytes.position(),row=planes[p].getRowStride(),pixel=planes[p].getPixelStride();
            int[] ys=rotation==0?new int[]{0,1,height/2,height-1}:new int[]{height/8,height*3/8,height*5/8,height*7/8};
            int[] xs=rotation==0?new int[]{0,1,width/2,width-1}:new int[]{width/8,width*3/8,width*5/8,width*7/8};
            for(int y:ys)for(int x:xs){
                int expected=reference[p];
                if(rotation!=0){
                    // Inverse output-to-raw geometry, independent of the C
                    // forward permutation. Sample marker-cell centers, away
                    // from their edges; chroma shares each constant2x2 block.
                    int dx=p==0?x:2*x,dy=p==0?y:2*y;
                    int rw=rotation==180?1280:720,rh=rotation==180?720:1280;
                    int sx=rotation==90?dy:rotation==180?rw-1-dx:rw-1-dy;
                    int sy=rotation==90?rh-1-dx:rotation==180?rh-1-dy:dx;
                    int column=sx*4/rw,line=sy*4/rh;
                    int[] raw={32+frame*8+line*24+column*4,80+column*16,160-line*16};
                    expected=(converted?cameraJfif(raw[0],raw[1],raw[2]):raw)[p];
                }
                long at=(long)base+(long)y*row+(long)x*pixel;
                if(at<base||at>=bytes.limit())throw new IllegalStateException("Decoded YUV sample/stride");
                int actual=bytes.get((int)at)&255;
                if(Math.abs(actual-expected)>4)throw new IllegalStateException("Decoded YUV sample: frame="+frame+",plane="+p+",x="+x+",y="+y+",rotation="+rotation+",expected="+expected+",actual="+actual);
            }
        }
    }
}
