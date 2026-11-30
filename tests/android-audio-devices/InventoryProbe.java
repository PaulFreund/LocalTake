package org.localtake.studio;

import android.app.Activity;
import android.content.Context;
import android.os.Bundle;
import android.util.AtomicFile;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;

/** Test-only metadata probe, with the exact production inventory implementation.
 * No audio permission, source, output stream, focus or route operation. */
public final class InventoryProbe extends Activity {
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        final String id=getIntent().getStringExtra("id");
        if(id==null||!id.matches("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")) {
            finish();return;
        }
        final Context context=getApplicationContext();
        final File target=new File(context.getFilesDir(),id+".json");
        if(target.exists()){finish();return;}
        new Thread(()->{
            JSONObject result=new JSONObject();
            try {
                result.put("id",id).put("phase","succeeded")
                    .put("inputs",new JSONArray(AudioInventory.inputs(context)))
                    .put("outputs",new JSONArray(AudioInventory.outputs(context)))
                    .put("repeatInputs",new JSONArray(AudioInventory.inputs(context)))
                    .put("repeatOutputs",new JSONArray(AudioInventory.outputs(context)))
                    .put("pid",android.os.Process.myPid());
            }catch(Exception failure){
                try{result=new JSONObject().put("id",id).put("phase","failed")
                    .put("kind",failure.getClass().getSimpleName());}catch(Exception impossible){throw new IllegalStateException(impossible);}
            }
            AtomicFile atomic=new AtomicFile(target);FileOutputStream out=null;
            try {
                out=atomic.startWrite();out.write(result.toString().getBytes(StandardCharsets.UTF_8));
                out.getFD().sync();atomic.finishWrite(out);
            }catch(Exception failure){if(out!=null)atomic.failWrite(out);}
            runOnUiThread(this::finish);
        },"localtake-device-probe").start();
    }
}
