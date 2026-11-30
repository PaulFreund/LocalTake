//! One explicit camera-selection sample, on main. The coordinator and device
//! are released before returning; no KVO, poller, capture input or session.
use super::*;
use objc2::{AnyThread, runtime::AnyObject};

extern_class!(
    #[unsafe(super(NSObject))]
    struct AVCaptureDeviceRotationCoordinator;
);
impl AVCaptureDeviceRotationCoordinator {
    extern_methods!(
        #[unsafe(method(initWithDevice:previewLayer:))]
        #[unsafe(method_family=init)]
        unsafe fn initWithDevice_previewLayer(
            this: objc2::rc::Allocated<Self>,
            device: &AVCaptureDevice,
            layer: Option<&AnyObject>,
        ) -> Retained<Self>;
        #[unsafe(method(videoRotationAngleForHorizonLevelCapture))]
        #[unsafe(method_family=none)]
        unsafe fn videoRotationAngleForHorizonLevelCapture(&self) -> f64;
        #[unsafe(method(device))]
        #[unsafe(method_family=none)]
        unsafe fn device(&self) -> Option<Retained<AVCaptureDevice>>;
    );
}
pub(super) fn sample(
    backend: &Native,
    id: &str,
) -> Result<crate::video_source::ios::orientation::Orientation, String> {
    use crate::video_source::ios::orientation::Orientation;
    let failure =
        "Automatische Ausrichtung nicht eindeutig verfügbar. Kamera erneut oder manuell wählen.";
    if !ready()
        || !backend.snapshot().granted()
        || AnyClass::get(c"AVCaptureDeviceRotationCoordinator").is_none()
    {
        return Err(failure.into());
    }
    autoreleasepool(|_| unsafe {
        let device = AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)).ok_or(failure)?;
        let actual_id = device.uniqueID().ok_or(failure)?;
        if !usable(&device) || text(actual_id.as_ref()).as_deref() != Some(id) {
            return Err(failure.into());
        }
        let coordinator = AVCaptureDeviceRotationCoordinator::initWithDevice_previewLayer(
            AVCaptureDeviceRotationCoordinator::alloc(),
            &device,
            None,
        );
        let actual = coordinator.device().ok_or(failure)?;
        if !std::ptr::eq(&*actual, &*device) {
            return Err(failure.into());
        }
        let orientation =
            Orientation::from_angle(coordinator.videoRotationAngleForHorizonLevelCapture())
                .ok_or(failure)?;
        if !usable(&device) || !backend.snapshot().granted() {
            return Err(failure.into());
        }
        Ok(orientation)
    })
}
