package org.localtake.studio;

import java.lang.reflect.Field;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicLong;

public final class CameraOwnershipTest {
    private static void check(boolean value){if(!value)throw new AssertionError();}
    private static void claim() {
        CameraOwnership<Object> r=new CameraOwnership<>();Object a=new Object(),b=new Object();
        CameraOwnership.Activity activity=r.createActivity();
        check(r.claim(activity,a)==0&&!r.activityAllowed(activity)&&r.owner()==null);
        check(r.resume(activity));long token=r.claim(activity,a);
        check(token>0&&r.owner()==a&&r.allowed(token,a)&&!r.allowed(token,b));
        check(!r.allowed(token+1,a)&&r.claim(activity,b)==0&&!r.retire(token,b)&&!r.retire(token+1,a));
        check(r.retire(token,a)&&r.owner()==null&&!r.retire(token,a));
    }
    private static void pauseAndDestroy() {
        CameraOwnership<Object> r=new CameraOwnership<>();CameraOwnership.Activity activity=r.createActivity();
        Object owner=new Object();check(r.resume(activity));long token=r.claim(activity,owner);
        check(r.pause(activity,false)==owner&&!r.allowed(token,owner)&&r.owner()==owner);
        check(r.resume(activity)&&r.claim(activity,new Object())==0);
        check(r.pause(activity,true)==owner&&!r.resume(activity)&&!r.allowed(token,owner));
        check(r.retire(token,owner)&&r.claim(activity,new Object())==0);
        CameraOwnership<Object> other=new CameraOwnership<>();CameraOwnership.Activity alien=other.createActivity();
        check(!r.resume(alien)&&r.pause(alien,true)==null);
    }
    private static void replacementAndLateRetirement() {
        CameraOwnership<Object> r=new CameraOwnership<>();Object old=new Object(),next=new Object();
        CameraOwnership.Activity a=r.createActivity();check(r.resume(a));long first=r.claim(a,old);
        CameraOwnership.Activity b=r.createActivity();check(b.generation>a.generation&&r.resume(b));
        check(!r.resume(a)&&!r.allowed(first,old)&&r.owner()==old&&r.claim(b,next)==0);
        // A completed OS close alone does not retire the registry. Only the
        // exact actual-join owner can make the process slot reusable.
        check(!r.retire(first+1,old)&&!r.retire(first,next)&&r.claim(b,next)==0);
        check(r.retire(first,old));long second=r.claim(b,next);check(second>first&&r.allowed(second,next));
        check(!r.retire(first,old)&&r.pause(a,true)==null&&!r.resume(a)&&r.allowed(second,next));
        check(r.retire(second,next)&&r.claim(a,new Object())==0);
    }
    private static void concurrentClaim() throws Exception {
        for(int i=0;i<100;i++) {
            CameraOwnership<Object> r=new CameraOwnership<>();CameraOwnership.Activity activity=r.createActivity();check(r.resume(activity));
            Object a=new Object(),b=new Object();CountDownLatch go=new CountDownLatch(1);
            AtomicLong one=new AtomicLong(-1),two=new AtomicLong(-1);
            Thread first=new Thread(()->{try{go.await();one.set(r.claim(activity,a));}catch(Exception e){throw new AssertionError(e);}});
            Thread second=new Thread(()->{try{go.await();two.set(r.claim(activity,b));}catch(Exception e){throw new AssertionError(e);}});
            first.start();second.start();go.countDown();first.join(1000);second.join(1000);
            check(!first.isAlive()&&!second.isAlive()&&one.get()>=0&&two.get()>=0);
            check((one.get()>0)^(two.get()>0));
            check(r.retire(one.get()>0?one.get():two.get(),one.get()>0?a:b));
        }
    }
    private static void exhaustion() throws Exception {
        CameraOwnership<Object> r=new CameraOwnership<>();
        Field activities=CameraOwnership.class.getDeclaredField("lastActivityGeneration");activities.setAccessible(true);activities.setLong(r,Long.MAX_VALUE-1);
        CameraOwnership.Activity last=r.createActivity();check(last.generation==Long.MAX_VALUE&&r.resume(last));
        try{r.createActivity();throw new AssertionError();}catch(IllegalStateException expected){}
        check(r.activityAllowed(last));
        Field captures=CameraOwnership.class.getDeclaredField("lastCaptureGeneration");captures.setAccessible(true);captures.setLong(r,Long.MAX_VALUE-1);
        Object owner=new Object();long token=r.claim(last,owner);check(token==Long.MAX_VALUE&&r.retire(token,owner));
        check(r.claim(last,new Object())==0&&r.owner()==null);
    }
    public static void main(String[] args) throws Exception {
        claim();pauseAndDestroy();replacementAndLateRetirement();concurrentClaim();exhaustion();
        System.out.println("CameraOwnership: 5 groups passed (exact owner, lifecycle, recreation/stale tokens, 100 claim races, exhaustion)");
    }
}
