use super::{Backend, Error, Field, Inventory, append};
use objc2::{
    extern_class, extern_methods,
    rc::{Retained, autoreleasepool},
    runtime::Bool,
};
use objc2_foundation::{NSArray, NSObject, NSString};
use std::{
    ffi::{c_char, c_void},
    marker::PhantomData,
    rc::Rc,
    sync::atomic::AtomicBool,
};

extern_class!(
    #[unsafe(super(NSObject))]
    struct AVCaptureDevice;
);
extern_class!(
    #[unsafe(super(NSObject))]
    struct AVCaptureDeviceDiscoverySession;
);
impl AVCaptureDevice {
    extern_methods!(
        #[unsafe(method(authorizationStatusForMediaType:))]
        #[unsafe(method_family=none)]
        unsafe fn authorizationStatusForMediaType(media_type: &NSString) -> isize;
        #[unsafe(method(uniqueID))]
        #[unsafe(method_family=none)]
        unsafe fn uniqueID(&self) -> Option<Retained<NSString>>;
        #[unsafe(method(localizedName))]
        #[unsafe(method_family=none)]
        unsafe fn localizedName(&self) -> Option<Retained<NSString>>;
        #[unsafe(method(isConnected))]
        #[unsafe(method_family=none)]
        unsafe fn isConnected(&self) -> Bool;
        #[unsafe(method(isSuspended))]
        #[unsafe(method_family=none)]
        unsafe fn isSuspended(&self) -> Bool;
    );
}
impl AVCaptureDeviceDiscoverySession {
    extern_methods!(
        #[unsafe(method(discoverySessionWithDeviceTypes:mediaType:position:))]
        #[unsafe(method_family=none)]
        unsafe fn discoverySessionWithDeviceTypes_mediaType_position(
            types: &NSArray<NSString>,
            media: &NSString,
            position: isize,
        ) -> Option<Retained<Self>>;
        #[unsafe(method(devices))]
        #[unsafe(method_family=none)]
        unsafe fn devices(&self) -> Option<Retained<NSArray<AVCaptureDevice>>>;
    );
}
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: &'static NSString;
    static AVCaptureDeviceTypeBuiltInWideAngleCamera: &'static NSString;
}
unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}
// Constants added after our existing macOS12 minimum are resolved from the
// already-linked framework, not strongly imported into the binary. No dlopen.
fn external_type() -> Result<Retained<NSString>, Error> {
    super::external_type(|name| {
        let address = unsafe { dlsym((-2isize) as *mut c_void, name.as_ptr()) };
        if !address.is_null() {
            let value = unsafe { address.cast::<*mut NSString>().read() };
            return unsafe { Retained::retain(value) }
                .map(Some)
                .ok_or(Error::Native);
        }
        Ok(None)
    })
}
#[derive(Default)]
struct Native {
    // Array/device getters and the session all retire on this same query owner.
    devices: Option<Retained<NSArray<AVCaptureDevice>>>,
    session: Option<Retained<AVCaptureDeviceDiscoverySession>>,
    _local: PhantomData<Rc<()>>,
}
impl Backend for Native {
    type Device = Retained<AVCaptureDevice>;
    type Text = Retained<NSString>;
    fn authorization(&mut self) -> Result<isize, Error> {
        Ok(unsafe { AVCaptureDevice::authorizationStatusForMediaType(AVMediaTypeVideo) })
    }
    fn discover(&mut self) -> Result<usize, Error> {
        let external = external_type()?;
        let types = NSArray::from_slice(&[
            unsafe { AVCaptureDeviceTypeBuiltInWideAngleCamera },
            &external,
        ]);
        self.session = unsafe {
            AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
                &types,
                AVMediaTypeVideo,
                0,
            )
        };
        self.devices = unsafe { self.session.as_ref().ok_or(Error::Native)?.devices() };
        Ok(self.devices.as_ref().ok_or(Error::Native)?.count())
    }
    fn device(&mut self, index: usize) -> Result<Self::Device, Error> {
        let devices = self.devices.as_ref().ok_or(Error::Native)?;
        if index >= devices.count() {
            return Err(Error::Native);
        }
        Ok(devices.objectAtIndex(index))
    }
    fn connected(&mut self, device: &Self::Device) -> Result<bool, Error> {
        Ok(unsafe { device.isConnected() }.as_bool())
    }
    fn suspended(&mut self, device: &Self::Device) -> Result<bool, Error> {
        Ok(unsafe { device.isSuspended() }.as_bool())
    }
    fn text(&mut self, device: &Self::Device, field: Field) -> Result<Self::Text, Error> {
        unsafe {
            match field {
                Field::Id => device.uniqueID(),
                Field::Name => device.localizedName(),
            }
        }
        .ok_or(Error::Text)
    }
    fn length(&mut self, text: &Self::Text) -> Result<usize, Error> {
        Ok(text.length())
    }
    fn characters(&mut self, text: &Self::Text, output: &mut [u16]) -> Result<(), Error> {
        if text.length() != output.len() {
            return Err(Error::Text);
        }
        // Nondeprecated, bounded UTF16 reads; no new Foundation feature or
        // UTF8/losing conversion of a private identifier is required.
        for (index, unit) in output.iter_mut().enumerate() {
            *unit = text.characterAtIndex(index);
        }
        Ok(())
    }
}
pub(in super::super) fn query(audio: Inventory, stop: &AtomicBool) -> Inventory {
    autoreleasepool(|_| append(audio, &mut Native::default(), stop))
}
