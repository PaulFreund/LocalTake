//! Actual existing native camera/Screen decoders and Opus mixer, with only a
//! silent output sink. No physical input/output, fake stats or direct feed.
use super::*;
use crate::{playback as audio, video_display};
#[path = "web_resume_tests.rs"]
mod resume;

struct Silent {
    stop: Arc<audio::Signal>,
    samples: Arc<AtomicUsize>,
}
impl audio::Output for Silent {
    fn capacity(&mut self) -> audio::Result<Option<usize>> {
        thread::sleep(Duration::from_millis(20));
        Ok((!self.stop.stopped()).then_some(960))
    }
    fn write(&mut self, samples: &[f32]) -> audio::Result<()> {
        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.));
        if samples.iter().any(|s| s.abs() > 0.001) {
            self.samples.fetch_add(samples.len(), Ordering::AcqRel);
        }
        Ok(())
    }
}
pub(super) struct Receive {
    camera: video_display::Controls,
    screen: video_display::ScreenControls,
    audio: audio::Controls,
    samples: Arc<AtomicUsize>,
}
impl Receive {
    fn new() -> (Self, playback::Factory) {
        let camera = video_display::Controls::default();
        let screen = video_display::ScreenControls::default();
        let audio = audio::Controls::default();
        let samples = Arc::new(AtomicUsize::new(0));
        let count = samples.clone();
        let factory = video_display::attach_screen(
            video_display::attach(
                audio::factory_with(
                    audio.clone(),
                    Arc::new(move |stop| {
                        Ok(Box::new(Silent {
                            stop,
                            samples: count.clone(),
                        }))
                    }),
                ),
                camera.clone(),
            ),
            screen.clone(),
        );
        (
            Self {
                camera,
                screen,
                audio,
                samples,
            },
            factory,
        )
    }
    fn enable(&self) {
        if !self.camera.state().unwrap().enabled {
            self.camera.toggle();
        }
        if !self.screen.state().unwrap().enabled {
            self.screen.toggle();
        }
        if !self.audio.state().unwrap().enabled {
            self.audio.toggle();
        }
    }
    fn picture(&self, peer: Uuid, portrait: bool) -> Option<Value> {
        let camera = self.camera.state()?;
        let screen = self.screen.state()?;
        let c = camera
            .rows
            .iter()
            .find(|r| r.peer == peer && r.frame.is_some())?;
        let s = screen
            .rows
            .iter()
            .find(|r| r.peer == peer && r.frame.is_some())?;
        assert!(c.error.is_empty() && s.error.is_empty());
        assert_ne!(s.stream, c.stream);
        let cf = c.frame.as_ref().unwrap();
        let sf = s.frame.as_ref().unwrap();
        if !cf.valid(Instant::now())
            || !sf.valid(Instant::now())
            || (sf.width < sf.height) != portrait
            || self.samples.load(Ordering::Acquire) < 4800
        {
            return None;
        }
        let ct = cf.timing.filter(|v| v.fresh(Instant::now()))?;
        let st = sf.timing.filter(|v| v.fresh(Instant::now()))?;
        let pixel = |f: &incoming_video::Frame| {
            let at = ((f.height / 2 * f.width + f.width / 2) * 3) as usize;
            f.rgb[at..at + 3].to_vec()
        };
        Some(
            json!({"peer":peer,"cameraStream":c.stream,"screenStream":s.stream,"camera":{"width":cf.width,"height":cf.height,"pixel":pixel(cf),"monochrome":cf.monochrome,"timestamp":ct.timestamp},"screen":{"width":sf.width,"height":sf.height,"pixel":pixel(sf),"monochrome":sf.monochrome,"timestamp":st.timestamp},"nonSilentSamplesToSilentOutput":self.samples.load(Ordering::Acquire),"physicalOutput":false}),
        )
    }
    pub(super) fn pictures(&self, service: &mut Service<'_>, peer: Uuid, portrait: bool) -> Value {
        let mut picture = None;
        service.until("real Web camera/Screen/audio decode", || {
            picture = self.picture(peer, portrait);
            picture.is_some()
        });
        picture.unwrap()
    }
    pub(super) fn exchange(&self, service: &mut Service<'_>, peer: Uuid) -> Value {
        service.marker("web-send-ready.json");
        self.enable();
        let initial = self.pictures(service, peer, false);
        write(service.root, "native-receive-initial.json", initial.clone());
        self.screen.toggle();
        let samples = self.samples.load(Ordering::Acquire);
        service.until("independent Screen receive pause", || {
            let screen = self.screen.state().unwrap();
            !screen.enabled
                && screen.rows.iter().all(|r| r.frame.is_none())
                && self.camera.state().unwrap().rows.iter().any(|r| {
                    r.peer == peer
                        && r.frame.as_ref().is_some_and(|f| {
                            f.timing.is_some_and(|t| t.fresh(Instant::now()))
                                && json!(f.timing.unwrap().timestamp)
                                    != initial["camera"]["timestamp"]
                        })
                })
                && self.samples.load(Ordering::Acquire) > samples + 4800
        });
        assert!(self.camera.state().unwrap().enabled && self.audio.state().unwrap().enabled);
        write(
            service.root,
            "native-screen-paused.json",
            json!({"screenCleared":true,"cameraContinues":true,"audioContinues":true}),
        );
        let browser = service.marker("web-portrait-ready.json");
        assert!(!self.screen.state().unwrap().enabled);
        self.screen.toggle();
        let portrait = self.pictures(service, peer, true);
        write(
            service.root,
            "native-receive-portrait.json",
            portrait.clone(),
        );
        json!({"initial":initial,"portrait":portrait,"web":browser,"screenPauseIndependent":true})
    }
    fn closed(&self) {
        assert!(
            self.camera.state().is_none()
                && self.screen.state().is_none()
                && self.audio.state().is_none()
        );
    }
}
pub(super) fn saved(root: &Path, bytes: &BTreeMap<PathBuf, Vec<u8>>) {
    let copy = root.join("saved-original");
    fs::create_dir(&copy).unwrap();
    let mut files = Vec::new();
    for (relative, bytes) in bytes {
        assert!(
            relative
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        );
        let file = copy.join(relative);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .unwrap()
            .write_all(bytes)
            .unwrap();
        assert_eq!(fs::read(&file).unwrap(), *bytes);
        files
            .push(json!({"path":relative.to_str().unwrap().replace('\\',"/"),"bytes":bytes.len()}));
    }
    write(
        root,
        "saved-original.json",
        json!({"root":"saved-original","files":files,"copiedFromActualSavedOriginal":true}),
    );
}

