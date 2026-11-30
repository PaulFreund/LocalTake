package org.localtake.studio;

import java.util.UUID;

/** Process-local screen authority and Image lease. No Android calls here.
 * Callback threads only change state/wake; SDK/image cleanup stays on owner. */
final class ProjectionLease {
    static final int STOP=1, ACCESS=2, SIZE=3, HIDDEN=4, LIFECYCLE=5, NATIVE=6;
    static final class Registry {
        final String incarnation=UUID.randomUUID().toString();
        private int nextCode=1;
        private long nextToken=1;
        private ProjectionLease current;
        synchronized ProjectionLease begin(Object activity) {
            return begin(activity,nextCode);
        }
        synchronized boolean available() {return current==null&&nextCode<=14999&&nextToken>0;}
        synchronized ProjectionLease begin(Object activity,int code) {
            if(activity==null||!available()||code<nextCode||code<1||code>14999)return null;
            ProjectionLease value=new ProjectionLease(activity,code,nextToken);nextCode=code+1;
            nextToken=nextToken==Long.MAX_VALUE?0:nextToken+1;
            current=value;return value;
        }
        synchronized ProjectionLease find(String process,long token) {
            return incarnation.equals(process)&&current!=null&&current.token==token?current:null;
        }
        synchronized boolean current(ProjectionLease value) {return value!=null&&current==value;}
        synchronized boolean retire(ProjectionLease value) {
            if(value==null||current!=value||!value.retirable())return false;
            current=null;return true;
        }
        Registry() {}
        Registry(int code,long token) {nextCode=code;nextToken=token;}
    }
    final Object activity;
    final int requestCode;
    final long token;
    private boolean result,consent,dialogStarted,activityGone,serviceRequested,foreground,serviceGone,claimed,sdkClosed;
    private Object service,image;
    private Thread owner;
    private int error,width,height;
    private boolean visibleKnown,visible,active;
    private long event;
    private ProjectionLease(Object activity,int code,long token) {this.activity=activity;requestCode=code;this.token=token;}
    synchronized boolean result(boolean approved) {
        if(result)return false;
        result=true;changed();
        if(error!=0)return false;
        consent=approved;
        if(!approved)stop(ACCESS);
        return approved;
    }
    synchronized boolean awaitingResult() {return !result&&error==0;}
    synchronized boolean launch() {
        if(dialogStarted||result||activityGone||error!=0)return false;
        dialogStarted=true;changed();return true;
    }
    synchronized boolean dialogPending() {return dialogStarted&&!result&&!activityGone;}
    synchronized void activityGone() {activityGone=true;stop(LIFECYCLE);}
    synchronized boolean consented() {return consent&&error==0;}
    synchronized boolean requestService() {
        if(!consent||serviceRequested||error!=0)return false;
        serviceRequested=true;changed();return true;
    }
    synchronized boolean attachService(Object value) {
        if(!serviceRequested||value==null||service!=null)return false;
        service=value;return true;
    }
    synchronized boolean foreground(Object value) {
        if(service!=value||value==null||serviceGone)return false;
        foreground=true;changed();return error==0;
    }
    synchronized boolean readyToClaim() {return foreground&&!serviceGone&&!claimed&&error==0;}
    synchronized boolean claim(long expectedToken) {
        if(expectedToken!=token||!readyToClaim())return false;
        claimed=true;owner=Thread.currentThread();changed();return true;
    }
    synchronized void requireOwner() {
        if(owner!=Thread.currentThread())throw new IllegalStateException("Screen outside native owner");
    }
    synchronized void geometry(int w,int h) {
        if(error!=0)return;
        // Same rectangle/pixel budget in either orientation; never rescale.
        if(w<16||h<16||Math.max(w,h)>3840||Math.min(w,h)>2160||(w&1)!=0||(h&1)!=0)stop(SIZE);
        else if(width==0){width=w;height=h;changed();}
        else if(width!=w||height!=h)stop(SIZE);
    }
    synchronized void visibility(boolean value) {
        if(error!=0)return;
        visibleKnown=true;visible=value;
        if(!value)stop(HIDDEN);else changed();
    }
    synchronized boolean prepared() {return width>0&&visibleKnown&&visible&&error==0;}
    synchronized int width() {return width;}
    synchronized int height() {return height;}
    synchronized boolean activate() {
        requireOwner();if(!prepared()||image!=null)return false;
        active=true;changed();return true;
    }
    synchronized boolean pause() {
        requireOwner();if(image!=null)return false;
        active=false;changed();return error==0;
    }
    synchronized boolean running() {return active&&prepared();}
    synchronized void hold(Object value) {
        requireOwner();
        // A stop may race the native acquire. Retain that exact image anyway,
        // so Rust consumes/closes it, then rejects publication in released().
        if(value==null||image!=null)throw new IllegalStateException("Screen Image lease mismatch");
        image=value;
    }
    synchronized boolean released(Object value) {
        requireOwner();
        if(value==null||image!=value)throw new IllegalStateException("Screen Image release mismatch");
        image=null;changed();return running();
    }
    synchronized boolean hasImage() {return image!=null;}
    synchronized void stop(int reason) {
        if(error==0)error=reason==0?STOP:reason;
        active=false;changed();
    }
    synchronized boolean stop(long expectedToken,int reason) {
        if(expectedToken<=0||expectedToken!=token)return false;
        stop(reason);return true;
    }
    synchronized int error() {return error;}
    synchronized void sdkClosed() {
        requireOwner();sdkClosed=true;image=null;stop(STOP);
    }
    synchronized boolean nativeClosed() {requireOwner();return sdkClosed;}
    synchronized boolean serviceGone(Object value) {
        if(value==null||service!=value)return false;
        serviceGone=true;foreground=false;stop(LIFECYCLE);return true;
    }
    synchronized boolean retirable() {return error!=0&&!dialogPending()&&(!serviceRequested||serviceGone)&&(!claimed||sdkClosed);}
    synchronized boolean mayFinishService() {return error!=0&&(!claimed||sdkClosed);}
    synchronized long event() {return event;}
    synchronized void changed() {event++;notifyAll();}
    synchronized void await(long observed,int millis) throws InterruptedException {
        requireOwner();if(millis<0||millis>10000)throw new IllegalArgumentException("Screen wait budget");
        if(millis>0&&event==observed)wait(millis);
    }
}
