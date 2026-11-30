package org.localtake.studio;

import java.nio.ByteBuffer;

/** Two bounded NV12 slots. Release an exact packet before reusing its array. */
public final class CameraMailbox {
    public static final int OVERRUN=2, TIMESTAMP=3;
    /** beginWrite result for a live picture skipped while both slots are busy. */
    public static final long SKIP=-1;
    public static final class Packet {
        public final long sequence, timestampNanos, copyNanos;
        public final int dataSpace;
        public final ByteBuffer data;
        private final int slot;
        private Packet(long sequence,long timestampNanos,ByteBuffer data,int slot,long copyNanos,int dataSpace) {
            this.sequence=sequence;this.timestampNanos=timestampNanos;this.data=data.asReadOnlyBuffer();this.slot=slot;
            this.copyNanos=copyNanos;
            this.dataSpace=dataSpace;
        }
    }
    private final ByteBuffer[] data;
    private final int[] states=new int[2]; // 0 free, 1 writing, 2 pending, 3 leased
    private final Packet[] pending=new Packet[2];
    private long sequence, writing, previousTimestamp;
    private int writingSlot=-1,head,count;
    private Packet leased;
    private boolean closed;
    private int error;
    // Live only: a busy consumer skips the arriving picture (no sequence
    // number is used, so the consumer still sees a gap-free sequence).
    private boolean dropWhenFull;
    private long skipped;
    synchronized void dropWhenFull() {dropWhenFull=true;}
    synchronized long skipped() {return skipped;}
    // Disabled unless the explicit diagnostic fixture enables it before Start.
    // Fixed primitive storage; no per-frame JSON, allocation or I/O.
    private long[] trace;
    private long traceEvents;
    private int traceRows;
    private long[] packing;
    private long packingEvents;
    private int packingRows;
    synchronized void enableDiagnostics() {
        if(trace!=null||sequence!=0||closed)throw new IllegalStateException("Camera diagnostic phase");
        trace=new long[32*8];
        packing=new long[32*3];
    }
    synchronized void recordPacking(long token,long wallNanos,long cpuNanos) {
        if(packing==null)return;
        packingEvents++;
        if(packingRows==32)return;
        int at=packingRows++*3;
        packing[at]=token;packing[at+1]=wallNanos;packing[at+2]=cpuNanos;
    }
    synchronized long[] packingDiagnostics() {
        if(packing==null)return new long[0];
        long[] out=new long[4+packingRows*3];
        out[0]=1;out[1]=32;out[2]=packingEvents;out[3]=packingRows;
        System.arraycopy(packing,0,out,4,packingRows*3);return out;
    }
    private void trace(int event,long token,long copyNanos) {
        if(trace==null)return;
        traceEvents++;
        if(traceRows==32)return;
        int at=traceRows++*8;
        trace[at]=event;trace[at+1]=System.nanoTime();trace[at+2]=token;
        trace[at+3]=count;trace[at+4]=leased==null?0:leased.sequence;
        trace[at+5]=writing;trace[at+6]=copyNanos;trace[at+7]=error;
    }
    synchronized long[] diagnostics() {
        if(trace==null)return new long[0];
        long[] out=new long[6+traceRows*8];
        out[0]=1;out[1]=32;out[2]=traceEvents;out[3]=traceRows;out[4]=closed?1:0;out[5]=error;
        System.arraycopy(trace,0,out,6,traceRows*8);return out;
    }

    CameraMailbox(int width,int height) {int size=CameraFrame.bytes(width,height);data=new ByteBuffer[]{ByteBuffer.allocateDirect(size),ByteBuffer.allocateDirect(size)};}
    // Producer only; the camera event thread serializes every write.
    synchronized long beginWrite() {
        if(closed)return 0;
        if(writingSlot!=-1||sequence==Long.MAX_VALUE) {
            trace(6,sequence,0);
            close(OVERRUN);return 0;
        }
        for(int i=0;i<states.length;i++)if(states[i]==0) {
            writingSlot=i;states[i]=1;writing=++sequence;trace(1,writing,0);return writing;
        }
        if(dropWhenFull){skipped++;trace(7,sequence,0);return SKIP;}
        trace(6,sequence,0);
        close(OVERRUN);return 0;
    }
    synchronized ByteBuffer destination() {
        if(writingSlot<0)throw new IllegalStateException("No camera write lease");
        return data[writingSlot];
    }
    synchronized boolean publish(long token,long timestampNanos) {
        return publish(token,timestampNanos,0);
    }
    synchronized boolean publish(long token,long timestampNanos,long copyNanos) {
        return publish(token,timestampNanos,copyNanos,0);
    }
    synchronized boolean publish(long token,long timestampNanos,long copyNanos,int dataSpace) {
        if(closed||token==0||token!=writing||writingSlot<0)return false;
        if(timestampNanos<=previousTimestamp) {close(TIMESTAMP);return false;}
        previousTimestamp=timestampNanos;
        pending[(head+count)%2]=new Packet(token,timestampNanos,data[writingSlot],writingSlot,copyNanos,dataSpace);
        count++;states[writingSlot]=2;writingSlot=-1;writing=0;trace(2,token,copyNanos);notifyAll();return true;
    }
    // The native worker may block here; UI and camera callbacks never do.
    synchronized Packet await(int timeoutMillis) throws InterruptedException {
        if(timeoutMillis<1||timeoutMillis>2000)throw new IllegalArgumentException("Camera wait budget");
        if(leased!=null)throw new IllegalStateException("Camera consumer still holds a packet");
        long end=System.nanoTime()+timeoutMillis*1000000L;
        while(!closed&&count==0) {
            long left=end-System.nanoTime();if(left<=0)return null;
            wait(left/1000000L,(int)(left%1000000L));
        }
        return poll();
    }
    synchronized Packet poll() {
        if(leased!=null)throw new IllegalStateException("Camera consumer still holds a packet");
        if(closed||count==0)return null;
        leased=pending[head];pending[head]=null;head=(head+1)%2;count--;
        states[leased.slot]=3;trace(3,leased.sequence,leased.copyNanos);return leased;
    }
    synchronized boolean release(long token) {
        if(leased==null||token!=leased.sequence)return false;
        states[leased.slot]=0;leased=null;trace(4,token,0);return true;
    }
    // JNI can release the exact object even when reading one of its fields
    // raised an exception. A packet from another owner cannot release a slot.
    synchronized boolean release(Packet packet) {
        return packet!=null&&packet==leased&&release(packet.sequence);
    }
    synchronized void close(int reason) {
        if(reason!=0&&error==0)error=reason;
        trace(5,sequence,0);
        closed=true;pending[0]=null;pending[1]=null;count=0;notifyAll();
        // Keep a leased buffer alive and unchanged through close/late release.
    }
    synchronized int error() {return error;}
    synchronized long previousTimestamp() {return previousTimestamp;}
}
