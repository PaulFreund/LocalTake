package org.localtake.studio;

import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.os.Build;
import org.json.JSONArray;
import org.json.JSONObject;

/** Real SDK check for the explicitly owned API36 software AVD. No media input. */
public final class OpenProfileCheck {
    private static final JSONArray results=new JSONArray();
    private static void check(boolean value,String message){if(!value)throw new AssertionError(message);}
    private static void open(int width,int height,int bitrate,String name,boolean supported)throws Exception {
        VideoEncoder codec=null;
        JSONObject row=new JSONObject().put("width",width).put("height",height).put("bitrate",bitrate)
            .put("exactName",name==null?JSONObject.NULL:name).put("expectedSupported",supported);
        try {
            codec=VideoEncoder.openScreen(width,height,30,bitrate,name);
            check((codec!=null)==supported,"Exact capability result");
            row.put("returnedNull",codec==null);
            if(codec!=null)row.put("codec",codec.codecName());
        } finally {
            if(codec!=null){codec.close();check(codec.closed(),"Actual codec close");row.put("closed",true);}
        }
        results.put(row);
    }
    private static void invalidName(String name)throws Exception {
        boolean thrown=false;VideoEncoder codec=null;
        try {codec=VideoEncoder.openScreen(1280,720,30,8000000,name);}
        catch(Exception operational){thrown=true;results.put(new JSONObject().put("invalidNameThrows",true).put("errorClass",operational.getClass().getName()));}
        finally {if(codec!=null)codec.close();}
        check(thrown,"Invalid name must throw, not signal unsupported profile");
    }
    public static void main(String[] args)throws Exception {
        check("ranchu".equals(Build.HARDWARE)&&Build.VERSION.SDK_INT==36
            &&Build.FINGERPRINT.startsWith("google/sdk_gphone64_x86_64/"),"Owned software AVD only");
        String software=null;
        for(MediaCodecInfo info:new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos()){
            if(!info.isEncoder()||info.isHardwareAccelerated())continue;
            for(String type:info.getSupportedTypes())if("video/avc".equals(type)){
                check(info.getCapabilitiesForType(type).getVideoCapabilities().getBitrateRange().getUpper()<20000000,"Expected software bitrate bound");
                if(software==null)software=info.getName();
            }
        }
        check(software!=null,"Software AVC encoder required");
        open(720,1280,20000000,null,false);
        open(1280,720,20000000,null,false);
        open(1280,720,20000000,software,false);
        open(1280,720,8000000,null,true);
        open(1280,720,20000000,software,false);
        open(720,1280,8000000,null,true);
        invalidName("");
        invalidName("localtake.missing.codec.for.explicit.failure.check");
        System.out.println(new JSONObject().put("openProfileCases",results).put("normalClient",false).put("noMediaInput",true));
    }
}
