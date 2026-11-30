package org.localtake.studio;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;
public final class InputTest {
    private static void check(boolean ok){if(!ok)throw new AssertionError();}
    private static void reject(byte[] bytes,int capacity){byte[] guard=new byte[capacity];Arrays.fill(guard,(byte)0xA5);ByteBuffer dst=ByteBuffer.wrap(guard);try{VideoDecoderInput.copy(dst,bytes);throw new AssertionError("accepted invalid AVC");}catch(IllegalArgumentException expected){}check(dst.position()==0);for(byte b:guard)check(b==(byte)0xA5);}
    public static void main(String[] args){
        byte[] input={0,0,0,2,0x65,(byte)0x80,0,0,0,3,0x41,(byte)0xAA,(byte)0x80};
        byte[] expected={0,0,0,1,0x65,(byte)0x80,0,0,0,1,0x41,(byte)0xAA,(byte)0x80};byte[] original=input.clone();
        for(ByteOrder order:new ByteOrder[]{ByteOrder.LITTLE_ENDIAN,ByteOrder.BIG_ENDIAN}){byte[] guard=new byte[input.length+6];Arrays.fill(guard,(byte)0xA5);ByteBuffer dst=ByteBuffer.wrap(guard).order(order);dst.position(3);dst.limit(guard.length-3);VideoDecoderInput.copy(dst,input);check(dst.position()==input.length+3);check(Arrays.equals(Arrays.copyOfRange(guard,3,guard.length-3),expected));for(int i:new int[]{0,1,2,guard.length-3,guard.length-2,guard.length-1})check(guard[i]==(byte)0xA5);}
        check(Arrays.equals(input,original));
        for(byte[] bad:new byte[][]{null,new byte[0],{0,0,0},{0,0,0,0},{0,0,0,2,0x65},{-1,-1,-1,-1},{0,0,0,1,0x65,0}})reject(bad,64);
        reject(input,input.length-1);reject(new byte[1024*1024+1],32);byte[] many=new byte[257*5];for(int i=0;i<257;i++){many[i*5+3]=1;many[i*5+4]=0x65;}reject(many,many.length);
        System.out.println("PASS decoderInputGroups=3 (endianness/canaries, atomic invalid input, budgets/source)");
    }
}
