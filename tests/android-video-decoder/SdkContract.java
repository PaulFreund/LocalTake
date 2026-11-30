package org.localtake.studio;
import android.graphics.ImageFormat;
import android.media.MediaCodec;
import android.media.MediaFormat;
/** javac inlines SDK constant values. This main uses no Android runtime API. */
public final class SdkContract {
    public static void main(String[] args){
        if(ImageFormat.YUV_420_888!=35||MediaFormat.COLOR_STANDARD_BT709!=1
                ||MediaFormat.COLOR_RANGE_FULL!=1||MediaFormat.COLOR_RANGE_LIMITED!=2
                ||MediaFormat.COLOR_TRANSFER_SDR_VIDEO!=3||MediaCodec.BUFFER_FLAG_KEY_FRAME!=1
                ||MediaCodec.INFO_TRY_AGAIN_LATER!=-1||MediaCodec.INFO_OUTPUT_FORMAT_CHANGED!=-2
                ||MediaCodec.INFO_OUTPUT_BUFFERS_CHANGED!=-3)throw new AssertionError("SDK constants differ from Rust boundary");
        System.out.println("PASS sdkConstantGroups=1 (actual Android SDK constants, no Android runtime)");
    }
}
