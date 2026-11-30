package org.localtake.studio;

import java.nio.ByteBuffer;
import java.util.Arrays;

public final class CameraFrameTest {
    static void check(boolean value) { if (!value) throw new AssertionError("Camera frame contract"); }
    static byte sample(int role, int x, int y) { return (byte)(role * 71 + x * 11 + y * 17); }
    static CameraFrame.Plane plane(int role, int w, int h, int row, int pixel, int prefix) {
        int span=(h-1)*row+(w-1)*pixel+1;
        ByteBuffer b=ByteBuffer.allocateDirect(prefix+span+9);
        for(int i=0;i<b.capacity();i++) b.put(i,(byte)0xee);
        for(int y=0;y<h;y++) for(int x=0;x<w;x++) b.put(prefix+y*row+x*pixel,sample(role,x,y));
        b.position(prefix);b.limit(prefix+span);
        return new CameraFrame.Plane(b.asReadOnlyBuffer(),row,pixel);
    }
    static void expected(byte[] out,int w,int h) {
        for(int y=0;y<h;y++)for(int x=0;x<w;x++)check(out[y*w+x]==sample(0,x,y));
        for(int y=0;y<h/2;y++)for(int x=0;x<w/2;x++){
            int at=w*h+y*w+2*x;check(out[at]==sample(1,x,y));check(out[at+1]==sample(2,x,y));
        }
    }
    static void refused(Runnable action,byte[] destination) {
        Arrays.fill(destination,(byte)0x55);
        try{action.run();throw new AssertionError("Invalid frame accepted");}
        catch(IllegalArgumentException expected){}
        for(byte b:destination)check(b==(byte)0x55);
    }
    public static void main(String[] ignored) {
        int w=16,h=16;byte[] out=new byte[CameraFrame.bytes(w,h)];
        CameraFrame.Plane y=plane(0,w,h,w,1,0),u=plane(1,w/2,h/2,w/2,1,0),v=plane(2,w/2,h/2,w/2,1,0);
        CameraFrame.pack(w,h,y,u,v,out);expected(out,w,h);
        // Planar, padded rows, nonzero positions and a minimally sized final row.
        y=plane(0,w,h,w+5,1,7);u=plane(1,w/2,h/2,w/2+3,1,11);v=plane(2,w/2,h/2,w/2+3,1,5);
        int yp=y.data.position(),up=u.data.position(),vp=v.data.position(),yl=y.data.limit(),ul=u.data.limit(),vl=v.data.limit();
        CameraFrame.pack(w,h,y,u,v,out);expected(out,w,h);
        check(y.data.position()==yp&&u.data.position()==up&&v.data.position()==vp&&y.data.limit()==yl&&u.data.limit()==ul&&v.data.limit()==vl);

        // Aliased NV21-backed U/V views: NV12 output must swap each chroma pair.
        int stride=w+6,prefix=3,span=(h/2-1)*stride+w;
        ByteBuffer shared=ByteBuffer.allocateDirect(prefix+span);
        for(int row=0;row<h/2;row++)for(int x=0;x<w/2;x++){
            shared.put(prefix+row*stride+2*x,sample(2,x,row));shared.put(prefix+row*stride+2*x+1,sample(1,x,row));
        }
        shared.position(prefix+1);CameraFrame.Plane au=new CameraFrame.Plane(shared,stride,2);
        shared.position(prefix);CameraFrame.Plane av=new CameraFrame.Plane(shared,stride,2);
        int sharedPos=shared.position(),sharedLimit=shared.limit();CameraFrame.pack(w,h,y,au,av,out);expected(out,w,h);
        check(shared.position()==sharedPos&&shared.limit()==sharedLimit);
        // Reuse the same destination; no previous pixel survives a new image.
        shared.put(prefix,(byte)99);CameraFrame.pack(w,h,y,au,av,out);check(out[w*h+1]==99);

        final CameraFrame.Plane fy=y,fu=u,fv=v;
        refused(()->CameraFrame.pack(17,h,fy,fu,fv,out),out);
        refused(()->CameraFrame.pack(Integer.MAX_VALUE,h,fy,fu,fv,out),out);
        refused(()->CameraFrame.pack(w,h,null,fu,fv,out),out);
        refused(()->CameraFrame.pack(w,h,new CameraFrame.Plane(fy.data,w,2),fu,fv,out),out);
        refused(()->CameraFrame.pack(w,h,new CameraFrame.Plane(ByteBuffer.allocate(w*h),w,1),fu,fv,out),out);
        refused(()->CameraFrame.pack(w,h,new CameraFrame.Plane(fy.data,w-1,1),fu,fv,out),out);
        refused(()->CameraFrame.pack(w,h,new CameraFrame.Plane(fy.data,Integer.MAX_VALUE,1),fu,fv,out),out);
        refused(()->CameraFrame.pack(w,h,fy,new CameraFrame.Plane(fu.data,fu.row,0),fv,out),out);
        refused(()->CameraFrame.pack(w,h,fy,new CameraFrame.Plane(fu.data,fu.row,2),fv,out),out);
        refused(()->CameraFrame.pack(w,h,fy,fu,new CameraFrame.Plane(fv.data,fv.row+1,1),out),out);
        ByteBuffer shortLast=fv.data.duplicate();shortLast.limit(shortLast.limit()-1);
        refused(()->CameraFrame.pack(w,h,fy,fu,new CameraFrame.Plane(shortLast,fv.row,1),out),out);
        byte[] wrong=new byte[out.length+1];refused(()->CameraFrame.pack(w,h,fy,fu,fv,wrong),wrong);

        CameraFrame.Workspace workspace=new CameraFrame.Workspace(w);
        check(workspace.u.length==w-1&&workspace.v.length==w-1);
        refused(()->CameraFrame.pack(w,h,fy,fu,fv,out,null),out);
        refused(()->CameraFrame.pack(w,h,fy,fu,fv,out,new CameraFrame.Workspace(32)),out);
        Arrays.fill(workspace.u,(byte)0x66);Arrays.fill(workspace.v,(byte)0x77);
        CameraFrame.pack(w,h,fy,fu,fv,out,workspace);expected(out,w,h);
        shared.put(prefix,sample(2,0,0));CameraFrame.pack(w,h,fy,au,av,out,workspace);expected(out,w,h);
        CameraFrame.pack(w,h,fy,fu,fv,out,workspace);expected(out,w,h);
        check(CameraFrame.bytes(3840,2160)==12_441_600&&new CameraFrame.Workspace(3840).u.length*2==7678);

        // Common native admission boundary, no hidden quality reduction.
        check(CameraFrame.bytes(3840,2160)==12_441_600);
        for(int[] size:new int[][]{{14,16},{16,14},{3842,2160},{3840,2162},{16,17},{0,0}}){
            try{CameraFrame.bytes(size[0],size[1]);throw new AssertionError("Dimensions accepted");}catch(IllegalArgumentException expected){}
        }
        int mw=3840,mh=2160;byte[] maximum=new byte[CameraFrame.bytes(mw,mh)];
        CameraFrame.pack(mw,mh,plane(0,mw,mh,mw,1,0),plane(1,mw/2,mh/2,mw/2,1,0),plane(2,mw/2,mh/2,mw/2,1,0),maximum);expected(maximum,mw,mh);
        System.out.println("PASS frameGroups=5 androidServiceCalls=0 maximumNv12Bytes="+maximum.length);
    }
}
