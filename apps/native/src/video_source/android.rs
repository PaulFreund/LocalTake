//! Worker-only Camera2 ownership/JNI boundary. Timed frames retain raw sensor
//! time and an explicitly bounded room-clock mapping. Public factories remain
//! gated until encoding and the complete media/stop path are accepted.
use super::super::{
    android_camera_clock::{self as camera_clock, Clock, Key, Reading, Stamp},
    android_camera_contract::{Registry, with_release},
    android_cameras,
};
use super::{CaptureStart, Control, Error, Result, Timeline, android_format};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JByteBuffer, JClass, JObject, JValue},
};
use slint::android::AndroidApp;
use std::{
    cell::Cell,
    marker::PhantomData,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
    sync::Mutex,
    thread::ThreadId,
    time::{Duration, Instant},
};
#[path = "android_jni.rs"]
mod bindings;

static SIGNALS: Mutex<Registry<Control>> = Mutex::new(Registry::new());
fn registry() -> std::sync::MutexGuard<'static, Registry<Control>> {
    SIGNALS.lock().unwrap_or_else(|error| error.into_inner())
}
extern "system" fn changed(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    wake: i64,
    activity: i64,
    capture: i64,
) {
    // No JNI, device work or unwind across this Java callback boundary. Never
    // hold the registry lock while notifying the existing source condition.
    let _ = catch_unwind(|| {
        let control = registry().changed(wake, activity, capture);
        if let Some(control) = control {
            control.wake();
        }
    });
}
struct Signal(i64);
impl Drop for Signal {
    fn drop(&mut self) {
        registry().retire(self.0);
    }
}
/// Names the CameraCapture stop reason for the room (shown as "<step>
/// fehlgeschlagen (0x…)"), instead of a bare code (Paul 02.12.).
fn camera_step(code: i32) -> &'static str {
    match code {
        1 => "Android-Kamera: Zugriff (Berechtigung oder Freigabe)",
        4 => "Android-Kamera: Format",
        5 => "Android-Kamera: Gerät (getrennt oder von anderer App belegt)",
        6 => "Android-Kamera: Aufnahmesitzung",
        7 => "Android-Kamera: App im Hintergrund",
        41 => "Android-Kamera: Sensorausrichtung unbekannt",
        42 => "Android-Kamera: Ausrichtung der Kamera (Mehrfachkamera)",
        43 => "Android-Kamera: Zeitbasis (keine REALTIME-Zeitstempel)",
        44 => "Android-Kamera: Bildgröße nicht angeboten",
        45 => "Android-Kamera: Bildrate nicht angeboten",
        46 => "Android-Kamera: Bildrate bei dieser Größe zu hoch",
        _ => "Android-Kamera",
    }
}
fn jni_error() -> Error {
    Error::Platform("Android-Kamera-JNI", -1)
}
fn java<T>(result: jni::errors::Result<T>) -> Result<T> {
    result.map_err(|_| jni_error())
}
fn clear_exception(env: &mut JNIEnv<'_>) -> Result<bool> {
    let pending = java(env.exception_check())?;
    if pending {
        java(env.exception_clear())?;
    }
    Ok(pending)
}

/// One bounded local frame per operation, including panic/error cleanup. Do
/// not return Java locals or borrowed direct memory from this boundary.
fn call<T>(vm: &JavaVM, f: impl FnOnce(&mut JNIEnv<'_>) -> Result<T>) -> Result<T> {
    // This owner stays on its one native worker. The VM detaches it on thread
    // exit; global references are deleted while that worker is still attached.
    let mut env = java(vm.attach_current_thread_permanently())?;
    if clear_exception(&mut env)? {
        return Err(jni_error());
    }
    let mut outcome = None;
    let frame = env.with_local_frame(32, |env| -> jni::errors::Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| f(env)));
        let pending = clear_exception(env);
        outcome = Some(match result {
            Ok(Ok(_)) if pending != Ok(false) => Ok(Err(jni_error())),
            result => result,
        });
        Ok(())
    });
    let pending = clear_exception(&mut env);
    match outcome {
        Some(Err(panic)) => resume_unwind(panic),
        Some(Ok(result)) => {
            java(frame)?;
            if pending != Ok(false) {
                return Err(jni_error());
            }
            result
        }
        None => {
            java(frame)?;
            Err(jni_error())
        }
    }
}
fn bool_call(env: &mut JNIEnv<'_>, object: &JObject<'_>, name: &str) -> Result<bool> {
    java(java(env.call_method(object, name, "()Z", &[]))?.z())
}

/// Ordinary finite join attempts may time out; the worker and its references
/// remain here for a late actual join. Only JNI failures use a retry backoff.
fn finish_on_worker(vm: &JavaVM, object: &JObject<'_>) {
    loop {
        match call(vm, |env| {
            java(java(env.call_method(object, "closeAndJoin", "(I)Z", &[JValue::Int(10_000)]))?.z())
        }) {
            Ok(true) => return,
            Ok(false) => {} // Java's closed latch/thread join provided the wait.
            Err(_) => std::thread::park_timeout(Duration::from_secs(1)),
        }
    }
}

