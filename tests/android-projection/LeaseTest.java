package org.localtake.studio;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Actual production lease/registry tests; no Android runtime or SDK stubs run. */
public final class LeaseTest {
    private static int groups;
    private static void check(boolean value) {if(!value)throw new AssertionError();}
    private static void rejects(Runnable action) {
        try{action.run();throw new AssertionError("operation unexpectedly accepted");}
        catch(IllegalStateException expected){}
    }
    private static void run(String name,Runnable test) {test.run();groups++;System.out.println("PASS "+name);}
    private static ProjectionLease ready(ProjectionLease.Registry registry,Object service) {
        ProjectionLease value=registry.begin(new Object());check(value!=null);
        check(value.result(true));check(value.requestService());check(value.attachService(service));
        check(value.foreground(service));check(value.claim(value.token));return value;
    }
    private static void retire(ProjectionLease.Registry registry,ProjectionLease value,Object service) {
        value.stop(ProjectionLease.STOP);value.sdkClosed();check(value.serviceGone(service));check(registry.retire(value));
    }
    public static void main(String[] args) throws Exception {
        run("consent-and-foreground-precede-one-owner-claim",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease v=r.begin(new Object());Object service=new Object();
            check(!v.claim(v.token)&&!v.requestService()&&!v.attachService(service));
            check(v.awaitingResult()&&v.result(true)&&!v.awaitingResult()&&v.consented());
            check(!v.result(true)&&v.requestService()&&!v.requestService()&&!v.claim(v.token));
            check(v.attachService(service)&&!v.attachService(service)&&!v.foreground(new Object()));
            check(!v.claim(v.token)&&v.foreground(service)&&v.claim(v.token)&&!v.claim(v.token));retire(r,v,service);
        });
        run("denied-grant-never-starts-service-or-capture",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease v=r.begin(new Object());
            check(!v.result(false)&&!v.requestService()&&!v.claim(v.token)&&v.error()==ProjectionLease.ACCESS);
            check(r.retire(v)&&r.begin(new Object())!=null);
        });
        run("cancelled-before-launch-and-old-result-cannot-own-next-generation",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease old=r.begin(new Object());old.stop(ProjectionLease.STOP);check(r.retire(old));
            ProjectionLease next=r.begin(new Object());check(next.token>old.token&&next.requestCode>old.requestCode);
            check(!old.result(true)&&!old.claim(old.token)&&!r.retire(old)&&r.current(next)&&r.find(r.incarnation,old.token)==null);
        });
        run("unknown-service-start-remains-quarantined",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease v=r.begin(new Object());
            check(v.result(true)&&v.requestService());v.stop(ProjectionLease.ACCESS);
            check(!v.claim(v.token)&&!v.retirable()&&!r.retire(v)&&r.begin(new Object())==null);
        });
        run("late-service-after-cancel-still-needs-destroy-ack",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease v=r.begin(new Object());Object service=new Object();
            check(v.result(true)&&v.requestService());v.stop(ProjectionLease.STOP);
            check(v.attachService(service)&&!v.foreground(service)&&v.mayFinishService()&&!v.claim(v.token));
            check(!r.retire(v)&&v.serviceGone(service)&&r.retire(v));
        });
        run("sdk-close-does-not-pretend-service-destroyed",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
            v.stop(ProjectionLease.STOP);check(!v.mayFinishService());v.sdkClosed();
            check(v.nativeClosed()&&v.mayFinishService()&&!v.retirable()&&!r.retire(v));check(v.serviceGone(service)&&r.retire(v));
        });
        run("service-loss-keeps-native-owner-until-sdk-close",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
            check(v.serviceGone(service)&&v.error()==ProjectionLease.LIFECYCLE&&!v.retirable()&&!r.retire(v));
            v.sdkClosed();check(r.retire(v));
        });
        run("wrong-service-cannot-release-exact-owner",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
            v.stop(ProjectionLease.STOP);v.sdkClosed();check(!v.serviceGone(new Object())&&!r.retire(v));
            check(v.serviceGone(service)&&r.retire(v)&&!r.retire(null));
        });
        run("geometry-and-initial-visible-callback-required",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
            check(!v.prepared()&&!v.activate());v.geometry(1280,720);check(!v.prepared());
            v.visibility(true);check(v.prepared()&&v.activate()&&v.running());retire(r,v,service);
        });
        run("unsupported-capture-size-never-silently-rescales",()->{
            for(int[] size:new int[][]{{0,16},{16,0},{15,16},{16,15},{17,16},{16,17},{3842,16},{16,3842},{2162,2162},{2162,3840},{3840,2162},{Integer.MAX_VALUE,Integer.MAX_VALUE}}){
                ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
                v.geometry(size[0],size[1]);v.visibility(true);check(v.error()==ProjectionLease.SIZE&&!v.prepared());retire(r,v,service);
            }
        });
        run("landscape-and-portrait-keep-exact-size-with-same-pixel-budget",()->{
            for(int[] size:new int[][]{{16,16},{3840,2160},{2160,3840},{1080,2400},{1440,3120},{2160,2160},{16,2162},{16,3840},{3840,16}}){
                ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
                v.geometry(size[0],size[1]);v.visibility(true);
                check(v.error()==0&&v.width()==size[0]&&v.height()==size[1]&&v.prepared()&&v.activate());
                check((long)v.width()*v.height()<=8294400L);retire(r,v,service);
            }
        });
        run("rotation-ends-portrait-grant-without-in-place-resize-or-revival",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
            v.geometry(1080,2400);v.visibility(true);check(v.activate());v.geometry(2400,1080);
            check(v.error()==ProjectionLease.SIZE&&!v.running()&&v.width()==1080&&v.height()==2400);
            v.geometry(1080,2400);v.visibility(true);check(!v.prepared()&&!v.activate()&&!r.retire(v));retire(r,v,service);
        });
        run("changed-size-is-terminal-even-before-first-image",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
            v.geometry(1280,720);v.geometry(1280,720);check(v.error()==0);v.geometry(1920,1080);v.geometry(1280,720);
            check(v.error()==ProjectionLease.SIZE);retire(r,v,service);
        });
        run("hidden-source-does-not-auto-resume-old-grant",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
            v.geometry(16,16);v.visibility(false);v.visibility(true);check(v.error()==ProjectionLease.HIDDEN&&!v.activate());retire(r,v,service);
        });
        run("pause-resume-keeps-same-claimed-owner",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);
            v.geometry(3840,2160);v.visibility(true);check(v.activate()&&v.pause()&&!v.running());
            check(!v.claim(v.token)&&v.activate()&&v.running());retire(r,v,service);
        });
        run("one-exact-image-lease-with-no-foreign-or-double-release",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);Object image=new Object();
            v.geometry(16,16);v.visibility(true);check(v.activate());v.hold(image);
            rejects(()->v.hold(new Object()));rejects(()->v.released(new Object()));check(!v.pause()&&v.hasImage());
            check(v.released(image)&&!v.hasImage());rejects(()->v.released(image));check(v.pause());retire(r,v,service);
        });
        run("stop-racing-acquire-retains-image-and-rejects-publication",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);Object image=new Object();
            v.geometry(16,16);v.visibility(true);check(v.activate());v.stop(ProjectionLease.ACCESS);v.hold(image);
            check(v.hasImage()&&!v.mayFinishService()&&!r.retire(v));check(!v.released(image));retire(r,v,service);
        });
        run("first-error-and-stale-callbacks-cannot-poison-next-owner",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease old=ready(r,service);
            old.stop(ProjectionLease.ACCESS);old.stop(ProjectionLease.NATIVE);check(old.error()==ProjectionLease.ACCESS);retire(r,old,service);
            ProjectionLease next=r.begin(new Object());old.geometry(0,0);old.visibility(false);old.serviceGone(service);
            check(r.current(next)&&next.error()==0&&!r.retire(old));
        });
        run("request-and-token-counters-never-wrap-or-reuse",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry(14999,Long.MAX_VALUE);Object service=new Object();ProjectionLease last=ready(r,service);
            check(last.requestCode==14999&&last.token==Long.MAX_VALUE);retire(r,last,service);check(r.begin(new Object())==null);
            check(new ProjectionLease.Registry(15000,1).begin(new Object())==null&&new ProjectionLease.Registry(1,0).begin(new Object())==null);
        });
        run("persisted-request-code-skips-old-process-results",()->{
            ProjectionLease.Registry oldProcess=new ProjectionLease.Registry();ProjectionLease old=oldProcess.begin(new Object(),1030);
            ProjectionLease.Registry restarted=new ProjectionLease.Registry();ProjectionLease next=restarted.begin(new Object(),1031);
            check(old.requestCode==1030&&next.requestCode==1031&&old.requestCode!=next.requestCode);
            check(restarted.find(oldProcess.incarnation,next.token)==null&&restarted.find(restarted.incarnation,next.token)==next);
        });
        run("request-code-range-is-disjoint-and-fails-on-rollback-or-exhaustion",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease v=r.begin(new Object(),14999);
            check(v.requestCode<15510&&v.requestCode<16000);v.stop(ProjectionLease.STOP);check(r.retire(v));
            check(r.begin(new Object(),14999)==null&&r.begin(new Object(),15510)==null&&r.begin(new Object(),32768)==null);
            ProjectionLease.Registry fresh=new ProjectionLease.Registry();check(fresh.begin(new Object(),0)==null&&fresh.begin(new Object(),15000)==null);
        });
        run("unknown-process-service-command-cannot-attach-current-grant",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease v=r.begin(new Object());
            check(r.find(null,v.token)==null&&r.find("foreign",v.token)==null&&r.find(r.incarnation,v.token)==v);
        });
        run("claim-requires-ready-exact-positive-token-once",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=r.begin(new Object());
            check(!v.readyToClaim()&&!v.claim(v.token));
            check(v.result(true)&&v.requestService()&&v.attachService(service)&&!v.readyToClaim());
            check(v.foreground(service)&&v.readyToClaim());
            check(!v.claim(0)&&!v.claim(-v.token)&&!v.claim(v.token+1)&&v.readyToClaim());
            check(v.claim(v.token)&&!v.readyToClaim()&&!v.claim(v.token));retire(r,v,service);
        });
        run("old-start-token-cannot-consume-new-ready-grant",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object oldService=new Object();ProjectionLease old=ready(r,oldService);long token=old.token;
            retire(r,old,oldService);Object service=new Object();ProjectionLease v=r.begin(new Object());
            check(v.result(true)&&v.requestService()&&v.attachService(service)&&v.foreground(service));
            check(v.token!=token&&!v.claim(token)&&v.readyToClaim()&&v.claim(v.token));retire(r,v,service);
        });
        run("sdk-and-image-operations-reject-foreign-thread",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=ready(r,service);Throwable[] failure=new Throwable[1];
            Thread thread=new Thread(()->{try{rejects(v::requireOwner);rejects(v::sdkClosed);rejects(v::pause);rejects(()->v.hold(new Object()));}catch(Throwable error){failure[0]=error;}});
            thread.start();try{thread.join();}catch(InterruptedException error){throw new AssertionError(error);}check(failure[0]==null);retire(r,v,service);
        });
        run("cancelled-launched-dialog-keeps-slot-until-real-result",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease old=r.begin(new Object());
            check(old.launch()&&!old.launch()&&old.dialogPending());old.stop(ProjectionLease.STOP);
            check(old.dialogPending()&&!old.retirable()&&!r.retire(old)&&r.begin(new Object())==null);
            check(!old.result(true)&&!old.dialogPending()&&old.error()==ProjectionLease.STOP&&r.retire(old));
            ProjectionLease next=r.begin(new Object());check(next!=null&&!old.result(true)&&next.error()==0);
        });
        run("cancel-before-queued-launch-cannot-launch-new-generation",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease old=r.begin(new Object());
            old.stop(ProjectionLease.STOP);check(r.retire(old));ProjectionLease next=r.begin(new Object());
            check(!old.launch()&&!r.current(old)&&r.current(next)&&next.error()==0&&next.launch());
        });
        run("activity-destroy-acknowledges-unclaimed-dialog-owner",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease v=r.begin(new Object());
            check(v.launch()&&v.dialogPending());v.activityGone();check(!v.dialogPending()&&!v.launch()&&r.retire(v));
        });
        run("activity-destroy-never-invents-service-destroy",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();ProjectionLease v=r.begin(new Object());Object service=new Object();
            check(v.launch()&&v.result(true)&&v.requestService());v.activityGone();
            check(!v.retirable()&&!r.retire(v)&&v.attachService(service));check(v.serviceGone(service)&&r.retire(v));
        });
        run("stale-cancel-token-cannot-stop-current-grant",()->{
            ProjectionLease.Registry r=new ProjectionLease.Registry();Object oldService=new Object();ProjectionLease old=ready(r,oldService);long token=old.token;retire(r,old,oldService);
            Object service=new Object();ProjectionLease v=ready(r,service);
            check(!v.stop(token,ProjectionLease.STOP)&&!v.stop(0,ProjectionLease.STOP)&&!v.stop(-v.token,ProjectionLease.STOP)&&v.error()==0);
            check(v.stop(v.token,ProjectionLease.STOP)&&v.error()==ProjectionLease.STOP);retire(r,v,service);
        });
        // Model the actual NativeActivity wait graph: the main thread must be
        // allowed to withhold service.onDestroy until the native owner joins.
        ProjectionLease.Registry destroyRegistry=new ProjectionLease.Registry();Object destroyService=new Object();ProjectionLease destroyLease=destroyRegistry.begin(new Object());
        check(destroyLease.result(true)&&destroyLease.requestService()&&destroyLease.attachService(destroyService)&&destroyLease.foreground(destroyService));
        Throwable[] destroyFailure=new Throwable[1];CountDownLatch nativeEnded=new CountDownLatch(1);
        Thread nativeOwner=new Thread(()->{try{check(destroyLease.claim(destroyLease.token));destroyLease.stop(ProjectionLease.STOP);destroyLease.sdkClosed();check(destroyLease.nativeClosed()&&!destroyLease.retirable());}catch(Throwable error){destroyFailure[0]=error;}finally{nativeEnded.countDown();}});
        nativeOwner.start();check(nativeEnded.await(3,TimeUnit.SECONDS));nativeOwner.join();check(destroyFailure[0]==null&&!destroyLease.retirable()&&destroyRegistry.begin(new Object())==null);
        check(destroyLease.serviceGone(destroyService)&&destroyRegistry.retire(destroyLease));groups++;System.out.println("PASS native-SDK-owner-joins-before-main-service-destroy");
        // Actual condition wait on its owner thread; callback wakes without any
        // SDK work/cleanup on the signalling thread.
        CountDownLatch waiting=new CountDownLatch(1),finished=new CountDownLatch(1);Throwable[] failure=new Throwable[1];
        ProjectionLease.Registry r=new ProjectionLease.Registry();Object service=new Object();ProjectionLease v=r.begin(new Object());
        check(v.result(true)&&v.requestService()&&v.attachService(service)&&v.foreground(service));
        Thread thread=new Thread(()->{try{check(v.claim(v.token));long observed=v.event();waiting.countDown();v.await(observed,2000);check(v.error()==ProjectionLease.ACCESS);v.sdkClosed();}catch(Throwable error){failure[0]=error;}finally{finished.countDown();}});
        thread.start();check(waiting.await(2,TimeUnit.SECONDS));v.stop(ProjectionLease.ACCESS);check(finished.await(3,TimeUnit.SECONDS));thread.join();check(failure[0]==null);check(v.serviceGone(service)&&r.retire(v));groups++;System.out.println("PASS callback-wakes-actual-owner-wait");
        System.out.println("PASS projectionLeaseGroups="+groups+" (actual production state; no Android runtime)");
    }
}
