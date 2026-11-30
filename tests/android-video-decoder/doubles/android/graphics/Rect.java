package android.graphics;
/** Test-only API double; never packaged in the app. */
public final class Rect {
    public final int left,top,right,bottom;
    public Rect(int l,int t,int r,int b){left=l;top=t;right=r;bottom=b;}
    public int width(){return right-left;} public int height(){return bottom-top;}
}
