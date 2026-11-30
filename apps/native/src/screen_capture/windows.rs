//! All immediate-context/GPU access is confined to one MTA owner. Callbacks
//! signal only; no UI work, GPU mapping, file write or encoder in callbacks.
use super::*;
use std::cell::Cell;
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{
                Common::{
                    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
                },
                DXGI_ERROR_WAS_STILL_DRAWING, IDXGIDevice,
            },
        },
        System::WinRT::Direct3D11::{
            CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
        },
    },
};

struct Resources {
    item: GraphicsCaptureItem,
    pool: Option<Direct3D11CaptureFramePool>,
    session: Option<GraphicsCaptureSession>,
    arrived: Option<i64>,
    closed: Option<i64>,
    frames: FrameCounts,
}
impl Resources {
    fn close(&mut self) -> (bool, bool, bool) {
        let mut handlers = true;
        if let (Some(pool), Some(token)) = (&self.pool, self.arrived.take()) {
            handlers &= pool.RemoveFrameArrived(token).is_ok();
        }
        if let Some(token) = self.closed.take() {
            handlers &= self.item.RemoveClosed(token).is_ok();
        }
        let session = self.session.take().is_none_or(|s| s.Close().is_ok());
        let pool = self.pool.take().is_none_or(|p| p.Close().is_ok());
        (session, pool, handlers)
    }
}
impl Drop for Resources {
    fn drop(&mut self) {
        let _ = self.close();
    }
}
#[derive(Default)]
struct FrameCounts {
    opened: Cell<u64>,
    closed: Cell<u64>,
    errors: Cell<u64>,
}
struct FrameLease<'a>(Direct3D11CaptureFrame, &'a FrameCounts);
impl<'a> FrameLease<'a> {
    fn new(frame: Direct3D11CaptureFrame, counts: &'a FrameCounts) -> Self {
        counts.opened.set(counts.opened.get().saturating_add(1));
        Self(frame, counts)
    }
}
impl Drop for FrameLease<'_> {
    fn drop(&mut self) {
        if self.0.Close().is_ok() {
            self.1.closed.set(self.1.closed.get().saturating_add(1));
        } else {
            self.1.errors.set(self.1.errors.get().saturating_add(1));
        }
    }
}
struct Mapping<'a>(&'a ID3D11DeviceContext, &'a ID3D11Texture2D);
impl Drop for Mapping<'_> {
    fn drop(&mut self) {
        unsafe { self.0.Unmap(self.1, 0) };
    }
}

