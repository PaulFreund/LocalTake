package org.localtake.studio;

/** One process slot. Lifecycle revokes authority; only an exact joined owner
 * retires the slot. Tokens never wrap and old Activities cannot become current. */
final class CameraOwnership<T> {
    static final class Activity {
        final long generation;
        private final CameraOwnership<?> registry;
        private boolean resumed,destroyed;
        private Activity(CameraOwnership<?> registry,long generation) {
            this.registry=registry;this.generation=generation;
        }
    }
    private long lastActivityGeneration,lastCaptureGeneration;
    private Activity current,ownerActivity;
    private T owner;
    private long ownerGeneration;

    synchronized Activity createActivity() {
        if(lastActivityGeneration==Long.MAX_VALUE)throw new IllegalStateException("Camera Activity generation exhausted");
        Activity value=new Activity(this,++lastActivityGeneration);
        if(current!=null)current.resumed=false;
        current=value;return value;
    }
    synchronized boolean resume(Activity value) {
        if(value==null||value!=current||value.destroyed)return false;
        value.resumed=true;return true;
    }
    synchronized T pause(Activity value,boolean destroyed) {
        if(value==null||value.registry!=this)return null;
        value.resumed=false;value.destroyed|=destroyed;
        return value==ownerActivity?owner:null;
    }
    synchronized boolean activityAllowed(Activity value) {
        return value!=null&&value==current&&value.resumed&&!value.destroyed;
    }
    synchronized T owner() {return owner;}
    synchronized long claim(Activity activity,T value) {
        if(value==null||owner!=null||!activityAllowed(activity)||lastCaptureGeneration==Long.MAX_VALUE)return 0;
        owner=value;ownerActivity=activity;ownerGeneration=++lastCaptureGeneration;
        return ownerGeneration;
    }
    synchronized boolean allowed(long generation,T value) {
        return value!=null&&value==owner&&generation==ownerGeneration&&activityAllowed(ownerActivity);
    }
    // Caller must first confirm actual OS close and callback-thread join.
    synchronized boolean retire(long generation,T value) {
        if(value==null||value!=owner||generation!=ownerGeneration)return false;
        owner=null;ownerActivity=null;ownerGeneration=0;return true;
    }
}
