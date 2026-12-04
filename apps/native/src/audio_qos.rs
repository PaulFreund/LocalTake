//! Apple audio worker threads: user-interactive QoS, the class Apple reserves
//! for work the user is waiting on. The live output keeps only ~40 ms queued
//! and capture hands over 20 ms buffers; a default-QoS worker can be parked
//! behind UI, video and decoding work on a busy MacBook Air.
const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
unsafe extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
}
/// Raises the calling thread; best effort (an error keeps the old class).
pub(crate) fn interactive() -> bool {
    unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0) == 0 }
}
