//! Private iOS original binding. The shared Apple provenance format describes
//! the acquisition clock; the track metadata separately identifies iOS.
use super::*;
use crate::video_source::ios::orientation::Orientation;

#[cfg(test)]
pub(crate) fn metadata(prepared: &PreparedTake, spec: &Spec) -> (Recording, Track) {
    metadata_oriented(prepared, spec, Orientation::for_output(spec.settings))
}
pub(crate) fn metadata_oriented(
    prepared: &PreparedTake,
    spec: &Spec,
    orientation: Orientation,
) -> (Recording, Track) {
    let (recording, mut track) = super::camera_metadata(prepared, spec, "Ios");
    track.settings.insert(
        "nativeIosCameraOrientation".into(),
        orientation.marker().into(),
    );
    (recording, track)
}
impl Input {
    pub(crate) fn validate_ios_camera_binding(
        &self,
        plan: &PreparedTake,
        settings: Settings,
    ) -> Result<()> {
        self.validate_macos_camera_binding(plan, settings)?;
        if self.mailbox.ios_camera.is_none() {
            return Err(Error::Input);
        }
        Ok(())
    }
    pub(crate) fn validate_ios_camera_orientation(&self, orientation: Orientation) -> Result<()> {
        if self.mailbox.ios_camera == Some(orientation) {
            Ok(())
        } else {
            Err(Error::Input)
        }
    }
}
impl Worker {
    pub(crate) fn spawn_ios_camera_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_ios_camera_with(
            archive, prepared, spec, binding, false, codec::Factory::current()?,
        )
    }
    #[cfg(any(target_os = "ios", all(test, any(windows, target_os = "macos", target_os = "android"))))]
    pub(crate) fn spawn_pending_ios_camera_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        #[cfg(test)] codec: Option<codec::Synthetic>,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        #[cfg(test)]
        let factory = match codec {
            Some(codec) => codec::Factory::Synthetic(codec),
            None => codec::Factory::current()?,
        };
        #[cfg(not(test))]
        let factory = codec::Factory::current()?;
        Self::spawn_ios_camera_with(archive, prepared, spec, binding, true, factory)
    }
    #[cfg(test)]
    pub(crate) fn spawn_synthetic_ios_camera_track(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        codec: codec::Synthetic,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        Self::spawn_ios_camera_with(
            archive,
            prepared,
            spec,
            binding,
            false,
            codec::Factory::Synthetic(codec),
        )
    }
    fn spawn_ios_camera_with(
        archive: Arc<Archive>,
        prepared: PreparedTake,
        spec: Spec,
        binding: Binding,
        register_later: bool,
        factory: codec::Factory,
    ) -> Result<(Self, Input, watch::Receiver<Status>)> {
        // Full settings equality also prevents a Mac marker, stale orientation
        // declaration or arbitrary additional private metadata from borrowing
        // this route. Other platforms retain their existing metadata contract.
        let orientation = binding
            .track
            .settings
            .get("nativeIosCameraOrientation")
            .and_then(|v| v.as_str())
            .and_then(Orientation::from_marker)
            .ok_or(Error::Input)?;
        orientation
            .validate(spec.settings)
            .map_err(|_| Error::Input)?;
        if binding.track.settings != metadata_oriented(&prepared, &spec, orientation).1.settings {
            return Err(Error::Input);
        }
        Self::validate_binding(
            &prepared,
            &spec,
            &binding,
            localtake_native_core::originals::Kind::Video,
        )?;
        Self::spawn_inner_with(archive, prepared, spec, Some(binding), register_later, factory)
    }
}
