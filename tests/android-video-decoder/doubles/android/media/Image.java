package android.media;
import android.graphics.Rect;
import java.nio.ByteBuffer;
/** Generated padded/cropped read-only YUV planes, no capture or codec. */
public final class Image {
    public int closes;
    private final Plane[] planes={new Plane(96,1,13,80,80,90),new Plane(80,2,7,40,40,100),new Plane(80,2,11,40,40,180)};
    public int getFormat(){return 35;} public int getWidth(){return 80;} public int getHeight(){return 80;}
    public Rect getCropRect(){return new Rect(8,8,72,72);}
    public Plane[] getPlanes(){if(closes!=0)throw new IllegalStateException("closed image");return planes;}
    public void close(){if(++closes!=1)throw new AssertionError("image released twice");}
    public static final class Plane {
        private final int row,pixel;private final ByteBuffer bytes;
        Plane(int row,int pixel,int prefix,int width,int height,int value){
            this.row=row;this.pixel=pixel;bytes=ByteBuffer.allocateDirect(prefix+row*height+17);
            for(int i=0;i<bytes.capacity();i++)bytes.put(i,(byte)13);
            int offset=width==80?8:4,visible=width==80?64:32;
            for(int y=offset;y<offset+visible;y++)for(int x=offset;x<offset+visible;x++)bytes.put(prefix+y*row+x*pixel,(byte)value);
            bytes.position(prefix);bytes.limit(prefix+row*height);
        }
        public ByteBuffer getBuffer(){return bytes.asReadOnlyBuffer();}
        public int getRowStride(){return row;}public int getPixelStride(){return pixel;}
    }
}