pub(super) fn run(selected: Selected, signal: Arc<Signal>, format: Format) -> Completion {
    let apartment = Apartment::new(RO_INIT_MULTITHREADED);
    let mut resources = Resources {
        item: selected.item.clone(),
        pool: None,
        session: None,
        arrived: None,
        closed: None,
        frames: FrameCounts::default(),
    };
    let result = match &apartment {
        Ok(_) => capture(&selected, &signal, &mut resources, format),
        Err(e) => Err(*e),
    };
    let (session_closed, pool_closed, handlers_removed) = resources.close();
    // A target-close already observed by the consumer must not turn into an
    // apparent successful user stop when join signals stop concurrently.
    let result = result.and_then(|()| {
        if signal.lock().closed {
            Err(Error::TargetClosed)
        } else {
            Ok(())
        }
    });
    let result = result.and_then(|()| {
        if session_closed
            && pool_closed
            && handlers_removed
            && resources.frames.errors.get() == 0
            && resources.frames.opened.get() == resources.frames.closed.get()
        {
            Ok(())
        } else {
            Err(Error::Native("Bildschirm-Freigabe", 0x80004005u32 as i32))
        }
    });
    signal.finish(result);
    let s = signal.lock();
    let completion = Completion {
        end: result,
        published: s.published,
        overwritten: s.overwritten,
        callbacks: s.callbacks,
        frame_leases: resources.frames.opened.get(),
        frames_closed: resources.frames.closed.get(),
        frame_close_errors: resources.frames.errors.get(),
        session_closed,
        pool_closed,
        handlers_removed,
        actual_thread_joined: false,
    };
    drop(s);
    // Every WinRT reference owned by this thread is released before balancing
    // its apartment, including the incoming agile selected-item clone.
    drop(resources);
    drop(selected);
    drop(apartment);
    completion
}
fn capture(
    selected: &Selected,
    signal: &Arc<Signal>,
    resources: &mut Resources,
    format: Format,
) -> Result<()> {
    if signal.stopped() {
        return Ok(());
    }
    if !native(
        "Bildschirm-Unterstützung",
        GraphicsCaptureSession::IsSupported(),
    )? {
        return Err(Error::Unavailable);
    }
    let size = native("Bildschirmgröße", selected.item.Size())?;
    let (width, height, bytes) = dimensions(size.Width, size.Height)?;
    if (width, height) != selected.size {
        return Err(Error::Resized);
    }
    let (mut device, mut context) = (None, None);
    native("Bildschirm-D3D11", unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    })?;
    let device = device.ok_or(Error::Unavailable)?;
    let context = context.ok_or(Error::Unavailable)?;
    let dxgi: IDXGIDevice = native("Bildschirm-DXGI", device.cast())?;
    let inspectable = native("Bildschirm-WinRT-Gerät", unsafe {
        CreateDirect3D11DeviceFromDXGIDevice(&dxgi)
    })?;
    let direct: IDirect3DDevice = native("Bildschirm-WinRT-Gerät", inspectable.cast())?;
    let pool = native(
        "Bildschirm-Bildpuffer",
        Direct3D11CaptureFramePool::CreateFreeThreaded(
            &direct,
            match format {
                Format::PreviewBgra8 => DirectXPixelFormat::B8G8R8A8UIntNormalized,
                Format::SdrScRgb16 => DirectXPixelFormat::R16G16B16A16Float,
            },
            2,
            SizeInt32 {
                Width: width as i32,
                Height: height as i32,
            },
        ),
    )?;
    resources.pool = Some(pool.clone());
    let arrived = signal.clone();
    resources.arrived = Some(native(
        "Bildschirm-Bildereignis",
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            arrived.arrived();
            Ok(())
        })),
    )?);
    let closed = signal.clone();
    resources.closed = Some(native(
        "Bildschirm-Fensterereignis",
        selected.item.Closed(&TypedEventHandler::new(move |_, _| {
            closed.closed();
            Ok(())
        })),
    )?);
    let session = native(
        "Bildschirm-Sitzung",
        pool.CreateCaptureSession(&selected.item),
    )?;
    resources.session = Some(session.clone());
    // This first SDR input excludes the cursor; no borderless-access request.
    native(
        "Bildschirm-Cursorprofil",
        session.SetIsCursorCaptureEnabled(false),
    )?;
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: match format {
            Format::PreviewBgra8 => DXGI_FORMAT_B8G8R8A8_UNORM,
            Format::SdrScRgb16 => DXGI_FORMAT_R16G16B16A16_FLOAT,
        },
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut staging = None;
    native("Bildschirm-Lesepuffer", unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut staging))
    })?;
    let staging = staging.ok_or(Error::Unavailable)?;
    if signal.stopped() {
        return Ok(());
    }
    native("Bildschirmaufnahme starten", session.StartCapture())?;
    let mut last_seen = None;
    let mut last_published = None;
    while signal.wait()? {
        // Only the two configured pool slots can be held/drained. Keep the
        // newest frame and return all older GPU leases immediately.
        let mut latest = None;
        for _ in 0..2 {
            match pool.TryGetNextFrame() {
                Ok(frame) => latest = Some(FrameLease::new(frame, &resources.frames)),
                // An empty pool returns a successful null ABI pointer. In
                // windows-core 0.62 this projects as Error::empty(), code 0.
                Err(error) if error.code().0 == 0 => break,
                Err(error) => return Err(Error::Native("Bildschirmbild", error.code().0)),
            }
        }
        let Some(frame) = latest else {
            continue;
        };
        if signal.stopped() {
            return Ok(());
        }
        let current = native("Bildschirm-Bildgröße", frame.0.ContentSize())?;
        if (current.Width, current.Height) != (width as i32, height as i32) {
            return Err(Error::Resized);
        }
        let timestamp = native("Bildschirm-QPC-Zeit", frame.0.SystemRelativeTime())?.Duration;
        if timestamp <= 0 || last_seen.is_some_and(|previous| timestamp <= previous) {
            return Err(Error::Timestamp);
        }
        last_seen = Some(timestamp);
        // Explicit raw-input ceiling of30fps, before GPU readback. This is not
        // yet an Original recorder or a claim of a sustained30fps stream.
        if last_published.is_some_and(|previous| timestamp - previous < 333_334) {
            continue;
        }
        if let Some(frame) = copy(
            &frame.0,
            &context,
            &staging,
            (width, height, bytes),
            signal,
            timestamp,
            format,
        )? {
            if !signal.publish(frame) {
                return Ok(());
            }
            last_published = Some(timestamp);
        }
    }
    Ok(())
}
fn copy(
    frame: &Direct3D11CaptureFrame,
    context: &ID3D11DeviceContext,
    staging: &ID3D11Texture2D,
    size: (u32, u32, usize),
    signal: &Signal,
    timestamp: i64,
    format: Format,
) -> Result<Option<Frame>> {
    let (width, height, bytes) = size;
    let surface = native("Bildschirm-Oberfläche", frame.Surface())?;
    let access: IDirect3DDxgiInterfaceAccess = native("Bildschirm-Oberfläche", surface.cast())?;
    let texture: ID3D11Texture2D = native("Bildschirm-Textur", unsafe { access.GetInterface() })?;
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut desc) };
    if desc.Width < width
        || desc.Height < height
        || desc.Format
            != match format {
                Format::PreviewBgra8 => DXGI_FORMAT_B8G8R8A8_UNORM,
                Format::SdrScRgb16 => DXGI_FORMAT_R16G16B16A16_FLOAT,
            }
        || desc.SampleDesc.Count != 1
    {
        return Err(Error::Size);
    }
    let region = D3D11_BOX {
        left: 0,
        top: 0,
        front: 0,
        right: width,
        bottom: height,
        back: 1,
    };
    unsafe { context.CopySubresourceRegion(staging, 0, 0, 0, 0, &texture, 0, Some(&region)) };
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    let deadline = Instant::now() + Duration::from_millis(250);
    loop {
        if signal.stopped() {
            return Ok(None);
        }
        match unsafe {
            context.Map(
                staging,
                0,
                D3D11_MAP_READ,
                D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                Some(&mut mapped),
            )
        } {
            Ok(()) => break,
            Err(error) if error.code() == DXGI_ERROR_WAS_STILL_DRAWING => {
                if Instant::now() >= deadline {
                    return Err(Error::Timeout);
                }
                let guard = signal.lock();
                if guard.stop {
                    return Ok(None);
                }
                drop(
                    signal
                        .wake
                        .wait_timeout(guard, Duration::from_millis(2))
                        .unwrap_or_else(|e| e.into_inner()),
                );
            }
            Err(error) => return Err(Error::Native("Bildschirm-Lesen", error.code().0)),
        }
    }
    let _mapping = Mapping(context, staging);
    let output_row = width as usize * 4;
    let row = width as usize
        * match format {
            Format::PreviewBgra8 => 4,
            Format::SdrScRgb16 => 8,
        };
    if mapped.pData.is_null() || (mapped.RowPitch as usize) < row {
        return Err(Error::Size);
    }
    let stride = mapped.RowPitch as usize;
    let mut data = vec![0; bytes];
    for y in 0..height as usize {
        // D3D maps at least RowPitch*Height for this exact staging descriptor.
        let input =
            unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>().add(y * stride), row) };
        let output = &mut data[y * output_row..(y + 1) * output_row];
        match format {
            Format::PreviewBgra8 => output.copy_from_slice(input),
            Format::SdrScRgb16 => color::row(input, output)?,
        }
    }
    Ok(Some(Frame {
        width,
        height,
        at_hns: timestamp,
        bytes: data,
    }))
}
