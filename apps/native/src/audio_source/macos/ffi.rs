//! Shared Apple SDK layouts, OS symbols and Objective-C block encodings.
use std::ffi::c_void;

#[repr(C)]
pub(crate) struct Queue {
    _private: [u8; 0],
    _opaque: std::marker::PhantomData<(*mut (), std::marker::PhantomPinned)>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Range {
    pub location: isize,
    pub length: isize,
}

pub(crate) const CURRENT_DEVICE: u32 = u32::from_be_bytes(*b"aqcd");
pub(crate) const STREAM_DESCRIPTION: u32 = u32::from_be_bytes(*b"aqft");
pub(crate) const IS_RUNNING: u32 = u32::from_be_bytes(*b"aqrn");
pub(crate) type PropertyListener = extern "C" fn(*mut c_void, *mut Queue, u32);

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct StreamFormat {
    pub sample_rate: f64,
    pub format: u32,
    pub flags: u32,
    pub bytes_per_packet: u32,
    pub frames_per_packet: u32,
    pub bytes_per_frame: u32,
    pub channels: u32,
    pub bits: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct SmpteTime {
    pub subframes: i16,
    pub subframe_divisor: i16,
    pub counter: u32,
    pub kind: u32,
    pub flags: u32,
    pub hours: i16,
    pub minutes: i16,
    pub seconds: i16,
    pub frames: i16,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Timestamp {
    pub sample_time: f64,
    pub host_time: u64,
    pub rate_scalar: f64,
    pub word_clock_time: u64,
    pub smpte: SmpteTime,
    pub flags: u32,
    pub reserved: u32,
}
#[repr(C)]
pub(crate) struct QueueBuffer {
    pub capacity: u32,
    pub data: *mut c_void,
    pub byte_size: u32,
    pub user_data: *mut c_void,
    pub description_capacity: u32,
    pub descriptions: *const c_void,
    pub description_count: u32,
}

#[repr(C)]
pub(crate) struct PacketDescription {
    pub start: i64,
    pub frames: u32,
    pub bytes: u32,
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) mod os {
    use super::*;
    use block2::Block;
    use dispatch2::DispatchQueue;
    use objc2::encode::{Encode, Encoding, RefEncode};

    unsafe impl RefEncode for Queue {
        const ENCODING_REF: Encoding =
            Encoding::Pointer(&Encoding::Struct("OpaqueAudioQueue", &[]));
    }
    macro_rules! encoded {
        ($type:ty, $name:literal, [$($field:ty),*]) => {
            unsafe impl Encode for $type {
                const ENCODING: Encoding = Encoding::Struct($name, &[$(<$field>::ENCODING),*]);
            }
            unsafe impl RefEncode for $type {
                const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
            }
        };
    }
    // Field types and SDK names, including typed packet-description pointers,
    // preserve the block ABI. The real SDK fixture checks these on a Mac.
    encoded!(
        SmpteTime,
        "SMPTETime",
        [i16, i16, u32, u32, u32, i16, i16, i16, i16]
    );
    encoded!(
        Timestamp,
        "AudioTimeStamp",
        [f64, u64, f64, u64, SmpteTime, u32, u32]
    );
    encoded!(
        PacketDescription,
        "AudioStreamPacketDescription",
        [i64, u32, u32]
    );
    encoded!(QueueBuffer, "AudioQueueBuffer", [u32,*mut c_void,u32,*mut c_void,u32,*mut PacketDescription,u32]);
    pub type InputBlock =
        dyn Fn(*mut Queue, *mut QueueBuffer, *const Timestamp, u32, *const PacketDescription);
    pub type OutputBlock = dyn Fn(*mut Queue, *mut QueueBuffer);
    #[repr(C)]
    #[derive(Default)]
    pub struct MachTimebase {
        pub numerator: u32,
        pub denominator: u32,
    }
    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        pub fn AudioQueueNewOutputWithDispatchQueue(
            out: *mut *mut Queue,
            format: *const StreamFormat,
            flags: u32,
            dispatch: &DispatchQueue,
            callback: *mut Block<OutputBlock>,
        ) -> i32;
        pub fn AudioQueueNewInputWithDispatchQueue(
            out: *mut *mut Queue,
            format: *const StreamFormat,
            flags: u32,
            dispatch: &DispatchQueue,
            callback: *mut Block<InputBlock>,
        ) -> i32;
        pub fn AudioQueueSetProperty(
            queue: *mut Queue,
            property: u32,
            data: *const c_void,
            size: u32,
        ) -> i32;
        pub fn AudioQueueGetProperty(
            queue: *mut Queue,
            property: u32,
            data: *mut c_void,
            size: *mut u32,
        ) -> i32;
        pub fn AudioQueueAddPropertyListener(
            queue: *mut Queue,
            property: u32,
            callback: PropertyListener,
            context: *mut c_void,
        ) -> i32;
        pub fn AudioQueueAllocateBuffer(
            queue: *mut Queue,
            size: u32,
            out: *mut *mut QueueBuffer,
        ) -> i32;
        pub fn AudioQueueEnqueueBuffer(
            queue: *mut Queue,
            buffer: *mut QueueBuffer,
            count: u32,
            descriptions: *const PacketDescription,
        ) -> i32;
        pub fn AudioQueueStart(queue: *mut Queue, at: *const Timestamp) -> i32;
        pub fn AudioQueueCreateTimeline(queue: *mut Queue, timeline: *mut *mut c_void) -> i32;
        pub fn AudioQueueGetCurrentTime(
            queue: *mut Queue,
            timeline: *mut c_void,
            timestamp: *mut Timestamp,
            discontinuity: *mut u8,
        ) -> i32;
        pub fn AudioQueueDisposeTimeline(queue: *mut Queue, timeline: *mut c_void) -> i32;
        pub fn AudioQueueStop(queue: *mut Queue, immediate: u8) -> i32;
        pub fn AudioQueueDispose(queue: *mut Queue, immediate: u8) -> i32;
    }
    unsafe extern "C" {
        pub fn mach_timebase_info(out: *mut MachTimebase) -> i32;
        pub fn mach_absolute_time() -> u64;
    }
}
