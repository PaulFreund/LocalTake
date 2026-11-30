package org.localtake.studio;
import java.io.*;
import java.nio.channels.FileChannel;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.zip.*;

/** Exercises the same platform-independent copier shipped in the APK. */
public final class ExportZipTest {
    private static int groups;
    private static final ExportZip.Progress QUIET=n->{};
    interface Action { void run() throws Exception; }
    static void require(boolean value,String name) { if(!value)throw new AssertionError(name); }
    static void rejects(Action action) throws Exception { try{action.run();}catch(IOException expected){return;}throw new AssertionError("expected rejection"); }
    static ExportZip.Outcome copy(ExportZip.Inventory inventory,Path target,java.util.function.BooleanSupplier stop,ExportZip.Progress progress)throws Exception {
        try(RandomAccessFile file=new RandomAccessFile(target.toFile(),"rw");FileChannel channel=file.getChannel()) {
            return ExportZip.copy(inventory,channel,channel,stop,progress);
        }
    }
    static String hash(byte[] b)throws Exception{return ExportZip.hex(MessageDigest.getInstance("SHA-256").digest(b));}
    static void partialRecording(Path root)throws Exception {
        Path work=Paths.get("work").toRealPath(),base=root.toRealPath();
        require(base.getParent().equals(work)&&base.getFileName().toString().matches("partial-zip-java-[0-9a-f]{32}"),"fresh private partial ZIP root");
        Path source=base.resolve("source");ExportZip.Inventory inventory=ExportZip.scan(source,()->false,QUIET);
        require(inventory.entries.size()==11&&inventory.bytes==213372,"exact partial package budget");
        String manifestHash="6e58bad71e6fcbf46d1e47ab035db232d8ab46abd4180e6968760eb7ac4abe16";
        byte[] manifest=Files.readAllBytes(source.resolve("recording-export.json"));
        require(manifest.length==4498&&hash(manifest).equals(manifestHash),"pinned partial manifest");
        require(Arrays.equals(manifest,Files.readAllBytes(source.resolve(".pending-media-export-0VxlAR"))),"separate orphan backup content");
        Map<String,byte[]> before=new TreeMap<>();Map<String,java.nio.file.attribute.FileTime> mtimes=new TreeMap<>();
        for(ExportZip.Entry e:inventory.entries){Path file=source.resolve(e.name);before.put(e.name,Files.readAllBytes(file));mtimes.put(e.name,Files.getLastModifiedTime(file,LinkOption.NOFOLLOW_LINKS));}
        Path target=base.resolve("full.zip");require(!Files.exists(target),"new host ZIP only");
        ExportZip.Outcome first=copy(inventory,target,()->false,QUIET);byte[] bytes=Files.readAllBytes(target);
        require(first.bytes==bytes.length&&first.appended==bytes.length&&first.sha256.equals(hash(bytes)),"full partial-package backup receipt");
        Map<String,byte[]> extracted=new TreeMap<>();
        try(ZipInputStream in=new ZipInputStream(new ByteArrayInputStream(bytes),java.nio.charset.StandardCharsets.UTF_8)){
            ZipEntry e;while((e=in.getNextEntry())!=null){require(e.getMethod()==ZipEntry.STORED&&!extracted.containsKey(e.getName()),"unique stored entry");ByteArrayOutputStream out=new ByteArrayOutputStream();byte[] b=new byte[8192];int n;while((n=in.read(b))!=-1){require(out.size()+n<=262144,"bounded package file");out.write(b,0,n);}extracted.put(e.getName(),out.toByteArray());}
        }
        require(extracted.keySet().equals(before.keySet()),"exact eleven ZIP entries");for(String name:before.keySet())require(Arrays.equals(extracted.get(name),before.get(name)),"ZIP payload exact "+name);
        try(InputStream in=Files.newInputStream(target)){require(ExportZip.verifyCompleted(inventory,in,bytes.length,first.sha256,()->false,QUIET).appended==0,"read-only repeat");}
        Path resumed=base.resolve("resume.zip");Files.write(resumed,Arrays.copyOf(bytes,4097),StandardOpenOption.CREATE_NEW);
        ExportZip.Outcome retry=copy(inventory,resumed,()->false,QUIET);require(retry.appended==bytes.length-4097&&Arrays.equals(Files.readAllBytes(resumed),bytes),"same ZIP after prefix resume");
        try(InputStream in=Files.newInputStream(resumed)){require(ExportZip.verifyCompleted(inventory,in,bytes.length,first.sha256,()->false,QUIET).appended==0,"resumed read-only repeat");}
        for(String name:before.keySet()){Path file=source.resolve(name);require(Arrays.equals(Files.readAllBytes(file),before.get(name))&&Files.getLastModifiedTime(file,LinkOption.NOFOLLOW_LINKS).equals(mtimes.get(name)),"source bytes/mtime retained "+name);}
        String proof=String.format(Locale.ROOT,"{\"sourceFiles\":11,\"sourceBytes\":213372,\"zipBytes\":%d,\"zipSha256\":\"%s\",\"initialAppended\":%d,\"prefixBytes\":4097,\"resumeAppended\":%d,\"readOnlyRepeatAppended\":0,\"orphanBackedUpAsSeparateContent\":true,\"partialManifestBytesPreserved\":true,\"sourceBytesAndMtimesPreserved\":true}\n",first.bytes,first.sha256,first.appended,retry.appended);
        Files.write(base.resolve("result.json"),proof.getBytes(java.nio.charset.StandardCharsets.UTF_8),StandardOpenOption.CREATE_NEW);
        System.out.println("PASS partial-recording files=11 sourceBytes=213372 zipBytes="+first.bytes+" prefixResumeAndReadOnlyRepeat=true");
    }
    public static void main(String[] args)throws Exception {
        if(args.length==2&&args[1].equals("partial-recording")){partialRecording(Paths.get(args[0]));return;}
        Path root=Paths.get(args[0]);Files.createDirectory(root);Path source=Files.createDirectory(root.resolve("source"));
        byte[] audio=new byte[ExportZip.BUFFER*4+91];new Random(155).nextBytes(audio);
        Files.write(source.resolve("tone.wav"),audio);Files.createDirectory(source.resolve("metadata"));
        byte[] metadata="{\"name\":\"Töne\",\"fixture\":true}".getBytes("UTF-8");Files.write(source.resolve("metadata").resolve("übersicht.json"),metadata);
        ExportZip.Inventory inventory=ExportZip.scan(source,()->false,QUIET);
        require(inventory.entries.size()==2&&inventory.bytes==audio.length+metadata.length,"inventory");
        Path full=root.resolve("full.zip");ExportZip.Outcome first=copy(inventory,full,()->false,QUIET);byte[] zip=Files.readAllBytes(full);
        require(first.bytes==zip.length&&first.appended==zip.length&&first.sha256.equals(hash(zip)),"full receipt");
        Map<String,byte[]> extracted=new TreeMap<>();
        try(ZipInputStream in=new ZipInputStream(new ByteArrayInputStream(zip),java.nio.charset.StandardCharsets.UTF_8)) {
            ZipEntry entry;while((entry=in.getNextEntry())!=null){ByteArrayOutputStream value=new ByteArrayOutputStream();byte[] b=new byte[8192];int n;while((n=in.read(b))!=-1)value.write(b,0,n);extracted.put(entry.getName(),value.toByteArray());require(entry.getMethod()==ZipEntry.STORED,"stored");}
        }
        require(Arrays.equals(extracted.get("tone.wav"),audio)&&Arrays.equals(extracted.get("metadata/übersicht.json"),metadata),"round trip");groups++;

        TimeZone original=TimeZone.getDefault();try {
            for(String zone:new String[]{"Pacific/Kiritimati","Pacific/Honolulu","UTC"}) {
                TimeZone.setDefault(TimeZone.getTimeZone(zone));Path target=root.resolve("zone-"+zone.replace('/','-')+".zip");copy(inventory,target,()->false,QUIET);
                require(Arrays.equals(Files.readAllBytes(target),zip),"timezone deterministic "+zone);
            }
        }finally{TimeZone.setDefault(original);}groups++;

        ExportZip.Outcome verified=ExportZip.verifyCompleted(inventory,new ByteArrayInputStream(zip),zip.length,first.sha256,()->false,QUIET);
        require(verified.appended==0&&verified.sha256.equals(first.sha256),"read-only complete verification");
        require(ExportZip.verifyCompleted(inventory,new ByteArrayInputStream(Arrays.copyOf(zip,100)),zip.length,first.sha256,()->false,QUIET)==null,"short read-only prefix permits later resume");
        byte[] wrong=zip.clone();wrong[100]^=1;
        rejects(()->ExportZip.verifyCompleted(inventory,new ByteArrayInputStream(wrong),zip.length,first.sha256,()->false,QUIET));
        rejects(()->ExportZip.verifyCompleted(inventory,new ByteArrayInputStream(Arrays.copyOf(zip,zip.length+1)),zip.length,first.sha256,()->false,QUIET));groups++;

        for(int prefix:new int[]{0,1,29,70,4097,ExportZip.BUFFER+17,zip.length-23,zip.length}) {
            Path target=root.resolve("resume-"+prefix+".zip");Files.write(target,Arrays.copyOf(zip,prefix));
            ExportZip.Outcome result=copy(inventory,target,()->false,QUIET);
            require(result.appended==zip.length-prefix&&result.bytes==zip.length&&Arrays.equals(Files.readAllBytes(target),zip),"resume "+prefix);
            ExportZip.Outcome repeated=copy(inventory,target,()->false,QUIET);require(repeated.appended==0,"repeated complete copy");
        }groups++;

        for(int position:new int[]{0,40,zip.length/2,zip.length-1}) {
            byte[] changed=zip.clone();changed[position]^=1;Path target=root.resolve("wrong-"+position+".zip");Files.write(target,changed);
            rejects(()->copy(inventory,target,()->false,QUIET));require(Arrays.equals(Files.readAllBytes(target),changed),"mismatched target preserved");
        }
        Path extra=root.resolve("extra.zip");byte[] extraBytes=Arrays.copyOf(zip,zip.length+1);Files.write(extra,extraBytes);
        rejects(()->copy(inventory,extra,()->false,QUIET));require(Arrays.equals(Files.readAllBytes(extra),extraBytes),"extra tail preserved");groups++;

        Path altered=root.resolve("source-change.zip");Files.write(altered,Arrays.copyOf(zip,100));byte[] old=Files.readAllBytes(altered);
        audio[4]^=1;Files.write(source.resolve("tone.wav"),audio);rejects(()->copy(inventory,altered,()->false,QUIET));require(Arrays.equals(Files.readAllBytes(altered),old),"changed source before append");
        audio[4]^=1;Files.write(source.resolve("tone.wav"),audio);
        Path added=source.resolve("new.json");Files.write(added,new byte[]{1});rejects(()->copy(inventory,altered,()->false,QUIET));Files.delete(added);groups++;

        Path cancelled=root.resolve("cancelled.zip");AtomicBoolean stop=new AtomicBoolean();
        rejects(()->copy(inventory,cancelled,stop::get,n->{if(Files.exists(cancelled)&&Files.size(cancelled)>ExportZip.BUFFER)stop.set(true);}));
        byte[] partial=Files.readAllBytes(cancelled);require(partial.length>0&&partial.length<zip.length,"bounded cancellation prefix");
        require(Arrays.equals(partial,Arrays.copyOf(zip,partial.length)),"cancel prefix matches deterministic archive");
        stop.set(false);copy(inventory,cancelled,stop::get,QUIET);require(Arrays.equals(Files.readAllBytes(cancelled),zip),"cancel resume");groups++;

        Path mutation=root.resolve("during-copy.zip");AtomicBoolean changed=new AtomicBoolean();
        rejects(()->copy(inventory,mutation,()->false,n->{if(Files.exists(mutation)&&Files.size(mutation)>0&&changed.compareAndSet(false,true)){byte[] b=audio.clone();b[100]^=1;Files.write(source.resolve("tone.wav"),b);}}));
        require(changed.get(),"concurrent source mutation injected");Files.write(source.resolve("tone.wav"),audio);groups++;

        for(String name:new String[]{"../escape","/absolute","a//b","a/./b","a/../b","a\\b","a:",""})rejects(()->new ExportZip.Entry(name,0,String.join("",Collections.nCopies(64,"0")),0));
        Path empty=Files.createDirectory(root.resolve("empty"));rejects(()->ExportZip.scan(empty,()->false,QUIET));
        Path deep=Files.createDirectory(root.resolve("deep")),at=deep;for(int i=0;i<ExportZip.MAX_DEPTH+1;i++)at=Files.createDirectory(at.resolve("d"));Files.write(at.resolve("x"),new byte[]{1});rejects(()->ExportZip.scan(deep,()->false,QUIET));
        int symlinkChecks=0;
        try{Path link=source.resolve("link");Files.createSymbolicLink(link,source.resolve("tone.wav"));rejects(()->ExportZip.scan(source,()->false,QUIET));Files.delete(link);symlinkChecks=1;}catch(java.nio.file.FileSystemException denied){System.out.println("Symlink creation unavailable: "+denied.getClass().getSimpleName());}
        groups++;
        System.out.println("PASS groups="+groups+" symlinkChecks="+symlinkChecks+" zipBytes="+zip.length+" sourceBytes="+inventory.bytes+" prefixResumeAndRepeatedAppendZero=true");
    }
}
