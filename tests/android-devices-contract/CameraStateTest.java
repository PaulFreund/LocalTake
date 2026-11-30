package org.localtake.studio;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

public final class CameraStateTest {
    private static void check(boolean value){if(!value)throw new AssertionError();}
    private static void explicitStart() throws Exception {
        CameraState s=new CameraState();
        check(!s.prepared()&&!s.running()&&!s.requestStart()&&!s.started()&&!s.awaitPrepared(1));
        check(s.configured()&&s.awaitPrepared(1)&&s.prepared()&&!s.running());
        check(!s.configured()&&s.requestStart()&&!s.requestStart()&&s.starting()&&!s.running());
        check(s.started()&&s.running()&&!s.started()&&!s.prepared()&&!s.awaitPrepared(1));
        s.stop();check(!s.running()&&!s.starting()&&!s.configured()&&!s.requestStart()&&!s.started());
    }
    private static void stopEveryPhase() throws Exception {
        for(int phase=0;phase<4;phase++) {
            CameraState s=new CameraState();if(phase>0)check(s.configured());
            if(phase>1)check(s.requestStart());if(phase>2)check(s.started());
            s.stop();s.stop();
            check(!s.awaitPrepared(1)&&!s.configured()&&!s.requestStart()&&!s.started()&&!s.running());
        }
        for(int bad:new int[]{0,-1,10001})try{new CameraState().awaitPrepared(bad);throw new AssertionError();}catch(IllegalArgumentException expected){}
    }
    private static void preparationWake() throws Exception {
        for(boolean prepare:new boolean[]{true,false}) {
            CameraState s=new CameraState();CountDownLatch entered=new CountDownLatch(1);
            AtomicReference<Object> result=new AtomicReference<>();
            Thread t=new Thread(()->{entered.countDown();try{result.set(s.awaitPrepared(10000));}catch(Exception e){result.set(e);}});
            t.start();check(entered.await(1,TimeUnit.SECONDS));
            if(prepare)check(s.configured());else s.stop();
            t.join(1000);check(!t.isAlive()&&Boolean.valueOf(prepare).equals(result.get()));
        }
    }
    private static void racingStop() throws Exception {
        for(int i=0;i<200;i++) {
            CameraState s=new CameraState();check(s.configured());
            CountDownLatch go=new CountDownLatch(1);AtomicReference<Throwable> failure=new AtomicReference<>();
            Thread start=new Thread(()->{try{go.await();if(s.requestStart())s.started();}catch(Throwable e){failure.set(e);}});
            Thread stop=new Thread(()->{try{go.await();s.stop();}catch(Throwable e){failure.set(e);}});
            start.start();stop.start();go.countDown();start.join(1000);stop.join(1000);
            check(!start.isAlive()&&!stop.isAlive()&&failure.get()==null);
            check(!s.running()&&!s.started()&&!s.requestStart()&&!s.configured());
        }
    }
    public static void main(String[] args) throws Exception {
        explicitStart();stopEveryPhase();preparationWake();racingStop();
        System.out.println("CameraState: 4 groups passed (explicit start, terminal stop, notification, 200 stop/start races)");
    }
}
