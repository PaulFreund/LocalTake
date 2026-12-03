//! Apple Silicon lobby preview. After preview admission the camera's packed
//! NV12 is copied into shared Metal storage and converted at the shown size.
use super::{Frame, Matrix, display_transfer, thumbnail_size};
use crate::video_source::{Color, Transfer};
use objc2::{
    Encode, Encoding, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_foundation::NSString;
use std::{
    cell::RefCell,
    ffi::c_void,
    ptr,
    sync::{Once, OnceLock},
};

type Object = Retained<AnyObject>;
const SHARED_STORAGE: usize = 0; // MTLResourceStorageModeShared
const COMPLETED: usize = 4; // MTLCommandBufferStatusCompleted

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut AnyObject;
}

#[repr(C)]
struct Grid {
    width: usize,
    height: usize,
    depth: usize,
}

// SAFETY: Three consecutive NSUInteger values, the SDK's MTLSize layout.
unsafe impl Encode for Grid {
    const ENCODING: Encoding =
        Encoding::Struct("?", &[usize::ENCODING, usize::ENCODING, usize::ENCODING]);
}

impl Grid {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            depth: 1,
        }
    }
}

// Matches Preview in preview_metal.metal. Only 32-bit scalars are in this layout.
#[repr(C)]
struct Parameters {
    source_width: u32,
    source_height: u32,
    width: u32,
    height: u32,
    matrix: [i32; 6],
    transfer: u32,
}

impl Parameters {
    fn new(size: (u32, u32), color: Color, target: (u32, u32)) -> Self {
        let (width, height) = thumbnail_size(size, target, true);
        let (matrix, transfer) = match Matrix::for_color(color) {
            None => ([0; 6], 0),
            Some((matrix, Transfer::Srgb)) => (matrix.0, 1),
            Some((matrix, Transfer::Bt709)) => (matrix.0, 2),
        };
        Self {
            source_width: size.0,
            source_height: size.1,
            width,
            height,
            matrix,
            transfer,
        }
    }
}

struct Buffer {
    object: Object,
    capacity: usize,
}

impl Buffer {
    fn new(device: &AnyObject, capacity: usize) -> Option<Self> {
        let object: Option<Object> =
            unsafe { msg_send![device, newBufferWithLength: capacity, options: SHARED_STORAGE] };
        Some(Self {
            object: object?,
            capacity,
        })
    }

    fn contents(&self) -> Option<ptr::NonNull<u8>> {
        let address: *mut c_void = unsafe { msg_send![&*self.object, contents] };
        ptr::NonNull::new(address.cast())
    }
}

#[derive(Default)]
struct Scratch {
    input: Option<Buffer>,
    output: Option<Buffer>,
}

fn buffer<'a>(
    slot: &'a mut Option<Buffer>,
    device: &AnyObject,
    length: usize,
) -> Option<&'a Buffer> {
    if slot.as_ref().is_none_or(|buffer| buffer.capacity < length) {
        *slot = Some(Buffer::new(device, length)?);
    }
    slot.as_ref()
}

struct Gpu {
    device: Object,
    queue: Object,
    pipeline: Object,
    lut: Buffer,
}

// SAFETY: Metal devices and command queues allow calls from multiple threads.
// The pipeline is immutable and the table is written only before publication.
// Each caller owns its mutable input/output buffers, encoder and command buffer.
unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}

static GPU: OnceLock<Option<Gpu>> = OnceLock::new();
thread_local! {
    static SCRATCH: RefCell<Scratch> = RefCell::default();
}

fn initialize() -> Option<&'static Gpu> {
    GPU.get_or_init(|| autoreleasepool(|_| Gpu::new())).as_ref()
}

pub(super) fn prepare() {
    // Let video start on the CPU if the library is still being compiled.
    static START: Once = Once::new();
    START.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("preview-metal".into())
            .spawn(|| {
                let _ = initialize();
            });
    });
}

