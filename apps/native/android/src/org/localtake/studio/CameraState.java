package org.localtake.studio;

/** Preparation never submits a frame request. One explicit start, no restart. */
final class CameraState {
    private static final int OPENING=0, PREPARED=1, STARTING=2, RUNNING=3, STOPPED=4;
    private int state=OPENING;

    synchronized boolean configured() {
        if(state!=OPENING)return false;
        state=PREPARED;notifyAll();return true;
    }
    synchronized boolean prepared() {return state==PREPARED;}
    synchronized boolean requestStart() {
        if(state!=PREPARED)return false;
        state=STARTING;return true;
    }
    synchronized boolean starting() {return state==STARTING;}
    synchronized boolean started() {
        if(state!=STARTING)return false;
        state=RUNNING;return true;
    }
    synchronized boolean running() {return state==RUNNING;}
    synchronized void stop() {state=STOPPED;notifyAll();}
    synchronized boolean awaitPrepared(int timeoutMillis) throws InterruptedException {
        if(timeoutMillis<1||timeoutMillis>10000)throw new IllegalArgumentException("Camera prepare budget");
        long end=System.nanoTime()+timeoutMillis*1000000L;
        while(state==OPENING) {
            long left=end-System.nanoTime();if(left<=0)return false;
            wait(left/1000000L,(int)(left%1000000L));
        }
        return state==PREPARED;
    }
}
