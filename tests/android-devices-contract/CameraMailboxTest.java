package org.localtake.studio;

import java.util.Arrays;
import java.nio.ByteBuffer;
import java.nio.ReadOnlyBufferException;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

public final class CameraMailboxTest {
    private static void check(boolean ok){if(!ok)throw new AssertionError();}
    private static CameraMailbox box(){return new CameraMailbox(16,16);}
    private static void fill(ByteBuffer b,byte value){for(int i=0;i<b.capacity();i++)b.put(i,value);}
    private static byte[] snapshot(ByteBuffer b){byte[] out=new byte[b.remaining()];b.duplicate().get(out);return out;}
    private static void packet() throws Exception {
        CameraMailbox b=box();long first=b.beginWrite();fill(b.destination(),(byte)7);
        check(first==1&&b.publish(first,100));CameraMailbox.Packet p=b.await(1);
        check(p.sequence==first&&p.timestampNanos==100&&p.data.remaining()==384);
        check(!b.release(first+1)&&b.release(first)&&!b.release(first));
        long second=b.beginWrite();check(second==2&&!b.publish(first,200));
        fill(b.destination(),(byte)9);check(b.publish(second,200));
        CameraMailbox.Packet q=b.await(1);check(q.data.get(0)==9&&q.sequence==2);
        check(!b.release(first)&&b.release(second)&&b.error()==0);
    }
    private static void overrunAndClose() throws Exception {
        CameraMailbox b=box();long s=b.beginWrite();fill(b.destination(),(byte)11);check(b.publish(s,1));
        CameraMailbox.Packet held=b.await(1);byte[] snapshot=snapshot(held.data);
        long second=b.beginWrite();check(second>0);fill(b.destination(),(byte)19);check(b.publish(second,2));
        try{b.await(1);throw new AssertionError();}catch(IllegalStateException expected){}
        check(b.beginWrite()==0&&b.error()==CameraMailbox.OVERRUN);
        b.close(8);check(b.error()==CameraMailbox.OVERRUN&&Arrays.equals(snapshot,snapshot(held.data)));
        check(b.release(s)&&b.beginWrite()==0&&!b.publish(s,2));
        CameraMailbox writing=box();long token=writing.beginWrite();writing.close(0);
        check(!writing.publish(token,1)&&writing.await(1)==null&&writing.error()==0);
        CameraMailbox pending=box();long n=pending.beginWrite();check(pending.publish(n,1));
        long n2=pending.beginWrite();check(pending.publish(n2,2));
        check(pending.beginWrite()==0&&pending.await(1)==null&&pending.error()==CameraMailbox.OVERRUN);
    }
    private static void boundedPair() throws Exception {
        CameraMailbox b=box();long a=b.beginWrite();fill(b.destination(),(byte)7);check(b.publish(a,100));
        long c=b.beginWrite();fill(b.destination(),(byte)9);check(b.publish(c,200));
        CameraMailbox.Packet first=b.await(1);check(first.sequence==a&&first.data.get(0)==7);check(b.release(a));
        CameraMailbox.Packet second=b.await(1);check(second.sequence==c&&second.data.get(0)==9);
        long d=b.beginWrite();fill(b.destination(),(byte)13);check(b.publish(d,300));
        check(second.data.get(0)==9&&!b.release(a)&&b.release(c));
        CameraMailbox.Packet third=b.await(1);check(third.sequence==d&&third.data.get(0)==13&&b.release(d));
        check(b.await(1)==null&&b.error()==0);
    }
    private static void directReadOnlyViews() throws Exception {
        CameraMailbox b=box();long a=b.beginWrite();fill(b.destination(),(byte)7);check(b.publish(a,1));
        CameraMailbox.Packet first=b.await(1);check(first.data.isDirect()&&first.data.isReadOnly()&&first.data.position()==0&&first.data.limit()==384);
        try{first.data.put(0,(byte)8);throw new AssertionError();}catch(ReadOnlyBufferException expected){}
        first.data.position(7);first.data.limit(9);check(b.release(a));
        long n=b.beginWrite();fill(b.destination(),(byte)13);check(b.publish(n,2));CameraMailbox.Packet next=b.await(1);
        check(next.data.position()==0&&next.data.limit()==384&&next.data.get(0)==13&&next.data.isReadOnly()&&b.release(n));
    }
    private static void timestamp() throws Exception {
        for(long bad:new long[]{0,-1,100}) {
            CameraMailbox b=box();long first=b.beginWrite();check(b.publish(first,100));
            check(b.release(b.await(1).sequence));long second=b.beginWrite();
            check(!b.publish(second,bad)&&b.error()==CameraMailbox.TIMESTAMP&&b.await(1)==null);
        }
        CameraMailbox b=box();check(b.await(1)==null&&b.error()==0);
        for(int bad:new int[]{0,-1,2001})try{b.await(bad);throw new AssertionError();}catch(IllegalArgumentException expected){}
    }
    private static void wake() throws Exception {
        for(boolean publish:new boolean[]{true,false}) {
            CameraMailbox b=box();CountDownLatch started=new CountDownLatch(1);
            AtomicReference<Object> result=new AtomicReference<>();
            Thread consumer=new Thread(()->{started.countDown();try{result.set(b.await(2000));}catch(Exception e){result.set(e);}});
            consumer.start();check(started.await(1,TimeUnit.SECONDS));
            if(publish){long s=b.beginWrite();check(b.publish(s,123));}else b.close(7);
            consumer.join(1000);check(!consumer.isAlive());
            if(publish)check(result.get() instanceof CameraMailbox.Packet);else check(result.get()==null&&b.error()==7);
        }
    }
    private static void pollAndObjectRelease() throws Exception {
        CameraMailbox first=box(),other=box();
        check(first.poll()==null);
        long a=first.beginWrite();check(first.publish(a,100));
        long b=other.beginWrite();check(other.publish(b,200));
        CameraMailbox.Packet packet=first.poll(),foreign=other.poll();
        check(packet.sequence==a&&!first.release(foreign)&&!first.release((CameraMailbox.Packet)null));
        try{first.poll();throw new AssertionError();}catch(IllegalStateException expected){}
        first.close(7);check(first.release(packet)&&!first.release(packet)&&first.poll()==null);
        check(other.release(foreign));
        long c=other.beginWrite();check(other.publish(c,300));
        CameraMailbox.Packet next=other.poll();check(!other.release(foreign)&&other.release(next));
    }
    private static void exactFrameColorMetadata() throws Exception {
        CameraMailbox b=box();long first=b.beginWrite();check(b.publish(first,100,7,0x10c10000));
        CameraMailbox.Packet held=b.poll();check(held.dataSpace==0x10c10000&&held.copyNanos==7);
        long second=b.beginWrite();check(b.publish(second,200,9,0));
        check(held.dataSpace==0x10c10000&&b.release(held));
        CameraMailbox.Packet unknown=b.poll();check(unknown.dataSpace==0&&unknown.copyNanos==9);
        b.close(8);check(unknown.dataSpace==0&&b.release(unknown));
    }
    private static void boundedDiagnostics() throws Exception {
        CameraMailbox plain=box();check(plain.diagnostics().length==0);
        CameraMailbox b=box();b.enableDiagnostics();
        long a=b.beginWrite();check(b.publish(a,100,7,0));
        CameraMailbox.Packet held=b.poll();
        long c=b.beginWrite();check(b.publish(c,200,9,0));
        check(b.beginWrite()==0&&b.error()==CameraMailbox.OVERRUN);
        check(b.release(held));long[] d=b.diagnostics();
        check(d[0]==1&&d[1]==32&&d[4]==1&&d[5]==CameraMailbox.OVERRUN);
        boolean full=false;long previous=0;
        for(int i=6;i<d.length;i+=8){check(d[i+1]>=previous);previous=d[i+1];
            if(d[i]==6)full=d[i+3]==1&&d[i+4]==a&&d[i+5]==0;
        }
        check(full);d[0]=99;check(b.diagnostics()[0]==1);
        CameraMailbox many=box();many.enableDiagnostics();
        for(int i=1;i<=12;i++){long n=many.beginWrite();check(many.publish(n,i));check(many.release(many.poll()));}
        long[] capped=many.diagnostics();check(capped[2]==48&&capped[3]==32&&capped.length==262&&many.error()==0);
        try{many.enableDiagnostics();throw new AssertionError();}catch(IllegalStateException expected){}
        try{plain.beginWrite();plain.enableDiagnostics();throw new AssertionError();}catch(IllegalStateException expected){}
    }
    private static void boundedPackingDiagnostics() throws Exception {
        CameraMailbox plain=box();plain.recordPacking(1,8,3);check(plain.packingDiagnostics().length==0);
        CameraMailbox b=box();b.enableDiagnostics();
        for(int i=1;i<=40;i++)b.recordPacking(i,10L*i,i==1?-1:i);
        long[] d=b.packingDiagnostics();
        check(d[0]==1&&d[1]==32&&d[2]==40&&d[3]==32&&d.length==100);
        check(d[4]==1&&d[5]==10&&d[6]==-1&&d[97]==32&&d[98]==320&&d[99]==32);
        d[4]=99;check(b.packingDiagnostics()[4]==1&&b.error()==0&&b.poll()==null);
    }
    public static void main(String[] args) throws Exception {
        packet();overrunAndClose();boundedPair();timestamp();wake();directReadOnlyViews();pollAndObjectRelease();exactFrameColorMetadata();
        boundedDiagnostics();boundedPackingDiagnostics();
        System.out.println("CameraMailbox: 10 groups passed (leases, close/overrun, bounded FIFO, timestamp, wake, isolated direct read-only views, poll/exact-owner object release, per-frame dataspace, opt-in bounded diagnostics, bounded packing CPU diagnostics)");
    }
}