impl Gpu {
    fn new() -> Option<Self> {
        // MTLCreateSystemDefaultDevice returns an owned reference.
        let device = unsafe { Retained::from_raw(MTLCreateSystemDefaultDevice()) }?;
        let source = NSString::from_str(include_str!("preview_metal.metal"));
        let mut error = ptr::null_mut::<AnyObject>();
        let library: Option<Object> = unsafe {
            msg_send![&*device, newLibraryWithSource: &*source,
                options: ptr::null::<AnyObject>(), error: &mut error as *mut *mut AnyObject]
        };
        if library.is_none()
            && let Some(error) = unsafe { error.as_ref() }
        {
            let detail: Retained<NSString> = unsafe { msg_send![error, localizedDescription] };
            eprintln!("Metal-Videovorschau: {detail}");
        }
        let library = library?;
        let name = NSString::from_str("nv12_buffer_preview");
        let function: Option<Object> = unsafe { msg_send![&*library, newFunctionWithName: &*name] };
        let function = function?;
        let pipeline: Option<Object> = unsafe {
            msg_send![&*device, newComputePipelineStateWithFunction: &*function,
                error: ptr::null_mut::<*mut AnyObject>()]
        };
        let queue: Option<Object> = unsafe { msg_send![&*device, newCommandQueue] };
        let table = display_transfer();
        let lut = Buffer::new(&device, table.len())?;
        unsafe { ptr::copy_nonoverlapping(table.as_ptr(), lut.contents()?.as_ptr(), table.len()) };
        Some(Self {
            device,
            queue: queue?,
            pipeline: pipeline?,
            lut,
        })
    }

    fn render(
        &self,
        scratch: &mut Scratch,
        parameters: Parameters,
        at_us: u64,
        bytes: &[u8],
    ) -> Option<Frame> {
        let width = parameters.width as usize;
        let height = parameters.height as usize;
        let length = width * height * 3;
        let input = buffer(&mut scratch.input, &self.device, bytes.len())?;
        let output = buffer(&mut scratch.output, &self.device, length)?;
        let pixels = output.contents()?;
        // The caller validated the NV12 extent. This thread owns the buffer
        // and its previous command has finished.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), input.contents()?.as_ptr(), bytes.len())
        };
        let command: Option<Object> = unsafe { msg_send![&*self.queue, commandBuffer] };
        let command = command?;
        let encoder: Option<Object> = unsafe { msg_send![&*command, computeCommandEncoder] };
        let encoder = encoder?;
        let threads = Grid::new(32, 4);
        let groups = Grid::new(
            width.div_ceil(threads.width),
            height.div_ceil(threads.height),
        );
        unsafe {
            let _: () = msg_send![&*encoder, setComputePipelineState: &*self.pipeline];
            let _: () =
                msg_send![&*encoder, setBuffer: &*output.object, offset: 0usize, atIndex: 0usize];
            let _: () =
                msg_send![&*encoder, setBuffer: &*self.lut.object, offset: 0usize, atIndex: 1usize];
            let _: () =
                msg_send![&*encoder, setBuffer: &*input.object, offset: 0usize, atIndex: 3usize];
            let _: () = msg_send![&*encoder, setBytes: ptr::from_ref(&parameters).cast::<c_void>(),
                length: size_of::<Parameters>(), atIndex: 2usize];
            let _: () =
                msg_send![&*encoder, dispatchThreadgroups: groups, threadsPerThreadgroup: threads];
            let _: () = msg_send![&*encoder, endEncoding];
            let _: () = msg_send![&*command, commit];
            let _: () = msg_send![&*command, waitUntilCompleted];
        }
        let status: usize = unsafe { msg_send![&*command, status] };
        if status != COMPLETED {
            return None;
        }
        // Shared storage is coherent after completion. Slint needs owned CPU
        // pixels, so copy the tile only, and reuse the GPU storage on this thread.
        let rgb = unsafe { std::slice::from_raw_parts(pixels.as_ptr(), length) }.to_vec();
        Some(Frame {
            width: parameters.width,
            height: parameters.height,
            rgb,
            at_us,
            monochrome: parameters.transfer == 0,
        })
    }
}

pub(super) fn packed(
    size: (u32, u32),
    color: Color,
    at_us: u64,
    bytes: &[u8],
    target: (u32, u32),
) -> Option<Frame> {
    let gpu = GPU.get()?.as_ref()?;
    autoreleasepool(|_| {
        SCRATCH.with_borrow_mut(|scratch| {
            gpu.render(scratch, Parameters::new(size, color, target), at_us, bytes)
        })
    })
}

#[cfg(test)]
#[path = "preview_metal_tests.rs"]
mod tests;
