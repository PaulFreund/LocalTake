//! Test-only CF/CoreVideo boundary model. Not an Apple SDK/runtime substitute.
#![allow(non_snake_case, non_upper_case_globals)]
use super::{CFString, Counts, Handle, Spec};
use std::{cell::RefCell, collections::HashMap, ffi::c_void, ptr};
pub const BACKEND: &str = "scripted-cf-boundary";
#[derive(Clone, Debug, PartialEq, Eq)]
enum Value { Text(String), Number, Boolean }
#[derive(Default)]
struct State {
    next: usize,
    values: HashMap<usize, (Value, usize)>,
    buffers: HashMap<usize, [Option<usize>; 3]>,
    counts: Counts,
}
thread_local! { static STATE: RefCell<State> = RefCell::new(State { next: 100, ..State::default() }); }
macro_rules! constant { ($name:ident, $id:expr) => { pub static mut $name: *const CFString = $id as *const CFString; }; }
constant!(kCVImageBufferColorPrimariesKey, 1usize);
constant!(kCVImageBufferTransferFunctionKey, 2usize);
constant!(kCVImageBufferYCbCrMatrixKey, 3usize);
constant!(kCVImageBufferColorPrimaries_ITU_R_709_2, 4usize);
constant!(kCVImageBufferTransferFunction_ITU_R_709_2, 5usize);
constant!(kCVImageBufferTransferFunction_sRGB, 6usize);
constant!(kCVImageBufferYCbCrMatrix_ITU_R_709_2, 7usize);
constant!(kCVImageBufferYCbCrMatrix_ITU_R_601_4, 8usize);
fn constant_value(id: usize) -> Value {
    Value::Text(match id { 4 | 5 | 7 => "709", 6 => "srgb", 8 => "601", _ => panic!("unknown constant") }.into())
}
pub fn create() -> Handle {
    STATE.with(|cell| { let mut s=cell.borrow_mut(); s.next+=1; let id=s.next; assert!(s.buffers.insert(id,[None;3]).is_none()); id as Handle })
}
pub fn set(buffer: Handle, key: usize, spec: Spec) {
    STATE.with(|cell| {
        let mut s=cell.borrow_mut();
        if let Some(old)=s.buffers.get_mut(&(buffer as usize)).unwrap()[key].take() {
            let (_, refs)=s.values.remove(&old).unwrap(); assert_eq!(refs,1,"buffer owns its sole reference between reads");
        }
        if matches!(spec,Spec::Missing) { return; }
        let value=match spec { Spec::Text(t)=>Value::Text(t.into()), Spec::Number=>Value::Number, Spec::Boolean=>Value::Boolean, Spec::Missing=>unreachable!() };
        s.next+=1; let id=s.next; assert!(s.values.insert(id,(value,1)).is_none()); s.buffers.get_mut(&(buffer as usize)).unwrap()[key]=Some(id);
    });
}
pub unsafe fn CVBufferCopyAttachment(buffer: Handle, key: *const CFString, mode: *mut u32) -> *const c_void {
    assert!(mode.is_null());
    STATE.with(|cell| {
        let mut s=cell.borrow_mut(); s.counts.queries+=1;
        let id=s.buffers[&(buffer as usize)][(key as usize).checked_sub(1).unwrap()];
        if let Some(id)=id { s.values.get_mut(&id).unwrap().1+=1; s.counts.copies+=1; s.counts.outstanding+=1; id as *const c_void } else { ptr::null() }
    })
}
pub unsafe fn CFEqual(a: *const c_void, b: *const c_void) -> u8 {
    assert!(!a.is_null()&&!b.is_null());
    STATE.with(|cell| { let s=cell.borrow(); let value=&s.values[&(a as usize)].0; let expected=constant_value(b as usize); assert_ne!(a,b,"equal strings are distinct objects"); u8::from(*value==expected) })
}
pub unsafe fn CFRelease(value: Handle) {
    STATE.with(|cell| { let mut s=cell.borrow_mut(); let refs=&mut s.values.get_mut(&(value as usize)).expect("releasing live copied value").1; assert!(*refs>1,"must not release the buffer's borrowed reference"); *refs-=1; s.counts.releases+=1; s.counts.outstanding=s.counts.outstanding.checked_sub(1).unwrap(); });
}
pub fn destroy(buffer: Handle) {
    STATE.with(|cell| { let mut s=cell.borrow_mut(); for id in s.buffers.remove(&(buffer as usize)).unwrap().into_iter().flatten() { let (_,refs)=s.values.remove(&id).unwrap(); assert_eq!(refs,1); } });
}
pub fn counts() -> Counts { STATE.with(|cell|cell.borrow().counts) }
pub fn finished() { STATE.with(|cell| { let s=cell.borrow(); assert!(s.values.is_empty()&&s.buffers.is_empty()); }); }
