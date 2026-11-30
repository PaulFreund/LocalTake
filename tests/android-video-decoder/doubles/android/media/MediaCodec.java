package android.media;
import java.util.ArrayDeque;
import java.util.HashMap;
import java.util.Map;
/** Test-only scripted API boundary. No MediaCodec implementation or decoding. */
public final class MediaCodec {
    public static final class BufferInfo {public int size,offset,flags;public long presentationTimeUs;}
    private static final class Entry {
        final MediaFormat format;final Image image;final long token;
        Entry(MediaFormat f,Image i,long t){format=f;image=i;token=t;}
    }
    private final Map<Integer,Entry> entries=new HashMap<Integer,Entry>();
    private final ArrayDeque<Integer> queue=new ArrayDeque<Integer>();
    private int held=-1;
    public MediaFormat global;public int indexedReads,globalReads,releases,codecReleases,dequeues,imageReads;
    public void add(int index,MediaFormat format,Image image,long token){entries.put(index,new Entry(format,image,token));queue.add(index);}
    public void changed(){queue.add(-2);}
    public int dequeueOutputBuffer(BufferInfo info,long timeout){
        if(held!=-1)throw new AssertionError("leased codec buffer");dequeues++;
        if(queue.isEmpty())return -1;int index=queue.remove();if(index<0)return index;
        Entry e=entries.get(index);held=index;info.size=80*80*3/2;info.offset=0;info.flags=0;info.presentationTimeUs=e.token;return index;
    }
    public MediaFormat getOutputFormat(){globalReads++;return global;}
    public MediaFormat getOutputFormat(int index){if(index!=held)throw new AssertionError("wrong format lease");indexedReads++;return entries.get(index).format;}
    public Image getOutputImage(int index){if(index!=held)throw new AssertionError("wrong image lease");imageReads++;return entries.get(index).image;}
    public void releaseOutputBuffer(int index,boolean render){if(index!=held||render)throw new AssertionError("wrong output release");held=-1;entries.remove(index);releases++;}
    public void stop(){} public void release(){if(held!=-1||++codecReleases!=1)throw new AssertionError("codec release");}
}
