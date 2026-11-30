package org.localtake.studio;
import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaFormat;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.nio.file.StandardOpenOption;

/** Executes unchanged product poll/release bytecode with scripted Android APIs.
 * Product/constants compile against real SDK; no Android runtime or JNI starts. */
public final class ColorBoundaryTest {
    static void check(boolean value,String message){if(!value)throw new AssertionError(message);}
    static MediaFormat format(Integer standard,Integer range,Integer transfer){
        MediaFormat f=new MediaFormat();f.setInteger(ColorSdk.WIDTH,80);f.setInteger(ColorSdk.HEIGHT,80);
        if(standard!=null)f.setInteger(ColorSdk.STANDARD,standard);
        if(range!=null)f.setInteger(ColorSdk.RANGE,range);
        if(transfer!=null)f.setInteger(ColorSdk.TRANSFER,transfer);return f;
    }
    static VideoDecoder decoder(MediaCodec codec)throws Exception {
        Constructor<VideoDecoder> c=VideoDecoder.class.getDeclaredConstructor(MediaCodec.class,int.class,int.class);
        c.setAccessible(true);return c.newInstance(codec,64,64);
    }
    static void rejected(Runnable action){boolean failed=false;try{action.run();}catch(IllegalArgumentException|IllegalStateException expected){failed=true;}check(failed,"expected lease/thread rejection");}
    static String sample(Image image){
        StringBuilder s=new StringBuilder("{\"visible\":[64,64],\"storage\":[80,80],\"crop\":[8,8],\"planes\":[");
        Image.Plane[] planes=image.getPlanes();
        for(int i=0;i<planes.length;i++){
            if(i>0)s.append(',');Image.Plane p=planes[i];ByteBuffer b=p.getBuffer();
            s.append("{\"row\":").append(p.getRowStride()).append(",\"pixel\":").append(p.getPixelStride())
             .append(",\"position\":").append(b.position()).append(",\"limit\":").append(b.limit()).append(",\"bytes\":[");
            ByteBuffer all=b.duplicate();all.clear();
            for(int j=0;j<all.capacity();j++){if(j>0)s.append(',');s.append(all.get(j)&255);}s.append("]}");
        }
        return s.append("]}").toString();
    }
    public static void main(String[] args)throws Exception {
        check(args.length==1,"fresh output path");
        for(String name:new String[]{"kind","standard","range","transfer"}){
            Field field=VideoDecoder.Output.class.getField(name);check(field.getType()==int.class&&Modifier.isFinal(field.getModifiers()),"JNI int descriptor/finality");
        }
        check(VideoDecoder.Output.class.getField("token").getType()==long.class,"JNI token descriptor");
        check(VideoDecoder.Output.class.getField("image").getType()==Image.class,"JNI Image descriptor");
        Integer[][] cases={
            {ColorSdk.BT709,ColorSdk.FULL,ColorSdk.SDR},{null,ColorSdk.FULL,ColorSdk.SDR},
            {ColorSdk.BT709,null,ColorSdk.SDR},{ColorSdk.BT709,ColorSdk.FULL,null},
            {ColorSdk.BT709,ColorSdk.LIMITED,ColorSdk.SDR},{ColorSdk.BT709,ColorSdk.FULL,ColorSdk.PQ},
            {ColorSdk.BT709,ColorSdk.FULL,ColorSdk.HLG},{ColorSdk.PAL,ColorSdk.LIMITED,ColorSdk.SDR},
            {ColorSdk.BT2020,ColorSdk.LIMITED,ColorSdk.SDR},{ColorSdk.BT709,ColorSdk.FULL,2},
            {0,0,0},{ColorSdk.BT709,ColorSdk.FULL,ColorSdk.SDR}
        };
        MediaCodec codec=new MediaCodec();codec.global=format(ColorSdk.BT709,ColorSdk.FULL,ColorSdk.SDR);codec.changed();
        MediaFormat[] formats=new MediaFormat[cases.length];Image[] images=new Image[cases.length];
        for(int i=0;i<cases.length;i++){formats[i]=format(cases[i][0],cases[i][1],cases[i][2]);images[i]=new Image();codec.add(200-i*7,formats[i],images[i],i*333333L);}
        VideoDecoder decoder=decoder(codec);VideoDecoder.Output change=decoder.pollOutput();check(change.kind==1,"format event");decoder.release(change);
        StringBuilder records=new StringBuilder("[");String planes=null;VideoDecoder.Output stale=null;
        for(int i=0;i<cases.length;i++){
            final VideoDecoder current=decoder;VideoDecoder.Output output=decoder.pollOutput();
            check(output.kind==2&&output.token==i*333333L&&output.image==images[i],"exact output index/token/image");
            int[] expected={cases[i][0]==null?0:cases[i][0],cases[i][1]==null?0:cases[i][1],cases[i][2]==null?0:cases[i][2]};
            check(output.standard==expected[0]&&output.range==expected[1]&&output.transfer==expected[2],"per-buffer color values; no global fallback");
            int before=codec.dequeues;rejected(new Runnable(){public void run(){current.pollOutput();}});check(codec.dequeues==before,"lease gate precedes codec");
            if(stale!=null){final VideoDecoder.Output wrong=stale;rejected(new Runnable(){public void run(){current.release(wrong);}});}
            if(i==0){
                planes=sample(output.image);formats[i].setInteger(ColorSdk.TRANSFER,ColorSdk.PQ);check(output.transfer==ColorSdk.SDR,"immutable metadata snapshot");
                final Throwable[] error={null};Thread t=new Thread(new Runnable(){public void run(){try{current.pollOutput();}catch(Throwable e){error[0]=e;}}});t.start();t.join();check(error[0] instanceof IllegalStateException,"worker gate");
            }
            if(i>0)records.append(',');records.append("{\"index\":").append(i).append(",\"standard\":").append(output.standard)
                .append(",\"range\":").append(output.range).append(",\"transfer\":").append(output.transfer).append(",\"token\":").append(output.token).append('}');
            decoder.release(output);check(images[i].closes==1,"image closed once");stale=output;
        }
        records.append(']');check(decoder.pollOutput()==null,"idle");decoder.close();check(decoder.closed(),"actual close returned");
        check(codec.indexedReads==12&&codec.globalReads==1&&codec.releases==12&&codec.codecReleases==1,"exact API/release counters");
        int wrongTypes=0;
        for(String key:new String[]{ColorSdk.STANDARD,ColorSdk.RANGE,ColorSdk.TRANSFER}){
            MediaCodec bad=new MediaCodec();MediaFormat f=format(ColorSdk.BT709,ColorSdk.FULL,ColorSdk.SDR);f.setString(key,"wrong type");Image image=new Image();bad.add(71,f,image,0);
            VideoDecoder d=decoder(bad);boolean failed=false;try{d.pollOutput();}catch(ClassCastException expected){failed=true;}
            check(failed&&image.closes==1&&bad.releases==1,"wrong type fails closed and releases image/buffer");
            final VideoDecoder ended=d;rejected(new Runnable(){public void run(){ended.pollOutput();}});d.close();check(bad.codecReleases==1,"failed codec released");wrongTypes++;
        }
        String proof="{\"records\":"+records+",\"sample\":"+planes+",\"wrongTypesFailClosed\":"+wrongTypes+
            ",\"indexedFormatReads\":12,\"globalFormatReads\":1,\"imagesClosed\":12,\"buffersReleased\":12,\"staleLeaseRejections\":11,\"leasedPollRejections\":12,\"wrongThreadRejections\":1,\"immutableSnapshot\":true,\"unchangedProductJavaExecuted\":true,\"androidApiDoubles\":true,\"androidRuntimeOrJniExecuted\":false}";
        Files.write(Paths.get(args[0]),proof.getBytes(StandardCharsets.UTF_8),StandardOpenOption.CREATE_NEW,StandardOpenOption.WRITE);
        System.out.println("PASS outputRecords=12 wrongTypeCleanup=3 perBufferFormat=12 normalLeaseReleases=12");
    }
}