/// This slice cannot escape the processing closure. Java retains its exact
/// slot until releasePacket; stop/close cannot overwrite an outstanding lease.
pub(crate) struct Frame<'a> {
    pub(crate) sequence: u64,
    pub(crate) sensor_nanos: u64,
    pub(crate) copy_nanos: u64,
    pub(crate) data_space: i32,
    pub(crate) data: &'a [u8],
}
pub(crate) struct TimedFrame<'a> {
    pub(crate) stamp: Stamp,
    pub(crate) copy_nanos: u64,
    pub(crate) data_space: i32,
    pub(crate) data: &'a [u8],
}
pub(crate) struct Capture {
    // Drop global reference and callback registration before AndroidApp. No
    // reference points at whichever newer Activity the UI may have installed.
    object: GlobalRef,
    // Global class refs/bindings drop on the owner worker before AndroidApp.
    bindings: Option<bindings::Bindings>,
    signal: Signal,
    control: Control,
    app: AndroidApp,
    vm: JavaVM,
    activity: i64,
    generation: i64,
    bytes: usize,
    sequence: u64,
    broken: Cell<bool>,
    joined: bool,
    worker: ThreadId,
    #[cfg(feature = "android-camera2-source-probe")]
    boundary: Rc<super::camera2_probe::timing::Boundary>,
    #[cfg(feature = "android-camera2-source-probe")]
    benchmark_requested: Cell<bool>,
    #[cfg(feature = "android-camera2-source-probe")]
    probe_stop_before_frame: Cell<bool>,
    #[cfg(feature = "android-camera2-source-probe")]
    benchmark: std::cell::RefCell<Option<super::camera2_probe::timing::BindingBench>>,
    _worker_only: PhantomData<Rc<()>>,
}
impl Capture {
    pub(crate) fn open(app: AndroidApp, control: &Control, encoded_id: &str) -> Result<Self> {
        if control.stopped() {
            return Err(Error::Unavailable);
        }
        let id = android_cameras::decode_id(encoded_id).map_err(|_| Error::Input)?;
        let settings = control.settings;
        let bytes = settings.frame_bytes().map_err(|_| Error::Input)?;
        if settings.rate_den != 1
            || !(1..=60).contains(&settings.rate_num)
            || !(16..=3840).contains(&settings.width)
            || !(16..=2160).contains(&settings.height)
            || settings.width % 2 != 0
            || settings.height % 2 != 0
        {
            return Err(Error::Input);
        }
        let vm = java(unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) })?;
        let activity = call(&vm, |env| {
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
            let class = java(env.get_object_class(&activity))?;
            java(env.register_native_methods(
                class,
                &[jni::NativeMethod {
                    name: "localTakeCameraChanged".into(),
                    sig: "(JJJ)V".into(),
                    fn_ptr: changed as *mut std::ffi::c_void,
                }],
            ))?;
            java(
                java(env.call_method(&activity, "localTakeCameraActivityGeneration", "()J", &[]))?
                    .j(),
            )
        })?;
        let signal = Signal(
            registry()
                .claim(activity, control.clone())
                .ok_or(Error::Unavailable)?,
        );
        let object = call(&vm, |env| {
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
            let id = java(env.new_string(&id))?;
            let object = java(
                java(env.call_method(
                    &activity,
                    "localTakeOpenCamera",
                    "(Ljava/lang/String;IIIJ)Lorg/localtake/studio/CameraCapture;",
                    &[
                        JValue::Object(&id),
                        JValue::Int(settings.width as i32),
                        JValue::Int(settings.height as i32),
                        JValue::Int(settings.rate_num as i32),
                        JValue::Long(signal.0),
                    ],
                ))?
                .l(),
            )?;
            if object.is_null() {
                return Err(Error::Unavailable);
            }
            // A live picture may skip a frame when the consumer is late (slow
            // device); originals keep the strict overrun stop (TASK-0261).
            if matches!(control.plan, super::Capture::Live(_)) {
                java(env.call_method(&object, "liveDropWhenFull", "()V", &[]))?;
            }
            match env.new_global_ref(&object) {
                Ok(global) => Ok(global),
                Err(_) => {
                    // Even allocation failure after a successful open must not
                    // orphan its Java owner. The borrowed local remains valid.
                    let _ = clear_exception(env);
                    finish_on_worker(&vm, &object);
                    Err(jni_error())
                }
            }
        })?;
        let mut owner = Self {
            object,
            bindings: None,
            signal,
            control: control.clone(),
            app,
            vm,
            activity,
            generation: 0,
            bytes,
            sequence: 0,
            broken: Cell::new(false),
            joined: false,
            worker: std::thread::current().id(),
            #[cfg(feature = "android-camera2-source-probe")]
            boundary: Rc::new(super::camera2_probe::timing::Boundary::new()),
            #[cfg(feature = "android-camera2-source-probe")]
            benchmark_requested: Cell::new(false),
            #[cfg(feature = "android-camera2-source-probe")]
            probe_stop_before_frame: Cell::new(false),
            #[cfg(feature = "android-camera2-source-probe")]
            benchmark: std::cell::RefCell::new(None),
            _worker_only: PhantomData,
        };
        let (actual_activity, generation) = owner.call(|env, object| {
            Ok((
                java(java(env.call_method(object, "activityGeneration", "()J", &[]))?.j())?,
                java(java(env.call_method(object, "generation", "()J", &[]))?.j())?,
            ))
        })?;
        if actual_activity != activity || !registry().bind(owner.signal.0, activity, generation) {
            return Err(Error::Input); // owner Drop retains everything through actual join
        }
        owner.generation = generation;
        let receiver = owner.object.clone();
        owner.bindings = Some(owner.call(|env, _| bindings::Bindings::new(env, receiver))?);
        Ok(owner)
    }
    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T>) -> Result<T> {
        if self.worker != std::thread::current().id() {
            return Err(Error::Thread);
        }
        call(&self.vm, |env| f(env, self.object.as_obj()))
    }
    fn bindings(&self) -> Result<&bindings::Bindings> {
        self.bindings.as_ref().ok_or(Error::Input)
    }
    pub(crate) fn tokens(&self) -> (i64, i64) {
        (self.activity, self.generation)
    }
    fn clock_key(&self) -> Key {
        Key {
            activity: self.activity,
            capture: self.generation,
            origin: self.control.plan.origin(),
            rate_num: self.control.settings.rate_num,
            rate_den: self.control.settings.rate_den,
        }
    }
    /// Called only after preparation and immediately before this explicit start.
    /// The OS-reported source must be REALTIME; no unknown-source fallback.
    pub(crate) fn clock(&self) -> Result<Clock> {
        self.error()?;
        let source = self.call(|env, object| {
            java(java(env.call_method(object, "timestampSource", "()I", &[]))?.i())
        })?;
        let reading = camera_clock::read_tight().map_err(|_| Error::Timestamp)?;
        // Live skips pictures under load on purpose (dropWhenFull); only the
        // original keeps the strict gap-free cadence.
        let live = matches!(self.control.plan, super::Capture::Live(_));
        Clock::new(self.clock_key(), source, reading)
            .map(|clock| if live { clock.with_skipped_pictures() } else { clock })
            .map_err(|failure| {
            #[cfg(any(
                feature = "android-video-source-probe",
                feature = "android-camera2-source-probe"
            ))]
            eprintln!(
                "camera source anchor rejected {failure:?}: boot_ns={} bracket_ns={}",
                reading.boot_ns,
                reading
                    .after
                    .saturating_duration_since(reading.before)
                    .as_nanos()
            );
            #[cfg(debug_assertions)]
            super::super::android_platform::audio_diagnostic(&format!(
                "camera clock anchor rejected {failure:?}"
            ));
            let _ = failure;
            Error::Timestamp
        })
    }
    pub(crate) fn error(&self) -> Result<()> {
        if self.broken.get() {
            return Err(jni_error());
        }
        let code = self.call(|env, _| self.bindings()?.error(env))?;
        if code == 0 {
            Ok(())
        } else {
            Err(Error::Platform(camera_step(code), code))
        }
    }
    pub(crate) fn prepare(&self, deadline: Instant) -> Result<bool> {
        Ok(self.prepare_device(deadline)? && self.control.prepared())
    }
    fn prepare_device(&self, deadline: Instant) -> Result<bool> {
        let control = &self.control;
        loop {
            let generation = control.generation();
            if control.stopped() {
                return Ok(false);
            }
            self.error()?;
            if self.call(|env, object| bool_call(env, object, "prepared"))? {
                return Ok(!control.stopped());
            }
            if !control.wait_event(generation, deadline)? {
                return Ok(false);
            }
        }
    }
    pub(crate) fn wait_start(&self) -> Result<Option<CaptureStart>> {
        let control = &self.control;
        loop {
            let generation = control.generation();
            if control.stopped() {
                return Ok(None);
            }
            self.error()?;
            if let Some(start) = control.take_capture() {
                return Ok(Some(start));
            }
            if !control.wait_change(generation) {
                return Ok(None);
            }
        }
    }
    pub(crate) fn start(&self) -> Result<()> {
        if self.control.stopped() {
            return Err(Error::Unavailable);
        }
        self.error()?;
        if self.call(|env, object| bool_call(env, object, "start"))? {
            // An already in-flight Java start can race source stop. Signal
            // cleanup on this worker and never accept a frame after that stop.
            if self.control.stopped() {
                self.call(|env, object| {
                    java(env.call_method(object, "stop", "()V", &[])).map(|_| ())
                })?;
                return Err(Error::Unavailable);
            }
            Ok(())
        } else {
            self.error()?;
            Err(Error::Input)
        }
    }
    pub(crate) fn frame<T>(
        &mut self,
        use_frame: impl for<'frame> FnOnce(Frame<'frame>) -> Result<T>,
    ) -> Result<Option<T>> {
        self.frame_field("timestampNanos", use_frame)
    }
    fn frame_field<T>(
        &mut self,
        timestamp_field: &str,
        use_frame: impl for<'frame> FnOnce(Frame<'frame>) -> Result<T>,
    ) -> Result<Option<T>> {
        #[cfg(feature = "android-camera2-source-probe")]
        self.boundary.reset();
        if self.joined {
            return Err(Error::Input);
        }
        if self.control.stopped() {
            return Ok(None);
        }
        self.error()?;
        let next = self.sequence.checked_add(1).ok_or(Error::Timestamp)?;
        let mut seen = false;
        let value = self.call(|env, _object| {
            #[cfg(feature = "android-camera2-source-probe")]
            self.boundary.mark(0);
            let packet = self.bindings()?.poll(env)?;
            #[cfg(feature = "android-camera2-source-probe")]
            self.boundary.mark(1);
            if packet.is_null() {
                return Ok(None);
            }
            seen = true;
            // Remain terminal if the consumer unwinds and its caller catches
            // the panic outside frame(). Successful release/processing clears it.
            self.broken.set(true);
            with_release(
                env,
                |env| {
                    let bindings = self.bindings()?;
                    bindings.packet(env, &packet)?;
                    let (sequence, timestamp, copy, data_space) =
                        bindings.metadata(env, &packet, timestamp_field)?;
                    #[cfg(feature = "android-camera2-source-probe")]
                    self.boundary.mark(2);
                    if sequence <= 0 || sequence as u64 != next || timestamp <= 0 || copy < 0 {
                        #[cfg(debug_assertions)]
                        super::super::android_platform::audio_diagnostic(&format!(
                            "camera packet rejected: sequence={sequence} expected={next} timestamp={timestamp} copy={copy}"
                        ));
                        return Err(Error::Timestamp);
                    }
                    let data = bindings.buffer(env, &packet)?;
                    #[cfg(feature = "android-camera2-source-probe")]
                    self.boundary.mark(3);
                    if !bindings.valid_buffer(env, &data, self.bytes)? {
                        return Err(Error::Input);
                    }
                    let address = java(env.get_direct_buffer_address(&data))?;
                    #[cfg(feature = "android-camera2-source-probe")]
                    self.boundary.mark(4);
                    if self.control.stopped() {
                        return Ok(None);
                    }
                    #[cfg(feature = "android-camera2-source-probe")]
                    if self.probe_stop_before_frame.replace(false) {
                        java(env.call_method(self.object.as_obj(), "stop", "()V", &[]))?;
                        if bool_call(env, self.object.as_obj(), "running")? {
                            return Err(Error::Input);
                        }
                    }
                    #[cfg(feature = "android-camera2-source-probe")]
                    if self.benchmark_requested.replace(false) {
                        let (result, measurement) = bindings.probe_costs(env, &packet, self.bytes);
                        *self.benchmark.borrow_mut() = Some(measurement);
                        result?;
                    }
                    // SAFETY: exact capacity, nonnull direct address, read-only view,
                    // sole consumer lease and Java-owned storage retained until the
                    // release below. The HRTB closure cannot return this borrow.
                    let bytes = unsafe { std::slice::from_raw_parts(address, self.bytes) };
                    let result = use_frame(Frame {
                        sequence: sequence as u64,
                        sensor_nanos: timestamp as u64,
                        copy_nanos: copy as u64,
                        data_space,
                        data: bytes,
                    })
                    .map(Some);
                    #[cfg(feature = "android-camera2-source-probe")]
                    self.boundary.mark(5);
                    result
                },
                |env| {
                    // Only permitted exception operations precede this exact-owner
                    // release when metadata access or the consumer failed/panicked.
                    if clear_exception(env).is_err() {
                        self.broken.set(true);
                        return Err(jni_error());
                    }
                    let result = self.bindings()?.release(env, &packet);
                    #[cfg(feature = "android-camera2-source-probe")]
                    self.boundary.mark(6);
                    if result != Ok(true) {
                        self.broken.set(true);
                        return Err(jni_error());
                    }
                    Ok(())
                },
            )
        });
        #[cfg(feature = "android-camera2-source-probe")]
        self.boundary.mark(7);
        if seen {
            self.sequence = next;
        }
        if seen && value.is_ok() {
            self.broken.set(false);
        }
        if value.is_err() {
            self.broken.set(true);
        }
        value
    }
    /// A missing frame has a finite failure deadline. It waits on Camera2
    /// notifications or source stop, never on an idle polling interval.
    pub(crate) fn next_frame<T>(
        &mut self,
        deadline: Instant,
        use_frame: impl for<'frame> FnOnce(Frame<'frame>) -> Result<T>,
    ) -> Result<Option<T>> {
        let mut use_frame = Some(use_frame);
        loop {
            let generation = self.control.generation();
            if self.control.stopped() {
                return Ok(None);
            }
            if let Some(value) = self.frame(|frame| use_frame.take().unwrap()(frame))? {
                return Ok(Some(value));
            }
            if !self.control.wait_event(generation, deadline)? {
                return Ok(None);
            }
        }
    }
    pub(crate) fn next_timed_frame<T>(
        &mut self,
        clock: &mut Clock,
        deadline: Instant,
        use_frame: impl for<'frame> FnOnce(TimedFrame<'frame>) -> Result<T>,
    ) -> Result<Option<T>> {
        let key = self.clock_key();
        #[cfg(feature = "android-camera2-source-probe")]
        let boundary = self.boundary.clone();
        self.next_frame(deadline, |frame| {
            #[cfg(feature = "android-camera2-source-probe")]
            let clock_started = Instant::now();
            let reading = camera_clock::read_tight();
            #[cfg(feature = "android-camera2-source-probe")]
            boundary.span(8, clock_started);
            let reading = reading.map_err(|error| {
                clock.invalidate(error);
                Error::Timestamp
            })?;
            let sensor = i64::try_from(frame.sensor_nanos).map_err(|_| Error::Timestamp)?;
            #[cfg(feature = "android-camera2-source-probe")]
            let project_started = Instant::now();
            let stamp = clock
                .project(key, frame.sequence, sensor, reading)
                .map_err(|error| {
                    #[cfg(any(feature = "android-video-source-probe", feature = "android-camera2-source-probe"))]
                    eprintln!(
                        "camera source clock rejected {error:?}: sequence={} sensor_ns={sensor} boot_ns={} bracket_ns={}",
                        frame.sequence, reading.boot_ns, reading.after.duration_since(reading.before).as_nanos()
                    );
                    #[cfg(debug_assertions)]
                    super::super::android_platform::audio_diagnostic(&format!(
                        "camera clock rejected {error:?}: sequence={} sensor_ns={sensor} boot_ns={} bracket_ns={}",
                        frame.sequence, reading.boot_ns, reading.after.duration_since(reading.before).as_nanos()
                    ));
                    let _ = error;
                    Error::Timestamp
                });
            #[cfg(feature = "android-camera2-source-probe")]
            boundary.span(9, project_started);
            let stamp = stamp?;
            use_frame(TimedFrame {
                stamp,
                copy_nanos: frame.copy_nanos,
                data_space: frame.data_space,
                data: frame.data,
            })
        })
    }
    pub(crate) fn close_and_join(&mut self, timeout_ms: i32) -> Result<bool> {
        if !(1..=10_000).contains(&timeout_ms) {
            return Err(Error::Input);
        }
        if self.joined {
            return Ok(true);
        }
        let joined = self.call(|env, object| {
            java(
                java(env.call_method(object, "closeAndJoin", "(I)Z", &[JValue::Int(timeout_ms)]))?
                    .z(),
            )
        })?;
        self.joined = joined;
        Ok(joined)
    }
    fn convert_owned_jfif(&self, bytes: &mut [u8]) -> Result<()> {
        if bytes.len()
            != self
                .control
                .settings
                .frame_bytes()
                .map_err(|_| Error::Input)?
        {
            return Err(Error::Input);
        }
        let table = android_format::transfer()?;
        self.call(|env, _object| {
            // SAFETY: this exact mutable NV12 borrow and immutable native-word
            // table outlive the synchronous native call. Java only forwards
            // local views to the bounded C kernel; it retains no reference,
            // invokes no callback and never writes the read-only table.
            let owned =
                java(unsafe { env.new_direct_byte_buffer(bytes.as_mut_ptr(), bytes.len()) })?;
            let lookup = java(unsafe {
                env.new_direct_byte_buffer(table.as_ptr() as *mut u8, std::mem::size_of_val(table))
            })?;
            let bindings = self.bindings()?;
            let readonly = bindings.readonly(env, &lookup)?;
            let converted = bindings.convert(env, &owned, &readonly)?;
            if converted { Ok(()) } else { Err(Error::Input) }
        })
    }
    fn rotate_owned(&self, input: &[u8], output: &mut [u8]) -> Result<()> {
        if input.len() != self.bytes || output.len() != self.bytes {
            return Err(Error::Input);
        }
        self.call(|env, _object| {
            // SAFETY: exact owned disjoint slices outlive the synchronous call.
            // Java/C retain nothing. Input is read-only even at the Java view.
            let source = java(unsafe {
                env.new_direct_byte_buffer(input.as_ptr() as *mut u8, input.len())
            })?;
            let bindings = self.bindings()?;
            let readonly = bindings.readonly(env, &source)?;
            let destination =
                java(unsafe { env.new_direct_byte_buffer(output.as_mut_ptr(), output.len()) })?;
            let rotated = bindings.rotate(env, &readonly, &destination)?;
            if rotated { Ok(()) } else { Err(Error::Input) }
        })
    }
    #[cfg(feature = "android-camera-jni-probe")]
    pub(crate) fn probe_java_reading(&self) -> Result<Reading> {
        let before = Instant::now();
        let boot_ns = self.call(|env, object| {
            let class = java(env.get_object_class(object))?;
            java(java(env.call_static_method(class, "realtimeNanos", "()J", &[]))?.j())
        })?;
        Ok(Reading {
            before,
            boot_ns,
            after: Instant::now(),
        })
    }
    #[cfg(feature = "android-camera-jni-probe")]
    pub(crate) fn probe_future_frame(
        &mut self,
        clock: &mut Clock,
        observed: &mut Option<(u64, i64)>,
    ) -> Result<Option<()>> {
        let key = self.clock_key();
        self.next_frame(Instant::now() + Duration::from_secs(10), |frame| {
            let reading = camera_clock::read().map_err(|error| {
                clock.invalidate(error);
                Error::Timestamp
            })?;
            let synthetic = reading
                .boot_ns
                .checked_add(50_000_000)
                .ok_or(Error::Timestamp)?;
            *observed = Some((frame.sensor_nanos, synthetic));
            clock
                .project(key, frame.sequence, synthetic, reading)
                .map_err(|_| Error::Timestamp)?;
            Err(Error::Input) // the explicit future fault must never be admitted
        })
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_boundary(&self) -> [u64; 10] {
        self.boundary.snapshot()
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_request_benchmark(&self) {
        self.benchmark_requested.set(true);
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_stop_before_next_frame(&self) {
        self.probe_stop_before_frame.set(true);
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_color_settings(&self, data_space: i32) -> Result<super::Settings> {
        let (angle, coordinates, fixed, width, height, srgb) = self.call(|env, object| {
            Ok((
                java(java(env.call_method(object, "sensorOrientation", "()I", &[]))?.i())?,
                bool_call(env, object, "untransformed")?,
                bool_call(env, object, "fixedOrientation")?,
                java(java(env.call_method(object, "rawWidth", "()I", &[]))?.i())?,
                java(java(env.call_method(object, "rawHeight", "()I", &[]))?.i())?,
                bool_call(env, object, "defaultSrgb")?,
            ))
        })?;
        android_format::orientation(
            self.control.settings,
            angle,
            width,
            height,
            coordinates,
            fixed,
        )?;
        if android_format::route(data_space, srgb)? != android_format::Route::CameraJfifSrgb {
            return Err(Error::Input);
        }
        android_format::prepare();
        Ok(super::Settings {
            width: width as u32,
            height: height as u32,
            ..self.control.settings
        })
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_color_ordinary(&self, bytes: &mut [u8]) -> Result<()> {
        self.convert_owned_jfif(bytes)
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_color_spans(
        &self,
        settings: super::Settings,
        bytes: &mut [u8],
    ) -> Result<[u64; 8]> {
        // The preserved division reference is byte-equivalent to the restored
        // production kernel; the shift candidate is explicit comparison only.
        self.probe_color_variant(settings, bytes, true)
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_color_variant(
        &self,
        settings: super::Settings,
        bytes: &mut [u8],
        reference: bool,
    ) -> Result<[u64; 8]> {
        let report = self.probe_color_report(settings, bytes, reference)?;
        super::camera2_probe::color_checks::spans(report).ok_or(Error::Input)
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_color_report(
        &self,
        settings: super::Settings,
        bytes: &mut [u8],
        reference: bool,
    ) -> Result<[i64; 18]> {
        if bytes.len() != self.bytes
            || settings.frame_bytes().map_err(|_| Error::Input)? != self.bytes
        {
            return Err(Error::Input);
        }
        let table = android_format::transfer()?;
        self.call(|env, _| {
            // SAFETY: owned mutable bytes and immutable native-word LUT remain
            // alive for this synchronous call; the fixture retains no buffers.
            let owned =
                java(unsafe { env.new_direct_byte_buffer(bytes.as_mut_ptr(), bytes.len()) })?;
            let lookup = java(unsafe {
                env.new_direct_byte_buffer(table.as_ptr() as *mut u8, std::mem::size_of_val(table))
            })?;
            let readonly = self.bindings()?.readonly(env, &lookup)?;
            let activity = unsafe { JObject::from_raw(self.app.activity_as_ptr().cast()) };
            let values = java(
                java(env.call_method(
                    &activity,
                    "localTakeCamera2ColorProbe",
                    "(IILjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;Z)[J",
                    &[
                        JValue::Int(settings.width as i32),
                        JValue::Int(settings.height as i32),
                        JValue::Object(&owned),
                        JValue::Object(&readonly),
                        JValue::Bool(u8::from(reference)),
                    ],
                ))?
                .l(),
            )?;
            if values.is_null() {
                return Err(Error::Input);
            }
            let values = jni::objects::JLongArray::from(values);
            if java(env.get_array_length(&values))? != 18 {
                return Err(Error::Input);
            }
            let mut result = [0i64; 18];
            java(env.get_long_array_region(&values, 0, &mut result))?;
            Ok(result)
        })
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_normalize_owned(
        &self,
        data_space: i32,
        mut bytes: Vec<u8>,
    ) -> Result<Vec<u8>> {
        let (angle, coordinates, fixed, raw_width, raw_height, default_srgb) =
            self.call(|env, object| {
                Ok((
                    java(java(env.call_method(object, "sensorOrientation", "()I", &[]))?.i())?,
                    bool_call(env, object, "untransformed")?,
                    bool_call(env, object, "fixedOrientation")?,
                    java(java(env.call_method(object, "rawWidth", "()I", &[]))?.i())?,
                    java(java(env.call_method(object, "rawHeight", "()I", &[]))?.i())?,
                    bool_call(env, object, "defaultSrgb")?,
                ))
            })?;
        let orientation = android_format::orientation(
            self.control.settings,
            angle,
            raw_width,
            raw_height,
            coordinates,
            fixed,
        )?;
        let route = android_format::route(data_space, default_srgb)?;
        android_format::prepare();
        if route == android_format::Route::CameraJfifSrgb {
            self.convert_owned_jfif(&mut bytes)?;
        }
        if orientation.angle != 0 {
            let mut output = vec![0; orientation.bytes];
            self.rotate_owned(&bytes, &mut output)?;
            bytes = output;
        }
        Ok(bytes)
    }
    #[cfg(feature = "android-camera2-source-probe")]
    pub(crate) fn probe_take_benchmark(
        &self,
    ) -> Option<super::camera2_probe::timing::BindingBench> {
        self.benchmark.borrow_mut().take()
    }
    #[cfg(any(
        feature = "android-camera-jni-probe",
        feature = "android-camera2-source-probe"
    ))]
    pub(crate) fn probe_bad_field(&mut self) -> Result<Option<()>> {
        let result = self.frame_field("deliberatelyMissingProbeField", |_| Ok(()));
        // An unrelated JNI failure before pollFrame returned a packet must not
        // count as the intended exception-during-lease case. frame_field
        // advances this counter only after acquiring/releasing that packet.
        if matches!(result, Err(Error::Platform("Android-Kamera-JNI", -1))) && self.sequence != 1 {
            return Err(Error::Input);
        }
        result
    }
    #[cfg(any(
        feature = "android-camera-jni-probe",
        feature = "android-camera2-source-probe"
    ))]
    pub(crate) fn probe_released_and_exception_clear(&self, sequence: i64) -> Result<bool> {
        self.call(|env, object| {
            let pending = java(env.exception_check())?;
            let released_again = java(
                java(env.call_method(object, "releaseFrame", "(J)Z", &[JValue::Long(sequence)]))?
                    .z(),
            )?;
            Ok(!pending && !released_again)
        })
    }
    #[cfg(feature = "android-camera-jni-probe")]
    pub(crate) fn probe_closed(&self) -> Result<(bool, bool, bool)> {
        self.call(|env, object| {
            Ok((
                bool_call(env, object, "deviceClosedCallback")?,
                bool_call(env, object, "readerClosed")?,
                bool_call(env, object, "joined")?,
            ))
        })
    }
}
#[cfg(feature = "android-camera-jni-probe")]
pub(crate) fn probe_slot_available(control: &Control, activity: i64) -> bool {
    let mut slot = registry();
    let Some(wake) = slot.claim(activity, control.clone()) else {
        return false;
    };
    slot.retire(wake)
}
impl Drop for Capture {
    fn drop(&mut self) {
        if !self.joined {
            finish_on_worker(&self.vm, self.object.as_obj());
            self.joined = true;
        }
        // Fields then release in declaration order, still attached to this VM.
        // Neither a timeout nor an Activity replacement retires the callback slot.
        let _ = &self.app;
    }
}

/// Concrete Camera2 source route. A leased camera buffer is copied and released
/// before observer conversion, optional live encoding or original admission.
pub(super) fn run(app: AndroidApp, id: &str, control: Control) -> Result<()> {
    run_scoped(app, id, control, None)
}

/// Normal UI routes carry their exact selected inventory/room authority.
/// Legacy opt-in probes retain their original unscoped entry and clock rules.
pub(crate) fn run_scoped(
    app: AndroidApp,
    id: &str,
    control: Control,
    admission: Option<super::super::android_camera::Admission>,
) -> Result<()> {
    let guard = || {
        admission
            .as_ref()
            .map_or(Ok(()), super::super::android_camera::Admission::check)
    };
    let _watch = admission.as_ref().map(|a| a.watch_source(&control));
    #[cfg(feature = "android-camera2-source-probe")]
    let mut trace = super::camera2_probe::timing::Trace::new();
    #[cfg(feature = "android-camera2-source-probe")]
    let trace_app = app.clone();
    let outcome = (|| {
        guard()?;
        if control.stopped() {
            return Ok(());
        }
        let mut capture = Capture::open(app, &control, id)?;
        #[cfg(feature = "android-camera2-source-probe")]
        trace.opened();
        let result = (|| {
            let prepared = capture.prepare_device(Instant::now() + Duration::from_secs(10))?;
            guard()?;
            if !prepared {
                return Ok(());
            }
            #[cfg(feature = "android-camera2-source-probe")]
            trace.prepared();
            #[cfg(feature = "android-camera2-source-probe")]
            trace.format_started();
            let (angle, coordinates, fixed, raw_width, raw_height, default_srgb) =
                capture.call(|env, object| {
                    Ok((
                        java(java(env.call_method(object, "sensorOrientation", "()I", &[]))?.i())?,
                        bool_call(env, object, "untransformed")?,
                        bool_call(env, object, "fixedOrientation")?,
                        java(java(env.call_method(object, "rawWidth", "()I", &[]))?.i())?,
                        java(java(env.call_method(object, "rawHeight", "()I", &[]))?.i())?,
                        bool_call(env, object, "defaultSrgb")?,
                    ))
                })?;
            super::super::android_platform::audio_diagnostic(&format!(
                "camera format angle {angle} raw {raw_width}x{raw_height} untransformed {coordinates} fixed {fixed} srgb {default_srgb}"
            ));
            let orientation = android_format::orientation(
                control.settings,
                angle,
                raw_width,
                raw_height,
                coordinates,
                fixed,
            )?;
            // One reusable owned scratch frame for nonzero rotation, allocated
            // before Prepared. No additional queue or full-size RGB allocation.
            let mut rotated = if orientation.angle == 0 {
                Vec::new()
            } else {
                vec![0; orientation.bytes]
            };
            android_format::prepare();
            #[cfg(feature = "android-camera2-source-probe")]
            trace.format_prepared();
            guard()?;
            if !control.prepared() {
                return Ok(());
            }
            let start = capture.wait_start()?;
            guard()?;
            let Some(start) = start else {
                return Ok(());
            };
            let mut timeline = match start {
                CaptureStart::Recording(start) => Timeline::new(&start, control.settings)?,
                CaptureStart::Live(start) => Timeline::live(start, control.settings)?,
            };
            let mut clock = capture.clock()?;
            guard()?;
            if control.stopped() {
                return Ok(());
            }
            if let Err(error) = capture.start() {
                if error == Error::Unavailable && control.stopped() {
                    return Ok(());
                }
                return Err(error);
            }
            while !control.stopped() {
                guard()?;
                // Snapshot outside both the original lease and iteration timer.
                #[cfg(feature = "android-camera2-source-probe")]
                let admission_before = (
                    camera_clock::admission::State::capture(&clock),
                    capture.clock_key(),
                );
                #[cfg(feature = "android-camera2-source-probe")]
                trace.begin();
                let frame_result = capture.next_timed_frame(
                    &mut clock,
                    Instant::now() + Duration::from_secs(2),
                    |frame| {
                        let route = android_format::route(frame.data_space, default_srgb)?;
                        #[cfg(feature = "android-camera2-source-probe")]
                        trace.copy_started();
                        let bytes = frame.data.to_vec();
                        #[cfg(feature = "android-camera2-source-probe")]
                        trace.copied(
                            frame.stamp.at_us,
                            frame.copy_nanos,
                            frame.data_space,
                            match route {
                                android_format::Route::Direct => 0,
                                android_format::Route::CameraJfifSrgb => 1,
                            },
                        );
                        Ok((frame.stamp.at_us, route, bytes))
                    },
                );
                #[cfg(feature = "android-camera2-source-probe")]
                trace.boundary(capture.boundary.snapshot());
                // next_timed_frame has returned and released its original lease.
                #[cfg(feature = "android-camera2-source-probe")]
                trace.clock_failure(admission_before.0, &clock, admission_before.1);
                let frame = frame_result?;
                guard()?;
                let Some((at_us, route, mut bytes)) = frame else {
                    break;
                };
                #[cfg(feature = "android-camera2-source-probe")]
                trace.received(capture.sequence);
                #[cfg(feature = "android-video-source-probe")]
                let conversion_start = Instant::now();
                match route {
                    android_format::Route::Direct => {}
                    android_format::Route::CameraJfifSrgb => {
                        capture.convert_owned_jfif(&mut bytes)?
                    }
                }
                #[cfg(feature = "android-camera2-source-probe")]
                trace.colored();
                if orientation.angle != 0 {
                    capture.rotate_owned(&bytes, &mut rotated)?;
                    std::mem::swap(&mut bytes, &mut rotated);
                }
                guard()?;
                #[cfg(feature = "android-camera2-source-probe")]
                trace.rotated();
                #[cfg(feature = "android-video-source-probe")]
                eprintln!(
                    "synthetic source conversion {route:?}: elapsed_us={}",
                    conversion_start.elapsed().as_micros()
                );
                timeline.set_color(super::Color::Bt709Limited(super::Transfer::Bt709));
                timeline.push(&control, at_us, bytes)?;
                #[cfg(feature = "android-camera2-source-probe")]
                trace.delivered();
            }
            // Only an orderly source stop supplies the existing nominal final tail.
            // A failed clock/color/sequence never fabricates a final frame duration.
            guard()?;
            timeline.finish(&control)
        })();
        #[cfg(feature = "android-camera2-source-probe")]
        trace.end();
        #[cfg(feature = "android-camera2-source-probe")]
        let join_started = Instant::now();
        let joined = capture
            .close_and_join(10_000)
            .and_then(|done| if done { Ok(()) } else { Err(Error::Thread) });
        drop(capture); // Retain exact Activity and owner through every late actual join.
        #[cfg(feature = "android-camera2-source-probe")]
        trace.joined(join_started.elapsed());
        result.and(joined)
    })();
    #[cfg(feature = "android-camera2-source-probe")]
    if !trace.publish(&trace_app) {
        eprintln!("Camera2 fixture timing publication failed");
    }
    // Debug builds name a camera source's end cause (TASK-0261: it closed
    // after ~15 frames without any visible reason).
    if let Err(error) = &outcome {
        super::super::android_platform::audio_diagnostic(&format!(
            "camera source {}x{}@{} ended: {error:?}",
            control.settings.width, control.settings.height, control.settings.rate_num
        ));
    }
    outcome
}

/// Fixture-only inspection of the actual callback registry. Lookups use already
/// bound tuples; no lock spans JNI or condition notification. The Java method
/// invokes the registered native callback with four stale tuples, then a valid
/// current tuple, before any producer starts.
#[cfg(feature = "android-video-source-probe")]
pub(crate) fn probe_recreated_callbacks(app: &AndroidApp, keys: [i64; 6]) -> Result<[u64; 3]> {
    if keys.iter().any(|k| *k <= 0)
        || keys[0] == keys[3]
        || keys[1] == keys[4]
        || keys[2] == keys[5]
    {
        return Err(Error::Input);
    }
    let current = registry()
        .changed(keys[3], keys[4], keys[5])
        .ok_or(Error::Input)?;
    let before = current.generation();
    for valid in [false, true] {
        super::super::android_platform::call_on(app, |e, a| {
            e.call_method(
                a,
                "localTakeSourceProbeInject",
                "(Z)V",
                &[JValue::Bool(u8::from(valid))],
            )?;
            Ok(())
        })
        .ok_or(Error::Input)?;
        if current.generation() != before + u64::from(valid) {
            return Err(Error::Input);
        }
    }
    if registry().changed(keys[0], keys[1], keys[2]).is_some()
        || registry().changed(keys[3], keys[4], keys[5]).is_none()
    {
        return Err(Error::Input);
    }
    Ok([before, before, current.generation()])
}

#[cfg(feature = "android-video-source-probe")]
pub(crate) fn probe_recreated_slot_retired(keys: [i64; 3]) -> bool {
    registry().changed(keys[0], keys[1], keys[2]).is_none()
}
