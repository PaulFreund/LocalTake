package org.localtake.studio;

/** JVM-only name-boundary checks; never calls an Android service. */
public final class AudioInventoryTest {
    static void equal(String expected,String actual) {
        if(!expected.equals(actual))throw new AssertionError("name boundary changed");
    }
    static String ascii(int count) {
        StringBuilder result=new StringBuilder();while(result.length()<count)result.append('x');
        return result.toString();
    }
    static void validUtf16(String value) {
        for(int i=0;i<value.length();i++) {
            char c=value.charAt(i);
            if(Character.isHighSurrogate(c)) {
                if(++i>=value.length()||!Character.isLowSurrogate(value.charAt(i)))throw new AssertionError("split pair");
            }else if(Character.isLowSurrogate(c))throw new AssertionError("orphan low surrogate");
        }
    }
    public static void main(String[] ignored) {
        equal("",AudioInventory.boundedName(null));
        equal("",AudioInventory.boundedName(""));
        equal("Device\t\n\u2028\u2029",AudioInventory.boundedName(new StringBuilder("Device\t\n\u2028\u2029")));
        equal(ascii(512),AudioInventory.boundedName(ascii(512)));
        equal(ascii(512),AudioInventory.boundedName(ascii(4096)));
        String face="\ud83d\ude00";
        equal(ascii(510)+face,AudioInventory.boundedName(ascii(510)+face));
        equal(ascii(510)+face,AudioInventory.boundedName(ascii(510)+face+"tail"));
        equal(ascii(511),AudioInventory.boundedName(ascii(511)+face+"tail"));
        StringBuilder many=new StringBuilder();for(int i=0;i<512;i++)many.append(face);
        String bounded=AudioInventory.boundedName(many);validUtf16(bounded);
        if(bounded.length()!=512||bounded.codePointCount(0,bounded.length())!=256)throw new AssertionError("unicode bound");
        System.out.println("PASS groups=3 androidServiceCalls=0");
    }
}
