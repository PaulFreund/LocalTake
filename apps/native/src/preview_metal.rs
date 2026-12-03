//! Apple Silicon display conversion. The decoder's two IOSurface planes can
//! be sampled without mapping them on the CPU. The camera observer supplies
//! packed NV12, which we copy to shared storage after preview admission.
use super::{Frame, Matrix, PREVIEW_HEIGHT, PREVIEW_WIDTH, display_transfer, thumbnail_size};
use crate::{
    video_encoder::macos::{
        ffi::{Handle, kCVPixelBufferPixelFormatTypeKey},
        native::{Retained as Cf, dict_ptr, dictionary},
    },
    video_source::{Color, Transfer},
};
use objc2::{
    Encode, Encoding, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_foundation::NSString;
use std::{cell::RefCell, ffi::c_void, ptr, sync::OnceLock};

type Object = Retained<AnyObject>;
const SHARED_STORAGE: usize = 0; // MTLResourceStorageModeShared
const COMPLETED: usize = 4; // MTLCommandBufferStatusCompleted
const R8_UNORM: usize = 10;
const RG8_UNORM: usize = 30;

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut AnyObject;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferIOSurfacePropertiesKey: *const CFString;
    static kCVPixelBufferMetalCompatibilityKey: *const CFString;
    fn CVMetalTextureCacheCreate(
        allocator: *const c_void,
        cache_attributes: *const CFDictionary,
        device: *const AnyObject,
        texture_attributes: *const CFDictionary,
        cache: *mut Handle,
    ) -> i32;
    fn CVMetalTextureCacheCreateTextureFromImage(
        allocator: *const c_void,
        cache: Handle,
        image: Handle,
        texture_attributes: *const CFDictionary,
        pixel_format: usize,
        width: usize,
        height: usize,
        plane: usize,
        texture: *mut Handle,
    ) -> i32;
    fn CVMetalTextureGetTexture(texture: Handle) -> *const AnyObject;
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
    fn new(size: (u32, u32), color: Color, target: (u32, u32), upscale: bool) -> Self {
        let (width, height) = thumbnail_size(size, target, upscale);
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
    texture_cache: Option<Cf>,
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
    planes: Object,
    packed: Object,
    lut: Buffer,
}

// SAFETY: Metal devices and command queues allow calls from multiple threads.
// The pipelines are immutable and the table is written only before publication.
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

pub(crate) fn prepare() {
    // Let video start on the CPU if the library is still being compiled.
    let _ = std::thread::Builder::new()
        .name("preview-metal".into())
        .spawn(|| {
            let _ = initialize();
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
        let pipeline = |name: &str| -> Option<Object> {
            let name = NSString::from_str(name);
            let function: Option<Object> =
                unsafe { msg_send![&*library, newFunctionWithName: &*name] };
            let function = function?;
            unsafe {
                msg_send![&*device, newComputePipelineStateWithFunction: &*function,
                    error: ptr::null_mut::<*mut AnyObject>()]
            }
        };
        let planes = pipeline("nv12_planes_preview")?;
        let packed = pipeline("nv12_buffer_preview")?;
        let queue: Option<Object> = unsafe { msg_send![&*device, newCommandQueue] };
        let table = display_transfer();
        let lut = Buffer::new(&device, table.len())?;
        unsafe { ptr::copy_nonoverlapping(table.as_ptr(), lut.contents()?.as_ptr(), table.len()) };
        Some(Self {
            device,
            queue: queue?,
            planes,
            packed,
            lut,
        })
    }

    fn render(
        &self,
        scratch: &mut Option<Buffer>,
        pipeline: &AnyObject,
        parameters: Parameters,
        at_us: u64,
        bind: impl FnOnce(&AnyObject),
    ) -> Option<Frame> {
        let width = parameters.width as usize;
        let height = parameters.height as usize;
        let length = width * height * 3;
        let output = buffer(scratch, &self.device, length)?;
        let pixels = output.contents()?;
        let command: Option<Object> = unsafe { msg_send![&*self.queue, commandBuffer] };
        let command = command?;
        let encoder: Option<Object> = unsafe { msg_send![&*command, computeCommandEncoder] };
        let encoder = encoder?;
        let threads = Grid::new(32, 4);
        let groups = Grid::new(
            width.div_ceil(threads.width),
            height.div_ceil(threads.height),
        );
        bind(&encoder);
        unsafe {
            let _: () = msg_send![&*encoder, setComputePipelineState: pipeline];
            let _: () =
                msg_send![&*encoder, setBuffer: &*output.object, offset: 0usize, atIndex: 0usize];
            let _: () =
                msg_send![&*encoder, setBuffer: &*self.lut.object, offset: 0usize, atIndex: 1usize];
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
            let input = buffer(&mut scratch.input, &gpu.device, bytes.len())?;
            // The caller has validated the packed NV12 extent. There is no
            // other writer or in-flight command using this thread's buffer.
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), input.contents()?.as_ptr(), bytes.len())
            };
            gpu.render(
                &mut scratch.output,
                &gpu.packed,
                Parameters::new(size, color, target, true),
                at_us,
                |encoder| unsafe {
                    msg_send![encoder, setBuffer: &*input.object, offset: 0usize, atIndex: 3usize]
                },
            )
        })
    })
}

