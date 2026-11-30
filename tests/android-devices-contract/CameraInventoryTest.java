package org.localtake.studio;

/** Exercises the production encoder without calling Android camera services. */
public final class CameraInventoryTest {
    static void equal(String a, String b) { if (!a.equals(b)) throw new AssertionError("Camera row mismatch"); }
    static void rejects(String id, Integer facing) {
        try { CameraInventory.row(id, facing); } catch (IllegalStateException expected) { return; }
        throw new AssertionError("Invalid camera entry accepted");
    }
    static String repeat(String value, int count) { StringBuilder b=new StringBuilder();for(int i=0;i<count;i++)b.append(value);return b.toString(); }
    public static void main(String[] ignored) {
        equal("android-camera:30\t1", CameraInventory.row("0", 1));
        equal("android-camera:7573622fce94f09f9880\t2", CameraInventory.row("usb/\u0394\ud83d\ude00", 2));
        equal("android-camera:31\t-1", CameraInventory.row("1", null));
        equal("android-camera:78\t999", CameraInventory.row("x", 999));
        rejects(null,0);rejects("",0);rejects("a\0b",0);rejects("\ud800",0);rejects("\udc00",0);rejects("x",-1);
        CameraInventory.row(repeat("a",256),0);rejects(repeat("a",257),0);
        CameraInventory.row(repeat("\u4e2d",170),0);rejects(repeat("\u4e2d",171),0);
        System.out.println("PASS cameraGroups=3 androidServiceCalls=0");
    }
}
