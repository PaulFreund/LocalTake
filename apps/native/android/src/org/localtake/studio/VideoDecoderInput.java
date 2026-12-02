package org.localtake.studio;
import java.nio.ByteBuffer;

/** Bounded AVC-to-Annex-B copy. Start codes are bytes, never native-order ints. */
final class VideoDecoderInput {
    /** Same bound as the room's incoming access units (2 MiB, 4K keyframes). */
    static final int MAX_INPUT=2*1024*1024;
    static void copy(ByteBuffer destination,byte[] bytes) {
        if(bytes==null||bytes.length==0||bytes.length>MAX_INPUT||destination==null
                ||destination.isReadOnly()||destination.remaining()<bytes.length)
            throw new IllegalArgumentException("Decoder input budget");
        ByteBuffer source=ByteBuffer.wrap(bytes);int count=0;
        // Validate the entire packet before touching codec storage.
        while(source.hasRemaining()) {
            if(++count>256||source.remaining()<4)throw new IllegalArgumentException("Decoder NAL count/length");
            int n=source.getInt();if(n<1||n>source.remaining())throw new IllegalArgumentException("Decoder NAL range");
            source.position(source.position()+n);
        }
        source.rewind();
        while(source.hasRemaining()) {
            int n=source.getInt();destination.put((byte)0).put((byte)0).put((byte)0).put((byte)1);
            int limit=source.limit();source.limit(source.position()+n);destination.put(source);source.limit(limit);
        }
    }
}