pub(crate) fn pixel_buffer_attributes(
    pixel: &CFNumber,
) -> CFRetained<CFDictionary<CFString, CFType>> {
    let surface = dictionary(&[]);
    dictionary(&[
        (
            unsafe { &*kCVPixelBufferPixelFormatTypeKey },
            pixel.as_ref(),
        ),
        (
            unsafe { &*kCVPixelBufferIOSurfacePropertiesKey },
            surface.as_ref(),
        ),
        (
            unsafe { &*kCVPixelBufferMetalCompatibilityKey },
            CFBoolean::new(true).as_ref(),
        ),
    ])
}

fn texture_cache(device: &AnyObject) -> Option<Cf> {
    let mut raw = ptr::null_mut();
    let code = unsafe {
        CVMetalTextureCacheCreate(ptr::null(), ptr::null(), device, ptr::null(), &mut raw)
    };
    let cache = unsafe { Cf::adopt(raw) };
    if code != 0 {
        return None;
    }
    cache
}

/// Only the top-left visible SPS area enters the compute pass.
///
/// # Safety
/// The caller owns an immutable NV12 CVPixelBuffer. Its plane dimensions must
/// match `decoded`, and `visible` must lie within that image.
pub(crate) unsafe fn pixel_buffer(
    image: &Cf,
    decoded: (usize, usize),
    visible: (u32, u32),
    color: Color,
    target: (u32, u32),
) -> Option<Frame> {
    let gpu = GPU.get()?.as_ref()?;
    let target = (target.0.min(PREVIEW_WIDTH), target.1.min(PREVIEW_HEIGHT));
    autoreleasepool(|_| {
        SCRATCH.with_borrow_mut(|scratch| {
            if scratch.texture_cache.is_none() {
                scratch.texture_cache = Some(texture_cache(&gpu.device)?);
            }
            let cache = scratch.texture_cache.as_ref()?;
            let texture = |plane, format, width, height| {
                let mut raw = ptr::null_mut();
                let code = unsafe {
                    CVMetalTextureCacheCreateTextureFromImage(
                        ptr::null(),
                        cache.raw(),
                        image.raw(),
                        ptr::null(),
                        format,
                        width,
                        height,
                        plane,
                        &mut raw,
                    )
                };
                let texture = unsafe { Cf::adopt(raw) };
                if code != 0 {
                    return None;
                }
                texture
            };
            let y = texture(0, R8_UNORM, decoded.0, decoded.1)?;
            let uv = texture(1, RG8_UNORM, decoded.0 / 2, decoded.1 / 2)?;
            let y_plane = unsafe { CVMetalTextureGetTexture(y.raw()).as_ref() }?;
            let uv_plane = unsafe { CVMetalTextureGetTexture(uv.raw()).as_ref() }?;
            // Keep the CVMetalTexture owners and the decoder image alive until
            // the command finishes. Metal does not retain those CF wrappers.
            gpu.render(
                &mut scratch.output,
                &gpu.planes,
                Parameters::new(visible, color, target, false),
                0,
                |encoder| unsafe {
                    let _: () = msg_send![encoder, setTexture: y_plane, atIndex: 0usize];
                    msg_send![encoder, setTexture: uv_plane, atIndex: 1usize]
                },
            )
        })
    })
}

#[cfg(test)]
#[path = "preview_metal_tests.rs"]
mod tests;
