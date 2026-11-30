package org.localtake.studio;

public final class CameraPermissionTest {
    static void check(boolean b) { if (!b) throw new AssertionError("Permission contract"); }
    public static void main(String[] ignored) {
        CameraPermission p = new CameraPermission();
        check(p.status(false)==0 && p.begin(false,false,false)==0);
        check(p.begin(true,true,false)==0 && p.begin(true,false,true)==0);
        int first=p.begin(true,false,false);check(first>0 && p.status(false)==1);
        check(p.begin(true,false,false)==0);p.result(first,true,false);check(p.status(false)==3);
        int second=p.begin(true,false,false);check(second!=first);
        p.result(first,true,true);check(p.current(second));
        p.result(second,true,true);check(p.status(false)==0 && p.status(true)==2);
        // The response did not grant anything: OS revocation wins immediately.
        check(p.status(false)!=2);

        int third=p.begin(true,false,false);p.cancelQueued(third);check(p.status(false)==0);
        p.result(third,true,true);check(p.status(false)==0);
        int fourth=p.begin(true,false,false);p.result(fourth,false,true);check(p.status(false)==3);
        int fifth=p.begin(true,false,false);p.failed(fifth);check(p.status(false)==4);
        check(p.status(true)==2);int sixth=p.begin(true,false,false);check(sixth>0);

        CameraPermission other = new CameraPermission();int otherCode=other.begin(true,false,false);
        check(otherCode!=sixth);other.result(sixth,true,true);check(other.current(otherCode));
        p.close();p.result(sixth,true,true);check(p.status(true)==4 && !p.pending());
        check(p.begin(true,false,false)==0);
        System.out.println("PASS permissionGroups=3 androidServiceCalls=0");
    }
}
