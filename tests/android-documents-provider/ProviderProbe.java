package org.localtake.studio;

import android.app.Activity;
import android.content.*;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.*;
import android.provider.DocumentsContract;
import android.provider.DocumentsProvider;
import android.util.AtomicFile;
import android.widget.TextView;
import org.json.*;
import java.io.*;
import java.nio.ByteBuffer;
import java.nio.channels.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;

/** Isolated SAF contract fixture. No media, network or arbitrary URI/path input.
 * All mutations are restricted to freshly registered UUID probe documents. */
public final class ProviderProbe extends Activity {
    static final String AUTHORITY="org.localtake.documentsprobe.documents";
    static final int RIGHTS=Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
    static final int REQUEST=15504, SOURCE_BYTES=512*1024;
    static final Object IO=new Object();
    static final AtomicBoolean BUSY=new AtomicBoolean();
    String picking;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state); TextView view=new TextView(this);
        view.setText("LocalTake isolated SAF fixture\nNo microphone, camera or network.\nOnly new UUID test documents.");
        setContentView(view);
        if(state!=null)picking=state.getString("picking");
        else try {
            if(!"pick".equals(getIntent().getStringExtra("command")))throw new IOException("picker command required");
            picking=id(getIntent().getStringExtra("id"));
            File record=record(this,picking);if(record.exists())throw new IOException("probe identity already registered");
            String sourceKind=getIntent().getStringExtra("sourceKind");if(sourceKind==null)sourceKind="default";
            if(!sourceKind.equals("default")&&!sourceKind.equals("interrupted-recording"))throw new IOException("unknown fixture source kind");
            JSONObject next=new JSONObject().put("id",picking).put("phase","picking").put("sourceKind",sourceKind);write(record,next);
            startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType("application/zip").putExtra(Intent.EXTRA_TITLE,"Probe-"+picking+".zip")
                .addFlags(RIGHTS|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION),REQUEST);
        }catch(Exception e){view.setText("Probe picker failed: "+e.getClass().getSimpleName());}
    }
    @Override public void onSaveInstanceState(Bundle state){state.putString("picking",picking);super.onSaveInstanceState(state);}
    @Override protected void onActivityResult(int code,int result,Intent data) {
        super.onActivityResult(code,result,data);if(code!=REQUEST||picking==null)return;
        try {
            JSONObject value=read(record(this,picking));
            if(result!=RESULT_OK||data==null||data.getData()==null) {value.put("phase","cancelled");write(record(this,picking),value);return;}
            Uri uri=data.getData();int flags=data.getFlags();
            if(!"content".equals(uri.getScheme())||(flags&RIGHTS)!=RIGHTS||(flags&Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)==0)throw new IOException("persistent rw grant required");
            if(!uri.getAuthority().equals("com.android.providers.downloads.documents")&&!uri.getAuthority().equals(AUTHORITY))throw new IOException("only own local fixture providers");
            String display;
            try(Cursor cursor=getContentResolver().query(uri,new String[]{DocumentsContract.Document.COLUMN_DISPLAY_NAME},null,null,null)) {
                if(cursor==null||!cursor.moveToFirst())throw new IOException("missing selected document");display=cursor.getString(0);
            }
            if(!display.equals("Probe-"+picking+".zip"))throw new IOException("selected fixture name differs");
            getContentResolver().takePersistableUriPermission(uri,RIGHTS);
            value.put("uri",uri.toString()).put("displayName",display).put("phase","selected");write(record(this,picking),value);
            event(this,"selected",picking,"",0);((TextView)((android.view.ViewGroup)findViewById(android.R.id.content)).getChildAt(0)).setText("Own probe document selected. Commands require DUMP permission.");
        } catch(Exception e){try{JSONObject value=read(record(this,picking));value.put("phase","failed").put("kind",e.getClass().getSimpleName());write(record(this,picking),value);}catch(Exception ignored){}}
        finally { finish(); }
    }

    public static final class Control extends BroadcastReceiver {
        @Override public void onReceive(Context context,Intent intent) {
            final PendingResult result=goAsync();final Context app=context.getApplicationContext();
            new Thread(()->{try{command(app,intent);}finally{result.finish();}},"localtake-documents-probe").start();
        }
    }
    static void command(Context context,Intent intent) {
        String request=intent.getStringExtra("requestId"),command=intent.getStringExtra("command"),identity=intent.getStringExtra("id");
        File output=null;boolean acquired=false;
        try {
            request=id(request);output=new File(dir(context,"jobs"),request+".json");
            synchronized(IO){if(output.exists())return;write(output,new JSONObject().put("requestId",request).put("command",command).put("phase","starting"));}
            JSONObject answer=new JSONObject().put("requestId",request).put("command",command);
            if("proxy".equals(command)) {
                boolean enabled=intent.getBooleanExtra("enabled",true),gate=intent.getBooleanExtra("writeGate",false);
                if(!context.getSharedPreferences("provider",MODE_PRIVATE).edit().putBoolean("proxy",enabled).putBoolean("writeGate",gate).commit())throw new IOException("proxy commit");
                answer.put("proxy",enabled).put("writeGate",gate);
            } else if("gate".equals(command)) {
                boolean closed=intent.getBooleanExtra("closed",false);
                if(!context.getSharedPreferences("provider",MODE_PRIVATE).edit().putBoolean("gate",closed).commit())throw new IOException("gate commit");
                answer.put("gateClosed",closed);
            } else {
                identity=id(identity);JSONObject op=read(record(context,identity));
                if(!identity.equals(op.getString("id"))||!op.has("uri"))throw new IOException("unknown selected probe");
                Uri uri=Uri.parse(op.getString("uri"));
                if(!op.getString("displayName").equals("Probe-"+identity+".zip"))throw new IOException("probe name");
                if(!BUSY.compareAndSet(false,true))throw new IOException("another fixture operation active");acquired=true;
                if("release".equals(command)) {
                    context.getContentResolver().releasePersistableUriPermission(uri,RIGHTS);answer.put("released",true);
                } else {
                    File source=source(context,identity);ExportZip.Inventory inventory=ExportZip.scan(source.toPath(),()->false,n->{});
                    answer.put("sourceKind",op.optString("sourceKind","default")).put("sourceFiles",inventory.entries.size()).put("sourceBytes",inventory.bytes);
                    if("interrupted-recording".equals(op.optString("sourceKind")))answer.put("recordingSourceComplete",false).put("retirementAllowed",false).put("namedOrphanBackedUpSeparately",true);
                    File expected=new File(dir(context,"expected"),identity+".zip");
                    if(!expected.exists())try(RandomAccessFile f=new RandomAccessFile(expected,"rw")) {ExportZip.copy(inventory,f.getChannel(),f.getChannel(),()->false,n->{});}
                    final long expectedBytes=expected.length();final String expectedHash=sha(expected);
                    answer.put("expectedBytes",expectedBytes).put("expectedSha256",expectedHash);
                    if("copy".equals(command)||"copy-rw".equals(command)) {
                        ExportZip.Outcome outcome=null;
                        if("copy".equals(command))try(ParcelFileDescriptor fd=open(context,uri,"r");InputStream in=new ParcelFileDescriptor.AutoCloseInputStream(ParcelFileDescriptor.dup(fd.getFileDescriptor()))) {
                            outcome=ExportZip.verifyCompleted(inventory,in,expectedBytes,expectedHash,()->false,n->{});
                        }
                        if(outcome==null)outcome=copy(context,uri,inventory);
                        answer.put("bytes",outcome.bytes).put("sha256",outcome.sha256).put("appended",outcome.appended);
                    } else if("seed-prefix".equals(command)||"seed-conflict".equals(command)) {
                        JSONObject before=inspect(context,uri);long beforeBytes=before.getLong("bytes");String beforeHash=before.getString("sha256");
                        byte[] payload=Files.readAllBytes(expected.toPath());
                        payload[103]^=1;String knownConflict=ExportZip.hex(MessageDigest.getInstance("SHA-256").digest(payload));payload[103]^=1;
                        boolean complete=beforeBytes==expectedBytes&&beforeHash.equals(expectedHash);
                        boolean ownConflict=beforeBytes==expectedBytes&&beforeHash.equals(knownConflict);
                        if(beforeBytes!=0&&!complete&&!("seed-prefix".equals(command)&&ownConflict))throw new IOException("fixture changed before controlled mutation");
                        if("seed-conflict".equals(command)&&!complete)throw new IOException("full fixture required");
                        if("seed-prefix".equals(command))payload=Arrays.copyOf(payload,4097);else payload[103]^=1;
                        // Deliberate fixture-only overwrite through ContentResolver.
                        // The production publisher never truncates a document.
                        try(ParcelFileDescriptor fd=open(context,uri,"rwt");FileOutputStream out=new ParcelFileDescriptor.AutoCloseOutputStream(ParcelFileDescriptor.dup(fd.getFileDescriptor()))) {out.write(payload);out.getFD().sync();}
                        answer.put("before",before).put("after",inspect(context,uri));
                    } else if(!"inspect".equals(command))throw new IOException("unknown fixture command");
                    answer.put("document",inspect(context,uri));
                }
                answer.put("id",identity);
            }
            answer.put("phase","succeeded");write(output,answer);
        } catch(Exception failure) {
            if(output!=null)try{write(output,new JSONObject().put("requestId",request).put("command",command).put("phase","failed").put("kind",failure.getClass().getSimpleName()).put("message",String.valueOf(failure.getMessage())));}catch(Exception ignored){}
        } finally {if(acquired)BUSY.set(false);}
    }
    static ExportZip.Outcome copy(Context context,Uri uri,ExportZip.Inventory inventory)throws Exception {
        try(ParcelFileDescriptor fd=open(context,uri,"rw");
            ParcelFileDescriptor rd=ParcelFileDescriptor.dup(fd.getFileDescriptor());ParcelFileDescriptor wr=ParcelFileDescriptor.dup(fd.getFileDescriptor());
            FileInputStream in=new ParcelFileDescriptor.AutoCloseInputStream(rd);FileOutputStream out=new ParcelFileDescriptor.AutoCloseOutputStream(wr);
            FileLock lease=out.getChannel().tryLock()) {
            if(lease==null)throw new IOException("fixture document busy");return ExportZip.copy(inventory,in.getChannel(),out.getChannel(),()->false,n->{});
        }
    }
    static ParcelFileDescriptor open(Context context,Uri uri,String mode)throws IOException {
        ParcelFileDescriptor fd=context.getContentResolver().openFileDescriptor(uri,mode);if(fd==null)throw new IOException("null document descriptor");return fd;
    }
    static JSONObject inspect(Context context,Uri uri)throws Exception {
        try(ParcelFileDescriptor fd=open(context,uri,"r");InputStream in=new ParcelFileDescriptor.AutoCloseInputStream(ParcelFileDescriptor.dup(fd.getFileDescriptor()))) {
            MessageDigest sha=MessageDigest.getInstance("SHA-256");byte[] buffer=new byte[65536];long count=0;int n;
            while((n=in.read(buffer))!=-1){if(n<=0||(count+=n)>1024*1024)throw new IOException("fixture read budget");sha.update(buffer,0,n);}
            return new JSONObject().put("bytes",count).put("sha256",ExportZip.hex(sha.digest()));
        }
    }
    static File source(Context context,String identity)throws Exception {
        File source=dir(context,"sources/"+id(identity)),payload=new File(source,"fixture.bin");
        if("interrupted-recording".equals(read(record(context,identity)).optString("sourceKind")))return partialSource(source);
        if(!payload.exists()){
            byte[] bytes=new byte[SOURCE_BYTES];new Random(15504).nextBytes(bytes);Files.write(payload.toPath(),bytes,StandardOpenOption.CREATE_NEW);
            Files.write(new File(source,"metadata.json").toPath(),"{\"synthetic\":true,\"purpose\":\"SAF contract fixture\"}\n".getBytes(StandardCharsets.UTF_8),StandardOpenOption.CREATE_NEW);
            Files.write(new File(source,"zero.bin").toPath(),new byte[0],StandardOpenOption.CREATE_NEW);
        }
        return source;
    }
    /** One explicit pinned source profile, seeded only in this selected UUID's
     * private directory. Backup completeness never asserts media completeness. */
    static File partialSource(File source)throws Exception {
        final String manifestHash="6e58bad71e6fcbf46d1e47ab035db232d8ab46abd4180e6968760eb7ac4abe16",emptyHash="e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        Path root=source.toPath(),marker=root.resolve("recording-export.json");
        if(!Files.isRegularFile(marker,LinkOption.NOFOLLOW_LINKS)||Files.size(marker)!=4498||Files.isSymbolicLink(marker))throw new IOException("pinned partial manifest required");
        byte[] body=Files.readAllBytes(marker);if(!manifestHash.equals(ExportZip.hex(MessageDigest.getInstance("SHA-256").digest(body))))throw new IOException("partial manifest hash");
        JSONObject manifest=new JSONObject(new String(body,StandardCharsets.UTF_8));
        for(String flag:new String[]{"sourceComplete","sessionMembershipVerified","uncommittedCopied","retirementAllowed"})if(manifest.getBoolean(flag))throw new IOException("partial source flag changed");
        if(!manifest.getBoolean("metadataVerified"))throw new IOException("metadata evidence changed");
        Map<String,ExportZip.Entry> expected=new TreeMap<>();
        JSONArray media=manifest.getJSONArray("media"),metadata=manifest.getJSONArray("metadata");if(media.length()!=1||metadata.length()!=5)throw new IOException("partial package shape");
        for(int i=0;i<media.length();i++)partialEntry(expected,media.getJSONObject(i));
        for(int i=0;i<metadata.length();i++)partialEntry(expected,metadata.getJSONObject(i).getJSONObject("output"));
        JSONObject timeline=manifest.getJSONObject("videoTimeline");partialEntry(expected,timeline);String file=timeline.getString("file");int slash=file.lastIndexOf('/');if(slash<=0)throw new IOException("video parent");
        for(String name:new String[]{"export.lock",file.substring(0,slash)+"/export.lock"})expected.put(name,new ExportZip.Entry(name,0,emptyHash,0));
        for(String name:new String[]{"recording-export.json",".pending-media-export-0VxlAR"})expected.put(name,new ExportZip.Entry(name,4498,manifestHash,0));
        if(expected.size()!=11)throw new IOException("partial file allowlist");final Set<String> seen=new HashSet<>();final int[] nodes={0};
        Files.walkFileTree(root,EnumSet.noneOf(FileVisitOption.class),8,new SimpleFileVisitor<Path>(){
            @Override public FileVisitResult preVisitDirectory(Path dir,java.nio.file.attribute.BasicFileAttributes attr)throws IOException{if(++nodes[0]>160||!attr.isDirectory()||attr.isSymbolicLink())throw new IOException("partial directory budget/type");return FileVisitResult.CONTINUE;}
            @Override public FileVisitResult visitFile(Path path,java.nio.file.attribute.BasicFileAttributes attr)throws IOException{String name=root.relativize(path).toString().replace(File.separatorChar,'/');ExportZip.Entry e=expected.get(name);if(++nodes[0]>160||e==null||!seen.add(name)||!attr.isRegularFile()||attr.isSymbolicLink()||attr.size()!=e.bytes||e.bytes>262144)throw new IOException("partial file budget/type/allowlist");return FileVisitResult.CONTINUE;}
        });
        if(!seen.equals(expected.keySet()))throw new IOException("partial package missing files");
        ExportZip.Inventory actual=ExportZip.scan(root,()->false,n->{});if(actual.bytes!=213372||actual.entries.size()!=11)throw new IOException("partial byte budget");
        for(ExportZip.Entry e:actual.entries){ExportZip.Entry wanted=expected.get(e.name);if(wanted.bytes!=e.bytes||!wanted.sha256.equals(e.sha256))throw new IOException("partial payload changed");}
        return source;
    }
    static void partialEntry(Map<String,ExportZip.Entry> expected,JSONObject value)throws Exception {String file=value.getString("file");ExportZip.Entry e=new ExportZip.Entry(file,value.getLong("bytes"),value.getString("sha256"),0);if(expected.put(file,e)!=null)throw new IOException("duplicate partial file");}
    static File dir(Context context,String name)throws IOException {File value=new File(context.getFilesDir(),name);if(!value.isDirectory()&&!value.mkdirs())throw new IOException("fixture directory");return value;}
    static File record(Context context,String identity)throws IOException{return new File(dir(context,"selected"),id(identity)+".json");}
    static String id(String value)throws IOException {if(value==null||!value.matches("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"))throw new IOException("fixture UUID");return value;}
    static JSONObject read(File file)throws Exception {byte[] bytes=new AtomicFile(file).readFully();if(bytes.length>65536)throw new IOException("fixture journal budget");return new JSONObject(new String(bytes,StandardCharsets.UTF_8));}
    static void write(File file,JSONObject value)throws IOException {
        synchronized(IO){AtomicFile atomic=new AtomicFile(file);FileOutputStream out=null;try{out=atomic.startWrite();out.write(value.toString().getBytes(StandardCharsets.UTF_8));out.getFD().sync();atomic.finishWrite(out);}catch(IOException e){if(out!=null)atomic.failWrite(out);throw e;}}
    }
    static String sha(File file)throws Exception {try(InputStream in=new FileInputStream(file)){MessageDigest sha=MessageDigest.getInstance("SHA-256");byte[] buffer=new byte[65536];int n;while((n=in.read(buffer))!=-1)sha.update(buffer,0,n);return ExportZip.hex(sha.digest());}}
    static void event(Context context,String kind,String identity,String mode,long bytes) {
        synchronized(IO){try(FileOutputStream out=new FileOutputStream(new File(context.getFilesDir(),"provider-events.jsonl"),true)){
            JSONObject value=new JSONObject().put("elapsedMs",SystemClock.elapsedRealtime()).put("pid",android.os.Process.myPid()).put("kind",kind).put("id",identity).put("mode",mode).put("bytes",bytes);
            out.write((value.toString()+"\n").getBytes(StandardCharsets.UTF_8));out.getFD().sync();
        }catch(Exception failure){throw new IllegalStateException(failure);}}
    }

    /** A second seekable, grant-protected provider containing only new fixtures. */
    public static final class Documents extends DocumentsProvider {
        final HandlerThread callbacks=new HandlerThread("localtake-probe-close");Handler handler;
        @Override public boolean onCreate(){callbacks.start();handler=new Handler(callbacks.getLooper());return true;}
        @Override public Cursor queryRoots(String[] projection)throws FileNotFoundException {
            MatrixCursor cursor=new MatrixCursor(projection!=null?projection:new String[]{DocumentsContract.Root.COLUMN_ROOT_ID,DocumentsContract.Root.COLUMN_DOCUMENT_ID,DocumentsContract.Root.COLUMN_TITLE,DocumentsContract.Root.COLUMN_FLAGS,DocumentsContract.Root.COLUMN_MIME_TYPES});
            MatrixCursor.RowBuilder row=cursor.newRow();put(cursor,row,DocumentsContract.Root.COLUMN_ROOT_ID,"probe");put(cursor,row,DocumentsContract.Root.COLUMN_DOCUMENT_ID,"root");put(cursor,row,DocumentsContract.Root.COLUMN_TITLE,"LocalTake SAF probe");put(cursor,row,DocumentsContract.Root.COLUMN_FLAGS,DocumentsContract.Root.FLAG_SUPPORTS_CREATE|DocumentsContract.Root.FLAG_LOCAL_ONLY);put(cursor,row,DocumentsContract.Root.COLUMN_MIME_TYPES,"application/zip");return cursor;
        }
        @Override public Cursor queryDocument(String identity,String[] projection)throws FileNotFoundException {MatrixCursor cursor=documents(projection);append(cursor,identity);return cursor;}
        @Override public Cursor queryChildDocuments(String parent,String[] projection,String sort)throws FileNotFoundException {
            if(!"root".equals(parent))throw new FileNotFoundException("not a fixture root");MatrixCursor cursor=documents(projection);
            try{File[] files=dir(getContext(),"documents").listFiles();if(files!=null)for(File file:files)if(file.getName().endsWith(".json"))append(cursor,file.getName().substring(0,file.getName().length()-5));return cursor;}catch(IOException e){throw new FileNotFoundException(e.toString());}
        }
        @Override public String createDocument(String parent,String mime,String display)throws FileNotFoundException {
            if(!"root".equals(parent)||!"application/zip".equals(mime)||display==null||!display.matches("(?:LocalTake|Probe)-[0-9a-f-]{36}\\.zip"))throw new FileNotFoundException("only named own fixture documents");
            String identity=UUID.randomUUID().toString();
            try{File file=new File(dir(getContext(),"documents"),identity+".bin");Files.createFile(file.toPath());write(new File(file.getParentFile(),identity+".json"),new JSONObject().put("id",identity).put("displayName",display));event(getContext(),"create",identity,"",0);return identity;}catch(Exception e){throw new FileNotFoundException(e.toString());}
        }
        @Override public ParcelFileDescriptor openDocument(String identity,String mode,CancellationSignal signal)throws FileNotFoundException {
            final File file=document(identity);
            if(!Arrays.asList("r","rw","rwt").contains(mode))throw new FileNotFoundException("unsupported probe mode");
            event(getContext(),"open-request",identity,mode,file.length());long deadline=SystemClock.elapsedRealtime()+15000;
            while(getContext().getSharedPreferences("provider",MODE_PRIVATE).getBoolean("gate",false)) {
                if(signal!=null&&signal.isCanceled()){event(getContext(),"open-cancelled",identity,mode,file.length());signal.throwIfCanceled();}
                if(SystemClock.elapsedRealtime()>=deadline)throw new FileNotFoundException("bounded fixture gate timeout");SystemClock.sleep(10);
            }
            if(signal!=null)signal.throwIfCanceled();
            if(getContext().getSharedPreferences("provider",MODE_PRIVATE).getBoolean("proxy",false)) {
                try{return ProxyDocument.open(getContext(),file,identity,mode,handler);}catch(IOException e){throw new FileNotFoundException(e.toString());}
            }
            try {event(getContext(),"opened",identity,mode,file.length());
                return ParcelFileDescriptor.open(file,ParcelFileDescriptor.parseMode(mode),handler,e->event(getContext(),e==null?"closed":"close-error",identity,mode,file.length()));
            }catch(IOException e){throw new FileNotFoundException(e.toString());}
        }
        File document(String identity)throws FileNotFoundException {
            try{id(identity);File root=dir(getContext(),"documents"),file=new File(root,identity+".bin");JSONObject registered=read(new File(root,identity+".json"));if(!identity.equals(registered.getString("id"))||!file.isFile()||Files.isSymbolicLink(file.toPath())||!file.getCanonicalFile().getParentFile().equals(root.getCanonicalFile()))throw new IOException("unregistered fixture file");return file;}catch(Exception e){throw new FileNotFoundException(e.toString());}
        }
        void append(MatrixCursor cursor,String identity)throws FileNotFoundException {
            String name,mime;int flags;long bytes;
            if("root".equals(identity)){name="LocalTake SAF probe";mime=DocumentsContract.Document.MIME_TYPE_DIR;flags=DocumentsContract.Document.FLAG_DIR_SUPPORTS_CREATE;bytes=0;}
            else try{File file=document(identity);name=read(new File(file.getParentFile(),identity+".json")).getString("displayName");mime="application/zip";flags=DocumentsContract.Document.FLAG_SUPPORTS_WRITE;bytes=file.length();}catch(Exception e){throw new FileNotFoundException(e.toString());}
            MatrixCursor.RowBuilder row=cursor.newRow();put(cursor,row,DocumentsContract.Document.COLUMN_DOCUMENT_ID,identity);put(cursor,row,DocumentsContract.Document.COLUMN_DISPLAY_NAME,name);put(cursor,row,DocumentsContract.Document.COLUMN_MIME_TYPE,mime);put(cursor,row,DocumentsContract.Document.COLUMN_FLAGS,flags);put(cursor,row,DocumentsContract.Document.COLUMN_SIZE,bytes);put(cursor,row,DocumentsContract.Document.COLUMN_LAST_MODIFIED,0);
        }
        static MatrixCursor documents(String[] projection){return new MatrixCursor(projection!=null?projection:new String[]{DocumentsContract.Document.COLUMN_DOCUMENT_ID,DocumentsContract.Document.COLUMN_DISPLAY_NAME,DocumentsContract.Document.COLUMN_MIME_TYPE,DocumentsContract.Document.COLUMN_FLAGS,DocumentsContract.Document.COLUMN_SIZE,DocumentsContract.Document.COLUMN_LAST_MODIFIED});}
        static void put(MatrixCursor cursor,MatrixCursor.RowBuilder row,String column,Object value){if(cursor.getColumnIndex(column)>=0)row.add(column,value);}
    }
}
