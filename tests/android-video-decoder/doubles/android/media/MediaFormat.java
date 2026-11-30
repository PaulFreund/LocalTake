package android.media;
import java.util.HashMap;
import java.util.Map;
/** Scripted per-buffer values. The product class is compiled against real SDK. */
public final class MediaFormat {
    private final Map<String,Object> values=new HashMap<String,Object>();
    public void setInteger(String key,int value){values.put(key,Integer.valueOf(value));}
    public void setString(String key,String value){values.put(key,value);}
    public boolean containsKey(String key){return values.containsKey(key);}
    public int getInteger(String key){return ((Integer)values.get(key)).intValue();}
}
