package org.localtake.studio;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;
public final class DecoderBytesTest {
    private static void check(boolean value){if(!value)throw new AssertionError();}
    private static void reject(byte[] bytes,int capacity){try{DecoderCheck.annexB(ByteBuffer.allocate(capacity),bytes);throw new AssertionError("accepted bad lengths");}catch(IllegalArgumentException expected){}}
    public static void main(String[] args){
        byte[] input={0,0,0,2,0x65,(byte)0x80,0,0,0,3,0x41,(byte)0xAA,(byte)0x80};
        byte[] expected={0,0,0,1,0x65,(byte)0x80,0,0,0,1,0x41,(byte)0xAA,(byte)0x80};
        byte[] original=input.clone();
        for(ByteOrder order:new ByteOrder[]{ByteOrder.LITTLE_ENDIAN,ByteOrder.BIG_ENDIAN}){
            byte[] storage=new byte[input.length+6];Arrays.fill(storage,(byte)0xA5);
            ByteBuffer destination=ByteBuffer.wrap(storage).order(order);destination.position(3);destination.limit(storage.length-3);
            DecoderCheck.annexB(destination,input);check(destination.position()==input.length+3);
            check(Arrays.equals(Arrays.copyOfRange(storage,3,storage.length-3),expected));
            for(int i:new int[]{0,1,2,storage.length-3,storage.length-2,storage.length-1})check(storage[i]==(byte)0xA5);
        }
        check(Arrays.equals(input,original));
        for(byte[] bytes:new byte[][]{new byte[0],{0,0,0},{0,0,0,0},{0,0,0,2,0x65},{-1,-1,-1,-1},{0,0,0,1,0x65,0}})reject(bytes,100);
        reject(input,input.length-1);reject(new byte[65537],65537);
        byte[] many=new byte[257*5];for(int i=0;i<257;i++){many[i*5+3]=1;many[i*5+4]=0x65;}reject(many,many.length);
        System.out.println("PASS decoderByteGroups=3 (endianness/canaries, invalid lengths, budgets/source)");
    }
}
