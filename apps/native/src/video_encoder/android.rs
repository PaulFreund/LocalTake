//! Worker-owned MediaCodec/JNI encoder. No camera, storage, network or UI loop.
use super::super::android_camera_contract::with_release;
use super::{
    Config, Error, MAX_PACKET, Packet, Result, Settings, Time, Timeline,
    android_planes::{self, Plane},
};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JByteArray, JByteBuffer, JObject, JObjectArray, JString, JValue},
};
use slint::android::AndroidApp;
use std::{
    marker::PhantomData,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

fn java<T>(r: jni::errors::Result<T>) -> Result<T> {
    r.map_err(|_| Error::Platform("Android-Encoder-JNI", -1))
}

#[cfg(debug_assertions)]
fn diagnostic(message: std::fmt::Arguments<'_>) {
    let text =
        std::ffi::CString::new(message.to_string()).expect("numeric codec diagnostic has no NUL");
    // Both C strings remain alive until the synchronous NDK log call returns.
    unsafe {
        ndk_sys::__android_log_write(
            ndk_sys::android_LogPriority::ANDROID_LOG_DEBUG.0 as i32,
            c"LocalTakeEncoder".as_ptr(),
            text.as_ptr(),
        );
    }
}
thread_local! {
    /// Text of the last Java exception this worker thread cleared. Error is
    /// Copy and carries no text; the live owner reports on this same thread
    /// (Pixel 8, 03.12.: "Android-Encoder-JNI fehlgeschlagen" said nothing).
    static LAST_EXCEPTION: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}
/// Takes the text of the last Java exception cleared on this thread.
pub(crate) fn take_last_exception() -> Option<String> {
    LAST_EXCEPTION.with(|last| last.borrow_mut().take())
}
fn clear(env: &mut JNIEnv<'_>) -> Result<bool> {
    let pending = java(env.exception_check())?;
    if pending {
        let thrown = env.exception_occurred();
        java(env.exception_clear())?;
        // Describe it only after clearing; a failing description is dropped.
        // Local references are released explicitly: clear() also runs outside
        // a local frame on this permanently attached worker thread.
        let text = thrown.ok().filter(|t| !t.is_null()).and_then(|thrown| {
            let described = env
                .call_method(&thrown, "toString", "()Ljava/lang/String;", &[])
                .and_then(|v| v.l());
            let _ = env.delete_local_ref(thrown);
            let s = JString::from(described.ok()?);
            let text = env.get_string(&s).ok().map(String::from);
            let _ = env.delete_local_ref(s);
            text
        });
        let _ = env.exception_clear();
        if let Some(text) = text {
            let text: String = text.chars().filter(|c| !c.is_control()).take(160).collect();
            LAST_EXCEPTION.with(|last| *last.borrow_mut() = Some(text));
        }
    }
    Ok(pending)
}
fn call<T>(vm: &JavaVM, f: impl FnOnce(&mut JNIEnv<'_>) -> Result<T>) -> Result<T> {
    let mut env = java(vm.attach_current_thread_permanently())?;
    if clear(&mut env)? {
        return Err(Error::Platform("Android-Encoder-JNI", -1));
    }
    let mut outcome = None;
    let local = env.with_local_frame(64, |env| -> jni::errors::Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| f(env)));
        let pending = clear(env);
        outcome = Some(match result {
            Ok(Ok(_)) if pending != Ok(false) => {
                Ok(Err(Error::Platform("Android-Encoder-JNI", -1)))
            }
            r => r,
        });
        Ok(())
    });
    let pending = clear(&mut env);
    match outcome {
        Some(Err(panic)) => resume_unwind(panic),
        Some(Ok(result)) => {
            java(local)?;
            if pending != Ok(false) {
                return Err(Error::Platform("Android-Encoder-JNI", -1));
            }
            result
        }
        None => {
            java(local)?;
            Err(Error::State)
        }
    }
}
struct Codec {
    object: GlobalRef,
    app: AndroidApp,
    vm: JavaVM,
    worker: ThreadId,
    closed: bool,
    live: bool,
    screen: bool,
    #[cfg(feature = "android-video-source-probe")]
    probe_original: bool,
    _worker_only: PhantomData<Rc<()>>,
}
impl Codec {
    fn new(
        app: AndroidApp,
        settings: Settings,
        name: Option<&str>,
        live: bool,
        screen: bool,
    ) -> Result<Self> {
        settings.frame_bytes()?;
        if settings.rate_den != 1 {
            return Err(Error::Input);
        }
        #[cfg(feature = "android-video-source-probe")]
        let probe_original = !live
            && !screen
            && super::super::android_platform::call_on(&app, |env, activity| {
                env.call_method(activity, "localTakeOriginalOutputProbe", "()Z", &[])?
                    .z()
            })
            .unwrap_or(false);
        let vm = java(unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) })?;
        let object = call(&vm, |env| {
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
            let text = java(env.new_string(name.unwrap_or("")))?;
            let null = JObject::null();
            let object = java(
                java(env.call_method(
                    &activity,
                    if screen && live {
                        "localTakeOpenScreenLiveVideoEncoder"
                    } else if screen {
                        "localTakeOpenScreenVideoEncoder"
                    } else if live {
                        "localTakeOpenLiveVideoEncoder"
                    } else {
                        "localTakeOpenVideoEncoder"
                    },
                    "(IIIILjava/lang/String;)Lorg/localtake/studio/VideoEncoder;",
                    &[
                        JValue::Int(settings.width as i32),
                        JValue::Int(settings.height as i32),
                        JValue::Int(settings.rate_num as i32),
                        JValue::Int(settings.bitrate as i32),
                        JValue::Object(if name.is_some() { text.as_ref() } else { &null }),
                    ],
                ))?
                .l(),
            )?;
            if object.is_null() {
                // Java returns null only for exact capability rejection after
                // releasing any allocated codec. JNI exceptions stay Platform.
                return Err(Error::AndroidProfile {
                    width: settings.width,
                    height: settings.height,
                    fps: settings.rate_num,
                    bitrate: settings.bitrate,
                });
            }
            match env.new_global_ref(&object) {
                Ok(global) => Ok(global),
                Err(_) => {
                    let _ = clear(env);
                    // An allocation failure after open still owns this local codec.
                    loop {
                        let _ = env.call_method(&object, "close", "()V", &[]);
                        let _ = clear(env);
                        if env
                            .call_method(&object, "closed", "()Z", &[])
                            .and_then(|v| v.z())
                            .unwrap_or(false)
                        {
                            break;
                        }
                        let _ = clear(env);
                        thread::sleep(Duration::from_millis(100));
                    }
                    Err(Error::Platform("Android-Encoder-JNI", -1))
                }
            }
        })?;
        Ok(Self {
            object,
            app,
            vm,
            worker: thread::current().id(),
            closed: false,
            live,
            screen,
            #[cfg(feature = "android-video-source-probe")]
            probe_original,
            _worker_only: PhantomData,
        })
    }
    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T>) -> Result<T> {
        if self.worker != thread::current().id() {
            return Err(Error::State);
        }
        call(&self.vm, |env| f(env, self.object.as_obj()))
    }
    fn name(&self) -> Result<String> {
        self.call(|env, o| {
            let s = JString::from(java(
                java(env.call_method(o, "codecName", "()Ljava/lang/String;", &[]))?.l(),
            )?);
            let text = String::from(java(env.get_string(&s))?);
            if text.len() > 256 {
                return Err(Error::Limit);
            }
            Ok(text)
        })
    }
    fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        let result = self.call(|env, o| {
            java(env.call_method(o, "close", "()V", &[]))?;
            Ok(())
        });
        self.closed = self
            .call(|env, o| java(java(env.call_method(o, "closed", "()Z", &[]))?.z()))
            .unwrap_or(false);
        #[cfg(any(
            feature = "android-video-encoder-probe",
            feature = "android-video-source-probe"
        ))]
        if self.closed {
            // Fixture-only receipt on the actual codec owner and exact Activity.
            // Read thread-checked counters before releasing the Java object.
            self.call(|env, o| {
                let activity = unsafe { JObject::from_raw(self.app.activity_as_ptr().cast()) };
                java(env.call_method(
                    &activity,
                    "localTakeEncoderProbeClosed",
                    "(Lorg/localtake/studio/VideoEncoder;)V",
                    &[JValue::Object(o)],
                ))?;
                Ok(())
            })?;
        }
        result.and(if self.closed {
            Ok(())
        } else {
            Err(Error::State)
        })
    }
}
impl Drop for Codec {
    fn drop(&mut self) {
        // Keep the exact Java object/Activity on this worker until release is
        // confirmed. Backoff is only for failed cleanup, never idle polling.
        while !self.closed {
            let _ = self.close();
            if !self.closed {
                thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = &self.app;
    }
}
fn integer(env: &mut JNIEnv<'_>, o: &JObject<'_>, method: &str) -> Result<i32> {
    java(java(env.call_method(o, method, "()I", &[]))?.i())
}
fn fill(
    env: &mut JNIEnv<'_>,
    image: &JObject<'_>,
    settings: Settings,
    source: &[u8],
) -> Result<()> {
    let array = JObjectArray::from(java(
        java(env.call_method(image, "getPlanes", "()[Landroid/media/Image$Plane;", &[]))?.l(),
    )?);
    if java(env.get_array_length(&array))? != 3 {
        return Err(Error::Input);
    }
    let mut planes = Vec::with_capacity(3);
    for i in 0..3 {
        let plane = java(env.get_object_array_element(&array, i))?;
        let buffer = JByteBuffer::from(java(
            java(env.call_method(&plane, "getBuffer", "()Ljava/nio/ByteBuffer;", &[]))?.l(),
        )?);
        if java(java(env.call_method(&buffer, "isReadOnly", "()Z", &[]))?.z())? {
            return Err(Error::Input);
        }
        let capacity = java(env.get_direct_buffer_capacity(&buffer))?;
        let address = java(env.get_direct_buffer_address(&buffer))?;
        let position =
            usize::try_from(integer(env, &buffer, "position")?).map_err(|_| Error::Input)?;
        let limit = usize::try_from(integer(env, &buffer, "limit")?).map_err(|_| Error::Input)?;
        if address.is_null() || position > limit || limit > capacity {
            return Err(Error::Input);
        }
        let row =
            usize::try_from(integer(env, &plane, "getRowStride")?).map_err(|_| Error::Input)?;
        let pixel =
            usize::try_from(integer(env, &plane, "getPixelStride")?).map_err(|_| Error::Input)?;
        let pointer = (address as usize)
            .checked_add(position)
            .ok_or(Error::Input)?;
        planes.push((
            buffer,
            Plane {
                address: pointer,
                length: limit - position,
                row,
                pixel,
            },
        ));
    }
    let layouts = [planes[0].1, planes[1].1, planes[2].1];
    android_planes::validate(settings, source, layouts)?;
    for (i, (_, layout)) in planes.iter().enumerate() {
        // Java Image owns direct storage until queue/close. Validation checked
        // all bounds/source aliases and U/V overlap. Only one mutable slice is
        // alive at a time, so interleaved chroma never aliases mutable refs.
        let destination =
            unsafe { std::slice::from_raw_parts_mut(layout.address as *mut u8, layout.length) };
        android_planes::copy(settings, source, i, *layout, destination);
    }
    Ok(())
}
enum Event {
    None,
    Config(Vec<u8>),
    Frame {
        timestamp: i64,
        flags: i32,
        bytes: Vec<u8>,
    },
}
pub(crate) struct Encoder {
    codec: Option<Codec>,
    settings: Settings,
    config: Option<Config>,
    timeline: Timeline,
    failed: bool,
    primed: bool,
    drained: bool,
    eos: bool,
    screen: bool,
    #[cfg(debug_assertions)]
    input_measurements: u8,
    #[cfg(feature = "android-video-encoder-probe")]
    bad_output_field: bool,
}
impl Encoder {
    pub(crate) fn new(app: AndroidApp, settings: Settings) -> Result<Self> {
        Self::open(app, settings, false, false)
    }
    pub(crate) fn new_live(app: AndroidApp, settings: Settings) -> Result<Self> {
        Self::open(app, settings, true, false)
    }
    pub(crate) fn new_screen_sdr(app: AndroidApp, settings: Settings) -> Result<Self> {
        Self::open(app, settings, false, true)
    }
    pub(crate) fn new_screen_live_sdr(app: AndroidApp, settings: Settings) -> Result<Self> {
        Self::open(app, settings, true, true)
    }
    fn open(app: AndroidApp, settings: Settings, live: bool, screen: bool) -> Result<Self> {
        Ok(Self {
            codec: Some(Codec::new(app, settings, None, live, screen)?),
            settings,
            config: None,
            timeline: Timeline::default(),
            failed: false,
            primed: false,
            drained: false,
            eos: false,
            screen,
            #[cfg(debug_assertions)]
            input_measurements: 0,
            #[cfg(feature = "android-video-encoder-probe")]
            bad_output_field: false,
        })
    }
    pub(crate) fn description(&self) -> Result<&[u8]> {
        if !self.primed || self.failed {
            return Err(Error::State);
        }
        Ok(self.config.as_ref().ok_or(Error::State)?.description())
    }
    pub(crate) fn codec_name(&self) -> Result<String> {
        self.codec.as_ref().ok_or(Error::State)?.name()
    }
    #[track_caller]
    fn guarded<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        #[cfg(debug_assertions)]
        let caller = std::panic::Location::caller();
        let result = catch_unwind(AssertUnwindSafe(|| f(self)));
        match result {
            Ok(r) => {
                #[cfg(debug_assertions)]
                if !self.failed
                    && let Err(error) = &r
                {
                    diagnostic(format_args!(
                        "failed caller_line={} screen={} size={}x{} error={error:?}",
                        caller.line(),
                        self.screen,
                        self.settings.width,
                        self.settings.height
                    ));
                }
                self.failed |= r.is_err();
                r
            }
            Err(p) => {
                self.failed = true;
                resume_unwind(p)
            }
        }
    }
    pub(crate) fn prime(&mut self) -> Result<()> {
        if self.failed || self.primed || self.drained {
            return Err(Error::State);
        }
        self.guarded(|this| {
            let mut bytes = vec![128; this.settings.frame_bytes()?];
            bytes[..this.settings.width as usize * this.settings.height as usize].fill(16);
            let mut count = 0;
            let mut discard = |_: Packet| {
                count += 1;
                Ok(())
            };
            this.input(
                &bytes,
                Time {
                    timestamp_us: 0,
                    duration_us: (1_000_000u64 / u64::from(this.settings.rate_num)) as u32,
                },
                &mut discard,
            )?;
            this.finish_inner(&mut discard)?;
            if count != 1 || this.config.is_none() {
                return Err(Error::Timing);
            }
            let mut old = this.codec.take().ok_or(Error::State)?;
            let name = old.name()?;
            let app = old.app.clone();
            let live = old.live;
            let screen = old.screen;
            old.close()?;
            drop(old);
            // MediaCodec encoder flush is undefined. A new exact component
            // starts a clean timeline; its CSD must match this warm-up config.
            this.codec = Some(Codec::new(app, this.settings, Some(&name), live, screen)?);
            this.timeline = Timeline::default();
            this.eos = false;
            this.primed = true;
            Ok(())
        })
    }
    pub(crate) fn push(
        &mut self,
        bytes: &[u8],
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if self.failed || !self.primed || self.drained {
            return Err(Error::State);
        }
        self.guarded(|this| this.input(bytes, time, sink))
    }
    /// Direct completion-timeline pictures only. Presentation holds and take
    /// epoch rebasing require a separate, explicit writer contract.
    pub(crate) fn push_screen_frame(
        &mut self,
        frame: &super::super::android_screen_frame::stream::Picture<'_>,
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if !self.screen
            || frame.settings() != self.settings
            || frame.color()
                != super::super::video_source::Color::Bt709Limited(
                    super::super::video_source::Transfer::Bt709,
                )
            || frame.chroma_location()
                != super::super::android_screen_frame::stream::ChromaLocation::Center
            || time.timestamp_us != frame.timing().at_us()
        {
            self.failed = true;
            return Err(Error::Input);
        }
        self.push(frame.bytes(), time, sink)
    }
    pub(crate) fn push_screen_original(
        &mut self,
        image: &super::super::android_screen_frame::stream::original::OriginalCopy,
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        if !self.screen
            || image.settings() != self.settings
            || image.color()
                != super::super::video_source::Color::Bt709Limited(
                    super::super::video_source::Transfer::Bt709,
                )
            || image.chroma_location()
                != super::super::android_screen_frame::stream::ChromaLocation::Center
            || time.timestamp_us < image.info().timing().at_us()
        {
            self.failed = true;
            return Err(Error::Input);
        }
        self.push(image.bytes(), time, sink)
    }
    pub(crate) fn request_keyframe(&mut self) -> Result<()> {
        if !self.screen || self.failed || !self.primed || self.drained {
            return Err(Error::State);
        }
        self.guarded(|this| this.set_keyframe(true))
    }
    pub(crate) fn request_live_keyframe(&self) {
        if self.set_keyframe(false).is_err() {
            let _ = take_last_exception();
        }
    }
    fn set_keyframe(&self, required: bool) -> Result<()> {
        if self.failed || !self.primed || self.drained {
            return Err(Error::State);
        }
        self.codec.as_ref().ok_or(Error::State)?.call(|env, o| {
            java(env.call_method(
                o,
                "requestKeyFrame",
                "(Z)V",
                &[JValue::Bool(u8::from(required))],
            ))?;
            Ok(())
        })
    }
    fn input(
        &mut self,
        bytes: &[u8],
        time: Time,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        #[cfg(debug_assertions)]
        let input_at = (self.input_measurements < 3).then(Instant::now);
        if bytes.len() != self.settings.frame_bytes()? {
            return Err(Error::Input);
        }
        self.output(0, sink)?;
        self.timeline.check(time)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let settings = self.settings;
            let accepted = self.codec.as_ref().ok_or(Error::State)?.call(|env, o| {
                let image = java(
                    java(env.call_method(
                        o,
                        "acquireInput",
                        "(J)Landroid/media/Image;",
                        &[JValue::Long(10_000)],
                    ))?
                    .l(),
                )?;
                if image.is_null() {
                    return Ok(false);
                }
                fill(env, &image, settings, bytes)?;
                java(env.call_method(
                    o,
                    "queue",
                    "(Landroid/media/Image;J)V",
                    &[
                        JValue::Object(&image),
                        JValue::Long(time.timestamp_us as i64),
                    ],
                ))?;
                Ok(true)
            })?;
            if accepted {
                self.timeline.accepted(time)?;
                break;
            }
            self.output(0, sink)?;
            if Instant::now() >= deadline {
                return Err(Error::Limit);
            }
        }
        self.output(0, sink)?;
        #[cfg(debug_assertions)]
        if let Some(at) = input_at {
            self.input_measurements += 1;
            diagnostic(format_args!(
                "input-cost sample={} screen={} size={}x{} total_us={}",
                self.input_measurements,
                self.screen,
                self.settings.width,
                self.settings.height,
                at.elapsed().as_micros()
            ));
        }
        Ok(())
    }
    fn output(
        &mut self,
        timeout: i64,
        sink: &mut impl FnMut(Packet) -> Result<()>,
    ) -> Result<usize> {
        let mut produced = 0;
        if self.eos {
            return Ok(0);
        }
        #[cfg(feature = "android-video-encoder-probe")]
        let bad_output_field = self.bad_output_field;
        #[cfg(feature = "android-video-source-probe")]
        let probe_activity = {
            let codec = self.codec.as_ref().ok_or(Error::State)?;
            (codec.live || codec.probe_original).then(|| codec.app.clone())
        };
        for i in 0..32 {
            let event = self.codec.as_ref().ok_or(Error::State)?.call(|env, o| {
                let output = java(
                    java(env.call_method(
                        o,
                        "pollOutput",
                        "(J)Lorg/localtake/studio/VideoEncoder$Output;",
                        &[JValue::Long(if i == 0 { timeout } else { 0 })],
                    ))?
                    .l(),
                )?;
                if output.is_null() {
                    return Ok(None);
                }
                with_release(
                    env,
                    |env| {
                        let kind = java(java(env.get_field(&output, "kind", "I"))?.i())?;
                        if kind == 0 {
                            return Ok(Some(Event::None));
                        }
                        if kind == 1 {
                            let array = JByteArray::from(java(
                                java(env.get_field(&output, "configuration", "[B"))?.l(),
                            )?);
                            if java(env.get_array_length(&array))? > 65536 {
                                return Err(Error::Limit);
                            }
                            return Ok(Some(Event::Config(java(env.convert_byte_array(&array))?)));
                        }
                        if kind != 2 {
                            return Err(Error::State);
                        }
                        #[cfg(feature = "android-video-source-probe")]
                        if let Some(app) = &probe_activity {
                            // Test endpoint may fail while this exact output is
                            // leased. The unchanged with_release path must clear
                            // its JNI exception and release before codec close.
                            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
                            java(env.call_method(
                                &activity,
                                "localTakeEncoderProbeOutput",
                                "(Lorg/localtake/studio/VideoEncoder;Lorg/localtake/studio/VideoEncoder$Output;)V",
                                &[JValue::Object(o), JValue::Object(&output)],
                            ))?;
                        }
                        #[cfg(feature = "android-video-encoder-probe")]
                        if bad_output_field {
                            java(env.get_field(
                                &output,
                                "deliberatelyMissingEncoderProbeField",
                                "I",
                            ))?;
                        }
                        let timestamp = java(java(env.get_field(&output, "ptsUs", "J"))?.j())?;
                        let flags = java(java(env.get_field(&output, "flags", "I"))?.i())?;
                        let size =
                            usize::try_from(java(java(env.get_field(&output, "size", "I"))?.i())?)
                                .map_err(|_| Error::Limit)?;
                        if size > MAX_PACKET || flags & !7 != 0 {
                            return Err(Error::Limit);
                        }
                        let bytes = if size == 0 {
                            Vec::new()
                        } else {
                            let buffer = JByteBuffer::from(java(
                                java(env.get_field(&output, "data", "Ljava/nio/ByteBuffer;"))?.l(),
                            )?);
                            if java(env.get_direct_buffer_capacity(&buffer))? != size {
                                return Err(Error::Limit);
                            }
                            let pointer = java(env.get_direct_buffer_address(&buffer))?;
                            if pointer.is_null() {
                                return Err(Error::Input);
                            }
                            unsafe { std::slice::from_raw_parts(pointer, size) }.to_vec()
                        };
                        Ok(Some(Event::Frame {
                            timestamp,
                            flags,
                            bytes,
                        }))
                    },
                    |env| {
                        clear(env)?;
                        java(env.call_method(
                            o,
                            "release",
                            "(Lorg/localtake/studio/VideoEncoder$Output;)V",
                            &[JValue::Object(&output)],
                        ))?;
                        #[cfg(feature = "android-video-source-probe")]
                        if let Some(app) = &probe_activity {
                            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
                            java(env.call_method(
                                &activity,
                                "localTakeEncoderProbeReleased",
                                "(Lorg/localtake/studio/VideoEncoder;)V",
                                &[JValue::Object(o)],
                            ))?;
                        }
                        Ok(())
                    },
                )
            })?;
            match event {
                None => return Ok(produced),
                Some(Event::None) => {}
                Some(Event::Config(bytes)) => self.configuration(&bytes)?,
                Some(Event::Frame {
                    timestamp,
                    flags,
                    bytes,
                }) => {
                    if flags & 2 != 0 {
                        if flags & 5 != 0 || bytes.is_empty() {
                            return Err(Error::Bitstream);
                        }
                        self.configuration(&bytes)?;
                    } else if !bytes.is_empty() {
                        let (bytes, key) = self
                            .config
                            .as_ref()
                            .ok_or(Error::Bitstream)?
                            .packet(&bytes)?;
                        if key != (flags & 1 != 0) {
                            return Err(Error::Bitstream);
                        }
                        let time = self.timeline.output_us(timestamp, key)?;
                        sink(Packet {
                            timestamp_us: time.timestamp_us,
                            duration_us: time.duration_us,
                            key,
                            bytes,
                        })?;
                        produced += 1;
                    } else if flags & 4 == 0 {
                        return Err(Error::Bitstream);
                    }
                    if flags & 4 != 0 {
                        self.eos = true;
                        return Ok(produced);
                    }
                }
            }
        }
        Err(Error::Limit)
    }
    fn configuration(&mut self, bytes: &[u8]) -> Result<()> {
        let mut config = Config::from_annex_b(bytes)?;
        #[cfg(debug_assertions)]
        if self.config.is_none() {
            // Only the parser's SPS/PPS description, never an unchecked SDK
            // buffer or image pixels. First configuration, bounded prefix.
            let description = config.description();
            let prefix: String = description
                .iter()
                .take(128)
                .map(|v| format!("{v:02x}"))
                .collect();
            diagnostic(format_args!(
                "configuration screen={} size={}x{} bytes={} avcc_prefix={prefix}",
                self.screen,
                self.settings.width,
                self.settings.height,
                description.len()
            ));
        }
        if self.screen {
            config.signal_screen(self.settings)?;
        }
        if let Some(expected) = &self.config {
            if config.description() != expected.description() {
                return Err(Error::Bitstream);
            }
        } else {
            self.config = Some(config);
        }
        Ok(())
    }
    fn finish_inner(&mut self, sink: &mut impl FnMut(Packet) -> Result<()>) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            self.output(0, sink)?;
            if self.codec.as_ref().ok_or(Error::State)?.call(|env, o| {
                java(java(env.call_method(o, "queueEnd", "(J)Z", &[JValue::Long(10_000)]))?.z())
            })? {
                break;
            }
            if Instant::now() >= deadline {
                return Err(Error::Limit);
            }
        }
        while !self.eos {
            self.output(10_000, sink)?;
            if Instant::now() >= deadline {
                return Err(Error::Limit);
            }
        }
        if !self.timeline.empty() {
            return Err(Error::Timing);
        }
        Ok(())
    }
    pub(crate) fn finish(&mut self, sink: &mut impl FnMut(Packet) -> Result<()>) -> Result<()> {
        if self.failed || !self.primed || self.drained {
            return Err(Error::State);
        }
        self.guarded(|this| {
            this.finish_inner(sink)?;
            this.codec.as_mut().ok_or(Error::State)?.close()?;
            this.drained = true;
            Ok(())
        })
    }
    #[cfg(feature = "android-video-encoder-probe")]
    pub(crate) fn probe_bad_output_field(&mut self) {
        self.bad_output_field = true;
    }
    #[cfg(feature = "android-video-encoder-probe")]
    pub(crate) fn probe_close(&mut self) -> Result<()> {
        self.codec.as_mut().ok_or(Error::State)?.close()
    }
    #[cfg(feature = "android-video-encoder-probe")]
    pub(crate) fn probe_hardware(&self) -> Result<i32> {
        self.codec
            .as_ref()
            .ok_or(Error::State)?
            .call(|env, o| integer(env, o, "hardwareAccelerated"))
    }
    #[cfg(feature = "android-video-encoder-probe")]
    pub(crate) fn probe_stats(&self) -> Result<(i32, i32, i32, bool)> {
        self.codec.as_ref().ok_or(Error::State)?.call(|env, o| {
            Ok((
                integer(env, o, "inputs")?,
                integer(env, o, "outputs")?,
                integer(env, o, "releases")?,
                java(java(env.call_method(o, "closed", "()Z", &[]))?.z())?,
            ))
        })
    }
}