#[test]
#[ignore = "Explicit duplex Web/native runner, generated canvases/oscillator, actual Windows codecs and silent output; no physical sensors or Apple SDK."]
fn private_macos_screen_web_media_and_saved_decode_both_sdp_roles() {
    let root =
        PathBuf::from(std::env::var_os("LOCALTAKE_SCREEN_INTEROP_ROOT").expect("fresh root"));
    assert_eq!(
        fs::canonicalize(root.parent().unwrap()).unwrap(),
        fs::canonicalize("work").unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screen-interop-runtime-")
    );
    fs::create_dir(&root).unwrap();
    let endpoint = std::env::var("LOCALTAKE_SCREEN_INTEROP_ENDPOINT").unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    pump::headless(move |clock| {
        for native_offerer in [true, false] {
            let case = root.join(if native_offerer {
                "native-offer"
            } else {
                "web-offer"
            });
            fs::create_dir(&case).unwrap();
            let (receive, factory) = Receive::new();
            let room = Connected::with_endpoint(true, Some(factory), Some(endpoint.clone()));
            let (main, p, lease) = room.setup(true);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mixed_with_media(
                    &room,
                    &main,
                    &p,
                    clock,
                    &case,
                    native_offerer,
                    Some(&receive),
                )
            }));
            room.close(main, lease, clock);
            receive.closed();
            let mut proof = match result {
                Ok(v) => v,
                Err(panic) => std::panic::resume_unwind(panic),
            };
            assert!(
                p.0.borrow()
                    .probes
                    .iter()
                    .all(|v| v.disposed.load(Ordering::Acquire) == 1)
            );
            assert!(
                p.0.borrow()
                    .factories
                    .iter()
                    .all(|f| f.creates() == f.drops())
            );
            proof["actualSessionAndMediaOwnersEndedBeforeSelectionRelease"] = json!(true);
            proof["actualDecoderAndAudioOwnersJoined"] = json!(true);
            write(&case, "proof.json", proof);
        }
    });
}
