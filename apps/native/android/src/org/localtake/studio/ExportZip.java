package org.localtake.studio;

import java.io.*;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.nio.file.attribute.BasicFileAttributes;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.*;
import java.util.function.BooleanSupplier;
import java.util.zip.CRC32;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

/** Bounded, deterministic, uncompressed copy of an already created export.
 * No recording, archive repair, URI interpretation or source modification. */
final class ExportZip {
    static final int BUFFER = 64 * 1024, MAX_FILES = 512, MAX_DEPTH = 8;
    static final long MAX_BYTES = 64L * 1024 * 1024 * 1024;
    interface Progress { void bytes(long value) throws IOException; }
    static final class Entry {
        final String name, sha256;
        final long bytes, crc;
        Entry(String name, long bytes, String sha256, long crc) throws IOException {
            if (name.isEmpty() || name.length() > 1024 || name.startsWith("/")
                    || name.contains("\\") || name.contains(":") || name.indexOf(0) >= 0
                    || Arrays.stream(name.split("/", -1)).anyMatch(p -> p.isEmpty() || p.equals(".") || p.equals(".."))
                    || bytes < 0 || bytes > MAX_BYTES || !sha256.matches("[0-9a-f]{64}")
                    || crc < 0 || crc > 0xffffffffL) throw new IOException("invalid export entry");
            this.name=name; this.bytes=bytes; this.sha256=sha256; this.crc=crc;
        }
    }
    static final class Inventory {
        final Path root;
        final List<Entry> entries;
        final long bytes;
        Inventory(Path root, List<Entry> entries) throws IOException {
            this.root=ordinaryDirectory(root).toRealPath();
            if (entries.isEmpty() || entries.size() > MAX_FILES) throw new IOException("export file budget");
            long total=0; String previous="";
            for (Entry e:entries) {
                if (previous.compareTo(e.name) >= 0 || e.name.split("/").length > MAX_DEPTH)
                    throw new IOException("export entry order/depth");
                total=Math.addExact(total,e.bytes);
                if (total > MAX_BYTES) throw new IOException("export byte budget");
                previous=e.name;
            }
            this.entries=Collections.unmodifiableList(new ArrayList<>(entries)); this.bytes=total;
        }
    }
    static final class Outcome {
        final long bytes, appended;
        final String sha256;
        Outcome(long bytes, long appended, String sha256) { this.bytes=bytes; this.appended=appended; this.sha256=sha256; }
    }
    static void check(BooleanSupplier cancelled) throws IOException {
        if (cancelled.getAsBoolean()) throw new InterruptedIOException("export copy cancelled");
    }
    private static Path ordinaryDirectory(Path path) throws IOException {
        if (!Files.isDirectory(path,LinkOption.NOFOLLOW_LINKS) || Files.isSymbolicLink(path))
            throw new IOException("ordinary export directory required");
        return path;
    }
    private static Path source(Inventory inventory, Entry entry) throws IOException {
        Path current=inventory.root;
        String[] parts=entry.name.split("/");
        for (int i=0;i<parts.length;i++) {
            current=current.resolve(parts[i]);
            if (Files.isSymbolicLink(current)) throw new IOException("export link rejected");
            if (i+1<parts.length) ordinaryDirectory(current);
        }
        if (!Files.isRegularFile(current,LinkOption.NOFOLLOW_LINKS)) throw new IOException("export file required");
        return current;
    }
    static Inventory scan(Path root, BooleanSupplier cancelled, Progress progress) throws IOException {
        Path base=ordinaryDirectory(root).toRealPath(); List<Path> files=new ArrayList<>();
        Files.walkFileTree(base,EnumSet.noneOf(FileVisitOption.class),MAX_DEPTH+1,new SimpleFileVisitor<Path>() {
            @Override public FileVisitResult preVisitDirectory(Path dir,BasicFileAttributes attr) throws IOException {
                check(cancelled); ordinaryDirectory(dir); return FileVisitResult.CONTINUE;
            }
            @Override public FileVisitResult visitFile(Path file,BasicFileAttributes attr) throws IOException {
                check(cancelled);
                if (!attr.isRegularFile() || attr.isSymbolicLink() || files.size()>=MAX_FILES)
                    throw new IOException("export entry budget/type");
                files.add(file); return FileVisitResult.CONTINUE;
            }
        });
        files.sort(Comparator.comparing(p -> base.relativize(p).toString().replace(File.separatorChar,'/')));
        List<Entry> entries=new ArrayList<>(); long total=0;
        for (Path file:files) {
            String name=base.relativize(file).toString().replace(File.separatorChar,'/');
            Entry e=fingerprint(file,name,cancelled,progress,total);
            total=Math.addExact(total,e.bytes); if (total>MAX_BYTES) throw new IOException("export byte budget");
            entries.add(e);
        }
        return new Inventory(base,entries);
    }
    private static Entry fingerprint(Path path,String name,BooleanSupplier cancelled,Progress progress,long base) throws IOException {
        if (!Files.isRegularFile(path,LinkOption.NOFOLLOW_LINKS) || Files.isSymbolicLink(path)) throw new IOException("export file type");
        MessageDigest sha=digest(); CRC32 crc=new CRC32(); long count=0;
        byte[] buffer=new byte[BUFFER];
        try (InputStream in=Files.newInputStream(path,LinkOption.NOFOLLOW_LINKS)) {
            int n; while ((n=in.read(buffer))!=-1) {
                check(cancelled); count+=n; if (count>MAX_BYTES-base) throw new IOException("export byte budget");
                sha.update(buffer,0,n); crc.update(buffer,0,n); progress.bytes(base+count);
            }
        }
        return new Entry(name,count,hex(sha.digest()),crc.getValue());
    }
    private static void verifySources(Inventory inventory, BooleanSupplier cancelled, Progress progress) throws IOException {
        Inventory fresh=scan(inventory.root,cancelled,progress);
        if(fresh.entries.size()!=inventory.entries.size()) throw new IOException("export inventory changed");
        for (int i=0;i<inventory.entries.size();i++) {
            Entry expected=inventory.entries.get(i),actual=fresh.entries.get(i);
            if (!actual.name.equals(expected.name) || actual.bytes!=expected.bytes || actual.crc!=expected.crc || !actual.sha256.equals(expected.sha256))
                throw new IOException("export source changed");
        }
    }
    /** Caller owns two seekable channels for the SAME rw descriptor. Neither
     * channel is closed here. Existing bytes are compared before any append.
     * There is no truncation, deletion, rename or overwrite of a prefix. */
    static Outcome verifyCompleted(Inventory inventory,InputStream input,long expectedBytes,String expectedSha,BooleanSupplier cancelled,Progress progress) throws IOException {
        if(expectedBytes<0||expectedBytes>MAX_BYTES+4L*1024*1024||!expectedSha.matches("[0-9a-f]{64}"))throw new IOException("invalid ZIP receipt");
        verifySources(inventory,cancelled,progress);MessageDigest sha=digest();long count=0;byte[] buffer=new byte[BUFFER];int n;
        while((n=input.read(buffer))!=-1) {
            check(cancelled);if(n==0)throw new IOException("document read made no progress");
            count+=n;if(count>expectedBytes)throw new IOException("document has extra bytes; preserved");
            sha.update(buffer,0,n);progress.bytes(count);
        }
        check(cancelled);
        if(count<expectedBytes)return null; // caller may compare/append a short prefix via rw
        if(!expectedSha.equals(hex(sha.digest())))throw new IOException("document differs; preserved");
        return new Outcome(count,0,expectedSha);
    }
    static Outcome copy(Inventory inventory,FileChannel input,FileChannel output,BooleanSupplier cancelled,Progress progress) throws IOException {
        // Validate every selected source before touching the document.
        verifySources(inventory,cancelled,progress); check(cancelled);
        long prefix=input.size(); if (prefix>MAX_BYTES+4L*1024*1024) throw new IOException("document byte budget");
        Sink sink=new Sink(input,output,prefix,cancelled,progress);
        try (ZipOutputStream zip=new ZipOutputStream(sink,StandardCharsets.UTF_8)) {
            byte[] buffer=new byte[BUFFER];
            for (Entry entry:inventory.entries) {
                check(cancelled);
                ZipEntry item=new ZipEntry(entry.name); item.setMethod(ZipEntry.STORED);
                // Epoch zero has a fixed minimum DOS date plus fixed UT extra;
                // no wall clock, timezone-dependent current time or compression.
                item.setTime(0); item.setSize(entry.bytes); item.setCrc(entry.crc);
                zip.putNextEntry(item); MessageDigest sha=digest(); CRC32 crc=new CRC32(); long count=0;
                try (InputStream in=Files.newInputStream(source(inventory,entry),LinkOption.NOFOLLOW_LINKS)) {
                    int n; while ((n=in.read(buffer))!=-1) {
                        check(cancelled); count+=n; if(count>entry.bytes) throw new IOException("export source grew");
                        sha.update(buffer,0,n); crc.update(buffer,0,n); zip.write(buffer,0,n);
                    }
                }
                if (count!=entry.bytes || crc.getValue()!=entry.crc || !hex(sha.digest()).equals(entry.sha256))
                    throw new IOException("export source changed during copy");
                zip.closeEntry();
            }
            zip.finish();
        }
        check(cancelled);
        if (sink.position<prefix || input.size()!=sink.position) throw new IOException("document has extra/changed bytes");
        output.force(true); String expected=hex(sink.sha.digest());
        MessageDigest actual=digest(); byte[] buffer=new byte[BUFFER]; long position=0;
        while (position<sink.position) {
            check(cancelled); int want=(int)Math.min(buffer.length,sink.position-position);
            read(input,buffer,want,position); actual.update(buffer,0,want); position+=want;
        }
        if (input.size()!=sink.position || !expected.equals(hex(actual.digest()))) throw new IOException("document readback mismatch");
        return new Outcome(sink.position,sink.appended,expected);
    }
    private static final class Sink extends OutputStream {
        final FileChannel input,output; final long prefix;
        final BooleanSupplier cancelled; final Progress progress; final MessageDigest sha=digest();
        final byte[] compare=new byte[BUFFER]; long position,appended;
        Sink(FileChannel input,FileChannel output,long prefix,BooleanSupplier cancelled,Progress progress) {
            this.input=input;this.output=output;this.prefix=prefix;this.cancelled=cancelled;this.progress=progress;
        }
        @Override public void write(int value) throws IOException { write(new byte[]{(byte)value},0,1); }
        @Override public void write(byte[] bytes,int offset,int length) throws IOException {
            while(length>0) {
                check(cancelled); int n=Math.min(length,BUFFER);
                if(position<prefix) {
                    n=(int)Math.min(n,prefix-position); read(input,compare,n,position);
                    for(int i=0;i<n;i++) if(compare[i]!=bytes[offset+i]) throw new IOException("document prefix differs; preserved");
                } else {
                    if(input.size()!=position) throw new IOException("document length changed before append");
                    ByteBuffer buffer=ByteBuffer.wrap(bytes,offset,n); long at=position;
                    while(buffer.hasRemaining()) {
                        check(cancelled); int wrote=output.write(buffer,at);
                        if(wrote<=0) throw new IOException("document write made no progress"); at+=wrote;
                    }
                    appended+=n;
                }
                sha.update(bytes,offset,n); position+=n; offset+=n; length-=n; progress.bytes(position);
            }
        }
    }
    private static void read(FileChannel channel,byte[] bytes,int size,long position) throws IOException {
        ByteBuffer buffer=ByteBuffer.wrap(bytes,0,size);
        while(buffer.hasRemaining()) { int n=channel.read(buffer,position); if(n<=0) throw new IOException("document read made no progress");position+=n; }
    }
    private static MessageDigest digest() {
        try { return MessageDigest.getInstance("SHA-256"); } catch(NoSuchAlgorithmException e) { throw new AssertionError(e); }
    }
    static String hex(byte[] bytes) { StringBuilder out=new StringBuilder(bytes.length*2);for(byte b:bytes)out.append(String.format(Locale.ROOT,"%02x",b&255));return out.toString(); }
}
