package org.localtake.studio;

import android.app.Activity;
import android.content.*;
import android.net.Uri;
import android.os.*;
import android.util.AtomicFile;
import android.util.Log;
import org.json.*;
import java.io.*;
import java.lang.ref.WeakReference;
import java.nio.channels.FileLock;
import java.nio.file.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;

/** One owned SAF publication. The native archive remains an ordinary local
 * filesystem. Only already exported app-private folders are copied here. */
final class DocumentExport {
    private static DocumentExport instance;
    static synchronized DocumentExport get(Context context) {
        if(instance==null) instance=new DocumentExport(context.getApplicationContext());
        return instance;
    }
    private static final int RIGHTS=Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
    private static final int JOURNAL_LIMIT=1024*1024;
    private final Context context;
    private final File journals;
    private final Object lock=new Object();
    private JSONObject operation;
    private WeakReference<LocalTakeActivity> owner=new WeakReference<>(null);
    private Thread worker;
    private AtomicBoolean cancelled=new AtomicBoolean();
    private CancellationSignal providerCancel=new CancellationSignal();
    private boolean picking;
    private int requestCode;
    private String phase="idle",error="";
    private volatile long progress;

    private DocumentExport(Context context) {
        this.context=context; journals=context.getDir("localtake_document_exports",Context.MODE_PRIVATE);
        try {
            String id=new String(read(new AtomicFile(new File(journals,"latest"))),StandardCharsets.UTF_8);
            if(!id.matches("[0-9a-f-]{36}")) throw new IOException("journal id");
            operation=new JSONObject(new String(read(new AtomicFile(new File(journals,id+".json"))),StandardCharsets.UTF_8));
            if(!id.equals(operation.getString("id")))throw new IOException("journal identity mismatch");
            validateOperation(operation); phase=operation.optString("phase","pending");
            if(!phase.equals("saved")) phase="pending";
        } catch(FileNotFoundException missing) { operation=null; }
        catch(Exception failure) { phase="failed";error="Gespeicherter Dokumentvorgang kann nicht gelesen werden. Vorhandene Exporte bleiben erhalten."; }
    }
    static File directory(Context context,int kind) {
        return context.getDir(kind==0?"localtake_originals":"localtake_exports",Context.MODE_PRIVATE);
    }
    private Path source(String text) throws IOException {
        Path base=directory(context,1).toPath().toRealPath();
        Path candidate=Paths.get(text).toAbsolutePath().normalize();
        if(candidate.equals(base)||!candidate.startsWith(base)) throw new IOException("use app export folder first");
        Path at=base;
        for(Path part:base.relativize(candidate)) {
            at=at.resolve(part);if(Files.isSymbolicLink(at))throw new IOException("export path link");
        }
        if(!Files.isDirectory(candidate,LinkOption.NOFOLLOW_LINKS))throw new IOException("export folder missing");
        return candidate;
    }
    private void reap() {
        if(worker!=null&&!worker.isAlive()) {
            try { worker.join();worker=null; } catch(InterruptedException e) { Thread.currentThread().interrupt(); }
        }
    }
    private boolean active() { reap();return picking||worker!=null; }
    String[] state() {
        synchronized(lock) {
            boolean active=active(),hasSource=operation!=null&&operation.has("source"),hasUri=operation!=null&&!operation.optString("uri").isEmpty();
            String status;
            if(active) status=picking?"ZIP-Ziel im Android-Dialog auswählen …":cancelled.get()?"Abbruch: Dateiarbeit wird beendet …":"ZIP wird vorbereitet, verglichen oder gespeichert …";
            else if(phase.equals("saved")) status="ZIP zuletzt vollständig zurückgelesen und bestätigt. Prüfen öffnet kein neues Dokument.";
            else if(phase.equals("cancelled"))status="Abgebrochen. Originale und vorhandenes Teildokument bleiben erhalten.";
            else if(hasUri)status="Dokumentvorgang vorhanden. Prüfen/Fortsetzen vergleicht ein vorhandenes Präfix und hängt nur fehlende Bytes an.";
            else status="Fertigen Export aus dem App-Exportordner als ZIP in einer Dokument-App speichern.";
            if(!error.isEmpty())status=error;
            return new String[]{active?"1":"0",hasSource?"1":"0",hasUri?"1":"0",status,
                active?Long.toString(progress)+" Bytes bearbeitet":"",hasUri&&!active?"1":"0"};
        }
    }
    boolean save(LocalTakeActivity activity,String selected) {
        synchronized(lock) {
            if(active()||!activity.storageResumed())return false;
            final String text=selected.isEmpty()&&operation!=null?operation.optString("source"):selected;
            cancelled=new AtomicBoolean();providerCancel=new CancellationSignal();owner=new WeakReference<>(activity);
            operation=new JSONObject();phase="preparing";error="";progress=0;picking=false;
            worker=new Thread(()->{
                try {
                    ExportZip.Inventory inventory=ExportZip.scan(source(text),cancelled::get,n->progress=n);
                    ExportZip.check(cancelled::get);
                    JSONObject next=encode(inventory);next.put("id",UUID.randomUUID().toString());next.put("uri","");next.put("phase","picking");
                    SharedPreferences prefs=context.getSharedPreferences("document-export",Context.MODE_PRIVATE);
                    int code=prefs.getInt("nextRequest",15510);
                    if(code<15510||code>=65000||!prefs.edit().putInt("nextRequest",code+1).commit())throw new IOException("picker generation");
                    next.put("requestCode",code);persist(next);
                    synchronized(lock) {operation=next;phase="picking";requestCode=code;picking=true;}
                    activity.runOnUiThread(()->{
                        synchronized(lock) {
                            // A queued UI launch must not open an older picker
                            // or clear the state of a newer operation.
                            if(operation!=next||requestCode!=code||owner.get()!=activity)return;
                            if(cancelled.get()||!activity.storageResumed()) {picking=false;phase="cancelled";return;}
                            try {
                                Intent intent=new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                                    .setType("application/zip").putExtra(Intent.EXTRA_TITLE,"LocalTake-"+next.optString("id")+".zip")
                                    .addFlags(RIGHTS|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
                                activity.startActivityForResult(intent,code);
                            } catch(RuntimeException failure) {picking=false;phase="failed";error="Android-Dokumentauswahl nicht verfügbar. Der lokale Export bleibt erhalten.";}
                        }
                    });
                } catch(Exception failure) {failed(failure);}
            },"localtake-document-prepare");worker.start();return true;
        }
    }
    boolean result(LocalTakeActivity activity,int code,int result,Intent data) {
        synchronized(lock) {
            if(!picking||owner.get()!=activity||requestCode!=code)return false;
            picking=false;
            if(result!=Activity.RESULT_OK||data==null||data.getData()==null) {phase="cancelled";cancelled.set(true);return true;}
            final Uri uri=data.getData();final int flags=data.getFlags();final Thread previous=worker;
            phase="copying";
            worker=new Thread(()->{
                try {
                    if(previous!=null)previous.join();ExportZip.check(cancelled::get);
                    if(!"content".equals(uri.getScheme())||(flags&RIGHTS)!=RIGHTS
                            ||(flags&Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)==0)throw new IOException("persistable rw document required");
                    context.getContentResolver().takePersistableUriPermission(uri,RIGHTS);
                    synchronized(lock){operation.put("uri",uri.toString());operation.put("phase","pending");}persist(operation);
                    publish();
                } catch(Exception failure) {failed(failure);}
            },"localtake-document-copy");worker.start();return true;
        }
    }
    boolean resume(LocalTakeActivity activity) {
        synchronized(lock) {
            if(active()||!activity.storageResumed()||operation==null||operation.optString("uri").isEmpty())return false;
            cancelled=new AtomicBoolean();providerCancel=new CancellationSignal();owner=new WeakReference<>(activity);phase="copying";error="";progress=0;
            worker=new Thread(()->{try{publish();}catch(Exception failure){failed(failure);}},"localtake-document-resume");
            worker.start();return true;
        }
    }
    private void publish() throws Exception {
        validateOperation(operation);Uri uri=Uri.parse(operation.getString("uri"));
        boolean authorized=false;
        for(UriPermission grant:context.getContentResolver().getPersistedUriPermissions())
            if(grant.getUri().equals(uri)&&grant.isReadPermission()&&grant.isWritePermission())authorized=true;
        if(!authorized)throw new SecurityException("persistent document access missing");
        ExportZip.Inventory inventory=decode(operation);ExportZip.Outcome outcome=null;
        // A complete receipt is checked through r, including after process
        // restart. No writable descriptor or provider write-close callback is
        // needed for an unchanged complete document or a same-size conflict.
        if(operation.has("zipBytes")&&operation.has("zipSha256")) {
            try(ParcelFileDescriptor fd=context.getContentResolver().openFileDescriptor(uri,"r",providerCancel)) {
                if(fd==null)throw new IOException("document provider unavailable");
                try(InputStream in=new ParcelFileDescriptor.AutoCloseInputStream(ParcelFileDescriptor.dup(fd.getFileDescriptor()))) {
                    outcome=ExportZip.verifyCompleted(inventory,in,operation.getLong("zipBytes"),operation.getString("zipSha256"),cancelled::get,n->progress=n);
                }
            }
        }
        // rw is required: read-only/write-only providers may expose pipes. Never
        // use wt/rwt, truncate, delete, infer a filesystem path or replace a URI.
        if(outcome==null)try(ParcelFileDescriptor fd=context.getContentResolver().openFileDescriptor(uri,"rw",providerCancel)) {
            if(fd==null)throw new IOException("document provider unavailable");
            try(ParcelFileDescriptor readFd=ParcelFileDescriptor.dup(fd.getFileDescriptor());
                    ParcelFileDescriptor writeFd=ParcelFileDescriptor.dup(fd.getFileDescriptor());
                    InputStream in=new ParcelFileDescriptor.AutoCloseInputStream(readFd);
                    OutputStream out=new ParcelFileDescriptor.AutoCloseOutputStream(writeFd)) {
                java.nio.channels.FileChannel input=((FileInputStream)in).getChannel(),output=((FileOutputStream)out).getChannel();
                try(FileLock lease=output.tryLock()) {
                    if(lease==null)throw new IOException("document busy");
                    outcome=ExportZip.copy(inventory,input,output,cancelled::get,n->progress=n);
                }
            }
        }
        // The receipt is persisted only after all source/document channels and
        // descriptors have actually closed; a cancelled wait is never success.
        ExportZip.check(cancelled::get);
        synchronized(lock){operation.put("phase","saved");operation.put("zipBytes",outcome.bytes);
            operation.put("zipSha256",outcome.sha256);operation.put("lastAppendedBytes",outcome.appended);}persist(operation);
        synchronized(lock){phase="saved";error="";}
        diagnostic("saved bytes="+outcome.bytes+" appended="+outcome.appended+" sha256="+outcome.sha256);
    }
    void cancel(LocalTakeActivity activity,boolean destroyed) {
        CancellationSignal signal=null;
        synchronized(lock) {
            if(owner.get()!=activity)return;
            if(destroyed||!picking) {cancelled.set(true);signal=providerCancel;if(picking){picking=false;phase="cancelled";}}
        }
        if(signal!=null)signal.cancel();
    }
    void cancel(LocalTakeActivity activity) { CancellationSignal signal;synchronized(lock){if(owner.get()!=activity)return;cancelled.set(true);signal=providerCancel;}signal.cancel(); }
    void shutdown(LocalTakeActivity activity) {
        Thread pending;CancellationSignal signal;
        synchronized(lock) {
            if(owner.get()!=activity)return;
            cancelled.set(true);signal=providerCancel;picking=false;pending=worker;
        }
        signal.cancel();
        // Called by the native UI owner during shutdown, never Android's main
        // callback thread. Do not release the Activity handle before real join.
        boolean interrupted=false;
        if(pending!=null&&pending!=Thread.currentThread())for(;;)try{pending.join();break;}catch(InterruptedException e){interrupted=true;}
        if(interrupted)Thread.currentThread().interrupt();
        synchronized(lock){reap();}
    }
    boolean forget(LocalTakeActivity activity) {
        synchronized(lock) {
            if(active()||!activity.storageResumed()||operation==null||operation.optString("uri").isEmpty())return false;
            cancelled=new AtomicBoolean();owner=new WeakReference<>(activity);phase="releasing";error="";
            worker=new Thread(()->{
                try {
                    validateOperation(operation);
                    Uri uri=Uri.parse(operation.getString("uri"));
                    for(UriPermission grant:context.getContentResolver().getPersistedUriPermissions())if(grant.getUri().equals(uri))
                        context.getContentResolver().releasePersistableUriPermission(uri,RIGHTS);
                    synchronized(lock){phase="pending";error="Dokumentzugriff freigegeben. Originale und ZIP bleiben erhalten. Erneutes Speichern unter benötigt eine neue Auswahl.";}
                    diagnostic("access released");
                }catch(Exception failure){failed(failure);}
            },"localtake-document-release");worker.start();return true;
        }
    }
    private void failed(Exception failure) {
        synchronized(lock) {
            phase=cancelled.get()?"cancelled":"failed";
            error=cancelled.get()?"Abgebrochen. Originale und Teildokument bleiben erhalten.":
                "use app export folder first".equals(failure.getMessage())?
                    "Für den ZIP-Export zuerst den App-Exportordner verwenden und dort den Medienexport erstellen.":
                    "ZIP nicht bestätigt: Quelle, Zielinhalt oder Dokumentzugriff prüfen. Originale und Teildokument bleiben erhalten. Für ein anderes Ziel erneut Speichern unter wählen.";
        }
        diagnostic("ended phase="+phase+" kind="+failure.getClass().getSimpleName());
    }
    private JSONObject encode(ExportZip.Inventory inventory) throws JSONException {
        JSONObject obj=new JSONObject();obj.put("version",1);obj.put("source",inventory.root.toString());JSONArray files=new JSONArray();
        for(ExportZip.Entry e:inventory.entries)files.put(new JSONObject().put("name",e.name).put("bytes",e.bytes).put("sha256",e.sha256).put("crc",e.crc));
        return obj.put("files",files);
    }
    private ExportZip.Inventory decode(JSONObject obj) throws Exception {
        JSONArray files=obj.getJSONArray("files");if(files.length()>ExportZip.MAX_FILES)throw new IOException("journal entry budget");
        List<ExportZip.Entry> entries=new ArrayList<>();
        for(int i=0;i<files.length();i++){JSONObject e=files.getJSONObject(i);entries.add(new ExportZip.Entry(e.getString("name"),e.getLong("bytes"),e.getString("sha256"),e.getLong("crc")));}
        return new ExportZip.Inventory(source(obj.getString("source")),entries);
    }
    private void validateOperation(JSONObject obj) throws Exception {
        if(obj.getInt("version")!=1||!obj.getString("id").matches("[0-9a-f-]{36}")||obj.getString("uri").length()>16384)throw new IOException("journal identity");
        if(!obj.getString("uri").isEmpty()&&!"content".equals(Uri.parse(obj.getString("uri")).getScheme()))throw new IOException("journal document scheme");
        decode(obj);
    }
    private void persist(JSONObject obj) throws IOException,JSONException {
        byte[] bytes=obj.toString().getBytes(StandardCharsets.UTF_8);if(bytes.length>JOURNAL_LIMIT)throw new IOException("journal byte budget");
        String id=obj.getString("id");if(!id.matches("[0-9a-f-]{36}"))throw new IOException("journal id");
        write(new AtomicFile(new File(journals,id+".json")),bytes);
        write(new AtomicFile(new File(journals,"latest")),id.getBytes(StandardCharsets.UTF_8));
    }
    private static byte[] read(AtomicFile file) throws IOException {
        try(InputStream in=file.openRead();ByteArrayOutputStream bytes=new ByteArrayOutputStream()) {
            byte[] buffer=new byte[8192];int n;while((n=in.read(buffer))!=-1){if(bytes.size()+n>JOURNAL_LIMIT)throw new IOException("journal read budget");bytes.write(buffer,0,n);}return bytes.toByteArray();
        }
    }
    private static void write(AtomicFile file,byte[] bytes) throws IOException {
        FileOutputStream out=null;
        try {out=file.startWrite();out.write(bytes);out.getFD().sync();file.finishWrite(out);out=null;
            if(!Arrays.equals(read(file),bytes))throw new IOException("journal readback");
        }catch(IOException failure){if(out!=null)file.failWrite(out);throw failure;}
    }
    private void diagnostic(String message) {
        if((context.getApplicationInfo().flags&android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE)!=0)
            Log.w("LocalTakeDocuments",message);
    }
}
