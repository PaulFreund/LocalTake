package org.localtake.studio;

import android.graphics.ImageFormat;
import android.graphics.Rect;
import android.media.Image;
import java.nio.ByteBuffer;

/** Layout copy only: full-frame YUV_420_888 -> tight NV12, no color conversion,
 * resize, crop or timestamp substitution. The caller owns/closes the Image and
 * reuses one exact-sized destination. This class opens no device or queue. */
final class CameraFrame {
    private static final int MAX_PLANE_BYTES = 16 * 1024 * 1024;
    private CameraFrame() {}

    static int bytes(int width, int height) {
        // Same admission dimensions as the common native video Settings.
        // Quarter turns keep the budget: long edge <=3840, short edge <=2160.
        if (width < 16 || height < 16 || Math.max(width, height) > 3840 || Math.min(width, height) > 2160
                || (width & 1) != 0 || (height & 1) != 0) throw invalid();
        return width * height * 3 / 2;
    }

    static long copy(Image image, int width, int height, byte[] destination) {
        return copy(image,width,height,destination,new Workspace(width));
    }

    // Reused by one capture event thread. Two bounded chroma rows, no frame copy.
    static final class Workspace {
        final int width;
        final byte[] u,v;
        Workspace(int width) {
            bytes(width,16);this.width=width;u=new byte[width-1];v=new byte[width-1];
        }
    }

    static long copy(Image image, int width, int height, byte[] destination,Workspace workspace) {
        long timestamp=checkImage(image,width,height);
        Image.Plane[] planes=planes(image);
        pack(width, height,plane(planes[0]),plane(planes[1]),plane(planes[2]),destination,workspace);
        return timestamp;
    }
    static long copyNative(Image image,int width,int height,ByteBuffer destination) {
        long timestamp=checkImage(image,width,height);
        Image.Plane[] planes=planes(image);
        packNative(width,height,plane(planes[0]),plane(planes[1]),plane(planes[2]),destination);
        return timestamp;
    }
    private static Plane plane(Image.Plane value) {return new Plane(value.getBuffer(),value.getRowStride(),value.getPixelStride());}
    private static long checkImage(Image image,int width,int height) {
        bytes(width, height);
        if (image == null || image.getFormat() != ImageFormat.YUV_420_888
                || image.getWidth() != width || image.getHeight() != height) throw invalid();
        Rect crop = image.getCropRect();
        if (crop == null || crop.left != 0 || crop.top != 0
                || crop.right != width || crop.bottom != height) throw invalid();
        long timestamp = image.getTimestamp();
        if (timestamp <= 0) throw invalid();
        return timestamp;
    }
    private static Image.Plane[] planes(Image image) {
        Image.Plane[] planes = image.getPlanes();
        if (planes == null || planes.length != 3) throw invalid();
        for (Image.Plane plane : planes) if (plane == null) throw invalid();
        return planes;
    }

    static final class Plane {
        final ByteBuffer data;
        final int row, pixel;
        Plane(ByteBuffer data, int row, int pixel) {
            this.data = data == null ? null : data.asReadOnlyBuffer();
            this.row = row; this.pixel = pixel;
        }
        void check(int width, int height) {
            if (data == null || !data.isDirect() || row <= 0 || pixel <= 0) throw invalid();
            long line = (long)(width - 1) * pixel + 1;
            long span = (long)(height - 1) * row + line;
            // No requirement for trailing padding after the final pixel/row.
            if (line > row || span > MAX_PLANE_BYTES || span > data.remaining()) throw invalid();
        }
    }

    static void pack(int width, int height, Plane y, Plane u, Plane v, byte[] destination) {
        pack(width,height,y,u,v,destination,new Workspace(width));
    }

    static void pack(int width, int height, Plane y, Plane u, Plane v, byte[] destination,Workspace workspace) {
        if(workspace==null||workspace.width!=width)throw invalid();
        checkLayout(width,height,y,u,v,destination==null?-1:destination.length);
        packJava(width,height,y,u,v,destination,workspace);
    }
    static void packNative(int width,int height,Plane y,Plane u,Plane v,ByteBuffer destination) {
        if(destination==null||!destination.isDirect()||destination.isReadOnly())throw invalid();
        checkLayout(width,height,y,u,v,destination.remaining());
        if(!NativeCameraCopy.copy(width,height,y,u,v,destination.duplicate()))throw invalid();
    }
    private static void checkLayout(int width,int height,Plane y,Plane u,Plane v,int destinationBytes) {
        if (destinationBytes != bytes(width,height) || y == null || u == null || v == null
                || y.pixel != 1 || (u.pixel != 1 && u.pixel != 2)
                || u.pixel != v.pixel || u.row != v.row) throw invalid();
        // Validate every plane before touching the destination. Direct Image
        // buffers cannot alias the Java byte[] destination.
        y.check(width, height); u.check(width / 2, height / 2); v.check(width / 2, height / 2);
    }
    private static void packJava(int width,int height,Plane y,Plane u,Plane v,byte[] destination,Workspace workspace) {
        ByteBuffer source = y.data.duplicate();
        for (int row = 0; row < height; row++) {
            source.position(y.data.position() + row * y.row);
            source.get(destination, row * width, width);
        }
        int at = width * height;
        ByteBuffer us=u.data.duplicate(),vs=v.data.duplicate();
        int span=(width/2-1)*u.pixel+1;
        for (int row = 0; row < height / 2; row++) {
            us.position(u.data.position()+row*u.row);us.get(workspace.u,0,span);
            vs.position(v.data.position()+row*v.row);vs.get(workspace.v,0,span);
            for (int column = 0; column < width / 2; column++) {
                destination[at++] = workspace.u[column*u.pixel];
                destination[at++] = workspace.v[column*v.pixel];
            }
        }
    }

    private static IllegalArgumentException invalid() {
        return new IllegalArgumentException("Camera frame format or budget not confirmed");
    }
}
