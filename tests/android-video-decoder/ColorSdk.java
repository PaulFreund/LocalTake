package org.localtake.studio;
import android.media.MediaFormat;
/** Compiled against the real SDK before the runtime doubles are compiled. */
public final class ColorSdk {
    public static final int BT709=MediaFormat.COLOR_STANDARD_BT709, PAL=MediaFormat.COLOR_STANDARD_BT601_PAL,
        BT2020=MediaFormat.COLOR_STANDARD_BT2020, FULL=MediaFormat.COLOR_RANGE_FULL,
        LIMITED=MediaFormat.COLOR_RANGE_LIMITED, SDR=MediaFormat.COLOR_TRANSFER_SDR_VIDEO,
        PQ=MediaFormat.COLOR_TRANSFER_ST2084, HLG=MediaFormat.COLOR_TRANSFER_HLG;
    public static final String WIDTH=MediaFormat.KEY_WIDTH,HEIGHT=MediaFormat.KEY_HEIGHT,
        STANDARD=MediaFormat.KEY_COLOR_STANDARD,RANGE=MediaFormat.KEY_COLOR_RANGE,TRANSFER=MediaFormat.KEY_COLOR_TRANSFER;
    public static void main(String[] args){
        if(BT709!=1||PAL!=2||BT2020!=6||FULL!=1||LIMITED!=2||SDR!=3||PQ!=6||HLG!=7)
            throw new AssertionError("SDK color contract changed");
        System.out.println("PASS actual SDK color constants=8; no Android runtime");
    }
}
