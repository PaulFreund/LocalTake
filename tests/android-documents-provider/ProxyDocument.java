package org.localtake.studio;

import android.content.Context;
import android.os.Handler;
import android.os.ParcelFileDescriptor;
import android.os.ProxyFileDescriptorCallback;
import android.os.SystemClock;
import android.os.storage.StorageManager;
import android.system.ErrnoException;
import android.system.OsConstants;
import java.io.*;

/** Seekable, bounded app-private provider fixture. Callback I/O runs on the
 * provider's dedicated handler; shell controls never run on that handler. */
final class ProxyDocument extends ProxyFileDescriptorCallback {
    static final long LIMIT=64L*1024*1024, GATE_AT=64L*1024;
    final Context context;
    final File file;
    final String identity,mode;
    final RandomAccessFile storage;
    boolean gateObserved,released;
    long reads,writes;

    private ProxyDocument(Context context,File file,String identity,String mode)throws IOException {
        this.context=context;this.file=file;this.identity=identity;this.mode=mode;
        storage=new RandomAccessFile(file,mode.equals("r")?"r":"rw");
    }
    static ParcelFileDescriptor open(Context context,File file,String identity,String mode,Handler handler)throws IOException {
        if(!mode.equals("r")&&!mode.equals("rw"))throw new IOException("proxy fixture supports only r/rw");
        ProxyDocument callback=new ProxyDocument(context,file,identity,mode);
        try {
            StorageManager manager=context.getSystemService(StorageManager.class);
            if(manager==null)throw new IOException("proxy storage unavailable");
            ParcelFileDescriptor fd=manager.openProxyFileDescriptor(mode.equals("r")?ParcelFileDescriptor.MODE_READ_ONLY:ParcelFileDescriptor.MODE_READ_WRITE,callback,handler);
            callback.event("proxy-opened");return fd;
        } catch(IOException|RuntimeException failure){callback.storage.close();throw failure;}
    }
    void event(String kind){ProviderProbe.event(context,kind,identity,mode,file.length());}
    ErrnoException error(String operation,IOException cause){return new ErrnoException(operation,OsConstants.EIO,cause);}
    void range(long offset,int size,byte[] data)throws ErrnoException {
        if(released)throw new ErrnoException("released",OsConstants.EBADF);
        if(offset<0||size<0||size>data.length||size>1024*1024||offset>LIMIT-size)throw new ErrnoException("range",OsConstants.EINVAL);
    }
    @Override public long onGetSize()throws ErrnoException {
        if(released)throw new ErrnoException("getSize",OsConstants.EBADF);
        try{return storage.length();}catch(IOException e){throw error("getSize",e);}
    }
    @Override public int onRead(long offset,int size,byte[] data)throws ErrnoException {
        range(offset,size,data);
        try {
            storage.seek(offset);int want=(int)Math.min(size,Math.max(0,storage.length()-offset)),read=0;
            while(read<want){int n=storage.read(data,read,want-read);if(n<=0)throw new EOFException("fixture source shortened");read+=n;}
            reads++;return read;
        }catch(IOException e){throw error("read",e);}
    }
    @Override public int onWrite(long offset,int size,byte[] data)throws ErrnoException {
        range(offset,size,data);if(mode.equals("r"))throw new ErrnoException("write",OsConstants.EBADF);
        try {
            if(!gateObserved&&storage.length()>=GATE_AT&&context.getSharedPreferences("provider",Context.MODE_PRIVATE).getBoolean("writeGate",false)) {
                storage.getFD().sync();gateObserved=true;event("write-blocked");long deadline=SystemClock.elapsedRealtime()+30000;
                while(context.getSharedPreferences("provider",Context.MODE_PRIVATE).getBoolean("writeGate",false)) {
                    if(SystemClock.elapsedRealtime()>=deadline){event("write-gate-timeout");throw new IOException("bounded fixture write gate timeout");}
                    SystemClock.sleep(10);
                }
                event("write-unblocked");
            }
            storage.seek(offset);storage.write(data,0,size);writes++;return size;
        }catch(IOException e){throw error("write",e);}
    }
    @Override public void onFsync()throws ErrnoException {
        try{storage.getFD().sync();event("proxy-fsync");}catch(IOException e){throw error("fsync",e);}
    }
    @Override public void onRelease() {
        if(released)return;released=true;
        boolean failed=false;
        try{if(!mode.equals("r"))storage.getFD().sync();}catch(IOException failure){failed=true;}
        try{storage.close();}catch(IOException failure){failed=true;}
        event(failed?"proxy-release-error":"proxy-released");
    }
}
