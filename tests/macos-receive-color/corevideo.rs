//! Actual CoreVideo metadata-only backend, selected only by a Mac rustc host.
//! Allocates two synthetic 64x64 420v buffers; no decoder, device or application.
#![allow(non_snake_case, non_upper_case_globals)]
use super::{CFString, Counts, Handle, Spec};
use std::{cell::RefCell, collections::HashMap, ffi::{c_void,CString}, ptr};
pub const BACKEND: &str = "actual-corevideo-synthetic-attachments";
#[derive(Default)]
struct State { counts: Counts, outstanding: HashMap<usize,usize>, buffers: usize }
thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }
#[link(name="CoreFoundation",kind="framework")]
unsafe extern "C" {
    #[link_name="CFRelease"] fn release(value: *const c_void);
    #[link_name="CFEqual"] fn equal(a: *const c_void,b: *const c_void)->u8;
    fn CFStringCreateWithCString(allocator:*const c_void,text:*const i8,encoding:u32)->*const CFString;
    fn CFStringCreateMutable(allocator:*const c_void,capacity:isize)->*mut CFString;
    fn CFStringAppend(text:*mut CFString,append:*const CFString);
    fn CFNumberCreate(allocator:*const c_void,kind:isize,value:*const c_void)->*const c_void;
    static kCFBooleanTrue:*const c_void;
}
#[link(name="CoreVideo",kind="framework")]
unsafe extern "C" {
    fn CVPixelBufferCreate(allocator:*const c_void,width:usize,height:usize,format:u32,attrs:*const c_void,out:*mut Handle)->i32;
    fn CVBufferSetAttachment(buffer:Handle,key:*const CFString,value:*const c_void,mode:u32);
    fn CVBufferRemoveAttachment(buffer:Handle,key:*const CFString);
    #[link_name="CVBufferCopyAttachment"] fn copy(buffer:Handle,key:*const CFString,mode:*mut u32)->*const c_void;
    pub static kCVImageBufferColorPrimariesKey:*const CFString;
    pub static kCVImageBufferTransferFunctionKey:*const CFString;
    pub static kCVImageBufferYCbCrMatrixKey:*const CFString;
    pub static kCVImageBufferColorPrimaries_ITU_R_709_2:*const CFString;
    pub static kCVImageBufferTransferFunction_ITU_R_709_2:*const CFString;
    pub static kCVImageBufferTransferFunction_sRGB:*const CFString;
    pub static kCVImageBufferYCbCrMatrix_ITU_R_709_2:*const CFString;
    pub static kCVImageBufferYCbCrMatrix_ITU_R_601_4:*const CFString;
    static kCVImageBufferColorPrimaries_ITU_R_2020:*const CFString;
    static kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ:*const CFString;
    static kCVImageBufferTransferFunction_ITU_R_2100_HLG:*const CFString;
    static kCVImageBufferTransferFunction_UseGamma:*const CFString;
}
pub fn create()->Handle {
    let mut raw=ptr::null_mut();
    assert_eq!(unsafe{CVPixelBufferCreate(ptr::null(),64,64,u32::from_be_bytes(*b"420v"),ptr::null(),&mut raw)},0);
    assert!(!raw.is_null()); STATE.with(|s|s.borrow_mut().buffers+=1); raw
}
pub fn set(buffer:Handle,index:usize,spec:Spec) {
    unsafe {
        let key=[kCVImageBufferColorPrimariesKey,kCVImageBufferTransferFunctionKey,kCVImageBufferYCbCrMatrixKey][index];
        CVBufferRemoveAttachment(buffer,key);
        if matches!(spec,Spec::Missing) { return; }
        let (value,owned)=match spec {
            Spec::Boolean=>(kCFBooleanTrue,false),
            Spec::Number=>{let v=709i32;(CFNumberCreate(ptr::null(),3,(&v as *const i32).cast()),true)},
            Spec::Text(label)=>{
                let canonical=match label {
                    "709"=>[kCVImageBufferColorPrimaries_ITU_R_709_2,kCVImageBufferTransferFunction_ITU_R_709_2,kCVImageBufferYCbCrMatrix_ITU_R_709_2][index],
                    "601"=>kCVImageBufferYCbCrMatrix_ITU_R_601_4,
                    "srgb"=>kCVImageBufferTransferFunction_sRGB,
                    "2020"=>kCVImageBufferColorPrimaries_ITU_R_2020,
                    "pq"=>kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ,
                    "hlg"=>kCVImageBufferTransferFunction_ITU_R_2100_HLG,
                    "gamma"=>kCVImageBufferTransferFunction_UseGamma,
                    "unknown"=>ptr::null(),
                    _=>panic!("unsupported fixture label"),
                };
                let text=CFStringCreateMutable(ptr::null(),0);assert!(!text.is_null());
                if canonical.is_null() { let unknown=CString::new("LocalTake unsupported color fixture").unwrap();let string=CFStringCreateWithCString(ptr::null(),unknown.as_ptr(),0x08000100);assert!(!string.is_null());CFStringAppend(text,string);release(string.cast()); }
                else { CFStringAppend(text,canonical);assert_ne!(text.cast_const(),canonical,"distinct equal-valued object"); }
                (text.cast_const().cast(),true)
            },
            Spec::Missing=>unreachable!(),
        };
        assert!(!value.is_null());CVBufferSetAttachment(buffer,key,value,1);if owned {release(value);}
    }
}
pub unsafe fn CVBufferCopyAttachment(buffer:Handle,key:*const CFString,mode:*mut u32)->*const c_void {
    let value=unsafe{copy(buffer,key,mode)};
    STATE.with(|cell| {let mut s=cell.borrow_mut();s.counts.queries+=1;if !value.is_null(){*s.outstanding.entry(value as usize).or_default()+=1;s.counts.copies+=1;s.counts.outstanding+=1;}});value
}
pub unsafe fn CFEqual(a:*const c_void,b:*const c_void)->u8 {unsafe{equal(a,b)}}
pub unsafe fn CFRelease(value:Handle) {
    STATE.with(|cell| {let mut s=cell.borrow_mut();let n=s.outstanding.get_mut(&(value as usize)).expect("release must correspond to a copied attachment");assert!(*n>0);*n-=1;if *n==0{s.outstanding.remove(&(value as usize));}s.counts.releases+=1;s.counts.outstanding=s.counts.outstanding.checked_sub(1).unwrap();});unsafe{release(value.cast_const());}
}
pub fn destroy(buffer:Handle) {unsafe{release(buffer.cast_const());}STATE.with(|s|s.borrow_mut().buffers-=1);}
pub fn counts()->Counts {STATE.with(|s|s.borrow().counts)}
pub fn finished() {STATE.with(|s|{let s=s.borrow();assert_eq!(s.buffers,0);assert!(s.outstanding.is_empty());});}
