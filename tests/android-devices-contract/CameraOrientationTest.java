package org.localtake.studio;

import java.nio.ByteBuffer;
import java.util.Arrays;

/** Host JVM loads the actual production JNI C library compiled for this host.
 * No Android service, camera, codec, Activity, file recording or network. */
public final class CameraOrientationTest {
    static long compared;static int cases,rejections;
    static void check(boolean v){if(!v)throw new AssertionError("Camera orientation contract");}
    static ByteBuffer direct(int size,int prefix){
        ByteBuffer b=ByteBuffer.allocateDirect(size+prefix+7);
        for(int i=0;i<b.capacity();i++)b.put(i,(byte)0x55);
        b.position(prefix);b.limit(prefix+size);return b;
    }
    static byte[] bytes(ByteBuffer b){byte[] a=new byte[b.remaining()];b.duplicate().get(a);return a;}
    // Destination-to-source mapping, independent of C's forward permutation.
    static byte[] reference(byte[] source,int w,int h,int angle){
        byte[] result=new byte[source.length];int ow=angle%180==0?w:h,oh=angle%180==0?h:w;
        for(int plane=0;plane<2;plane++){
            int sw=plane==0?w:w/2,sh=plane==0?h:h/2;
            int dw=plane==0?ow:ow/2,dh=plane==0?oh:oh/2,step=plane==0?1:2,base=plane==0?0:w*h;
            for(int y=0;y<dh;y++)for(int x=0;x<dw;x++){
                int sx,sy;
                if(angle==0){sx=x;sy=y;}
                else if(angle==90){sx=y;sy=sh-1-x;}
                else if(angle==180){sx=sw-1-x;sy=sh-1-y;}
                else{sx=sw-1-y;sy=x;}
                for(int c=0;c<step;c++)result[base+(y*dw+x)*step+c]=source[base+(sy*sw+sx)*step+c];
            }
        }
        return result;
    }
    static void sample(int w,int h,int angle,int prefix){
        int size=CameraFrame.bytes(w,h);ByteBuffer in=direct(size,prefix),out=direct(size,11);
        int random=0x5a15155;
        for(int i=0;i<size;i++){random^=random<<13;random^=random>>>17;random^=random<<5;in.put(prefix+i,(byte)random);}
        byte[] before=bytes(in),expected=reference(before,w,h,angle);
        int ip=in.position(),il=in.limit(),op=out.position(),ol=out.limit();
        check(NativeCameraCopy.rotate(w,h,angle,in.asReadOnlyBuffer(),out));
        check(Arrays.equals(expected,bytes(out))&&Arrays.equals(before,bytes(in)));
        check(in.position()==ip&&in.limit()==il&&out.position()==op&&out.limit()==ol);
        ByteBuffer all=out.duplicate();all.clear();for(int i=0;i<op;i++)check(all.get(i)==0x55);
        for(int i=ol;i<all.capacity();i++)check(all.get(i)==0x55);
        compared+=size;cases++;
    }
    static void refused(int w,int h,int angle,ByteBuffer in,ByteBuffer out,ByteBuffer observed){
        byte[] before=bytes(observed);check(!NativeCameraCopy.rotate(w,h,angle,in,out));
        check(Arrays.equals(before,bytes(observed)));rejections++;
    }
    static void rejectsPlan(int w,int h,int angle,int[] caps){rejectsPlan(w,h,angle,caps,null);}
    static void rejectsPlan(int w,int h,int angle,int[] caps,int[] physical){
        try{CameraCoordinates.plan(w,h,angle,caps,physical);throw new AssertionError("Bad plan admitted");}
        catch(IllegalArgumentException expected){}
    }
    public static void main(String[] args){
        check(NativeCameraCopy.available());
        for(int angle:new int[]{0,90,180,270}){
            CameraCoordinates plan=CameraCoordinates.plan(1280,720,angle,new int[]{0},null);
            check(plan.angle==angle&&plan.width==(angle%180==0?1280:720)&&plan.height==(angle%180==0?720:1280));
            for(int[] size:new int[][]{{16,16},{16,32},{34,18},{1280,720},{720,1280},{2160,2160}})
                sample(size[0],size[1],angle,angle==0?0:5);
        }
        sample(3840,2160,0,3);sample(3840,2160,180,3);
        rejectsPlan(1280,720,45,new int[]{0});rejectsPlan(1280,720,0,null);
        rejectsPlan(1280,720,90,new int[]{0,11});// Since B43 a UHD quarter-turn shares the UHD budget (portrait phones).
        check(CameraCoordinates.plan(3840,2160,90,new int[]{0},null).width==2160);
        // A logical camera is admitted only when every physical camera shares its orientation.
        rejectsPlan(1280,720,90,new int[]{0,11},new int[]{});rejectsPlan(1280,720,90,new int[]{0,11},new int[]{90,270});
        CameraCoordinates logical=CameraCoordinates.plan(1280,720,90,new int[]{0,11},new int[]{90,90});
        check(logical.angle==90&&logical.width==720&&logical.height==1280);
        rejectsPlan(1279,720,90,new int[]{0});
        int n=384;ByteBuffer in=direct(n,3),out=direct(n,5);
        refused(16,16,45,in,out,out);refused(15,16,90,in,out,out);
        refused(16,17,90,in,out,out);refused(16,16,360,in,out,out);
        ByteBuffer shortIn=in.duplicate();shortIn.limit(shortIn.limit()-1);refused(16,16,90,shortIn,out,out);
        ByteBuffer longOut=direct(n+1,0);refused(16,16,90,in,longOut,longOut);
        ByteBuffer shortOut=direct(n-1,0);refused(16,16,90,in,shortOut,shortOut);
        refused(16,16,90,in,out.asReadOnlyBuffer(),out);
        refused(16,16,90,ByteBuffer.allocate(n),out,out);
        ByteBuffer heapOut=ByteBuffer.allocate(n);refused(16,16,90,in,heapOut,heapOut);
        refused(16,16,90,null,out,out);refused(16,16,90,in,null,out);
        refused(16,16,90,in,in,in);
        ByteBuffer alias=direct(n+1,0),left=alias.duplicate(),right=alias.duplicate();left.limit(n);right.position(1);
        refused(16,16,90,left,right,alias);
        // Both other production native entries remain registered and callable.
        ByteBuffer packed=direct(n,0);CameraFrame.Plane y=CameraFrameTest.plane(0,16,16,16,1,0);
        CameraFrame.Plane u=CameraFrameTest.plane(1,8,8,8,1,0),v=CameraFrameTest.plane(2,8,8,8,1,0);
        check(NativeCameraCopy.copy(16,16,y,u,v,packed));CameraFrameTest.expected(bytes(packed),16,16);
        ByteBuffer table=ByteBuffer.allocateDirect(4097*4).order(java.nio.ByteOrder.nativeOrder());
        for(int i=0;i<=4096;i++)table.putInt(i*4,i*16);
        for(int i=0;i<256;i++)packed.put(i,(byte)128);for(int i=256;i<n;i++)packed.put(i,(byte)128);
        check(NativeCameraCopy.cameraJfif(16,16,packed,table.asReadOnlyBuffer()));check((packed.get(0)&255)==126);
        System.out.println("{\"orientationCases\":"+cases+",\"bytesCompared\":"+compared+",\"rejectionsBeforeMutation\":"+rejections+",\"planRejects\":5,\"oldPackAndColorEntriesPassed\":true,\"allChecksPassed\":true}");
    }
}
