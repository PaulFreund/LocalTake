use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
struct Synthetic;
impl Decoder for Synthetic {
    fn decode(&mut self, _: &port::Unit, display: bool) -> Result<Option<Frame>> {
        Ok(display.then(|| Frame {
            width: 16,
            height: 16,
            rgb: vec![77; 768],
            monochrome: true,
            timing: None,
            presentation: None,
        }))
    }
}
fn unit() -> port::Unit {
    port::Unit {
        timestamp: 1,
        key: true,
        received: Instant::now(),
        sender_time: None,
        bytes: vec![1],
    }
}
async fn has_image(video: &Video) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let s = video.state();
            assert!(s.rows.iter().all(|r| r.error.is_empty()));
            if s.rows.iter().any(|r| r.frame.is_some()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn independent_screen_pause_and_replacement_keep_old_decoder_join_behind_current_binding() {
    struct Held(
        Arc<(Mutex<bool>, std::sync::Condvar)>,
        Arc<AtomicUsize>,
        Arc<AtomicUsize>,
    );
    impl Decoder for Held {
        fn decode(&mut self, _: &port::Unit, _: bool) -> Result<Option<Frame>> {
            self.1.fetch_add(1, Ordering::SeqCst);
            let mut gate = self.0.0.lock().unwrap();
            while !*gate {
                gate = self.0.1.wait(gate).unwrap();
            }
            Ok(Some(Frame {
                width: 16,
                height: 16,
                rgb: vec![1; 768],
                monochrome: true,
                timing: None,
                presentation: None,
            }))
        }
    }
    impl Drop for Held {
        fn drop(&mut self) {
            self.2.fetch_add(1, Ordering::SeqCst);
        }
    }
    struct Release(Arc<(Mutex<bool>, std::sync::Condvar)>);
    impl Drop for Release {
        fn drop(&mut self) {
            *self.0.0.lock().unwrap() = true;
            self.0.1.notify_all();
        }
    }
    let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let _release = Release(gate.clone());
    let entered = Arc::new(AtomicUsize::new(0));
    let drops = Arc::new(AtomicUsize::new(0));
    let opened = Arc::new(AtomicUsize::new(0));
    let cameras = Controls::default();
    let screens = ScreenControls::default();
    let (g, e, d, o) = (gate.clone(), entered.clone(), drops.clone(), opened.clone());
    let audio =
        crate::playback::factory_with(Default::default(), Arc::new(|_| panic!("muted device")));
    let factory = attach_screen_with(
        attach_with(audio, cameras.clone(), Arc::new(|| Ok(Box::new(Synthetic)))),
        screens.clone(),
        Arc::new(move || {
            if o.fetch_add(1, Ordering::SeqCst) == 0 {
                Ok(Box::new(Held(g.clone(), e.clone(), d.clone())) as Box<dyn Decoder>)
            } else {
                Ok(Box::new(Synthetic) as Box<dyn Decoder>)
            }
        }),
    );
    let mut first = factory();
    let peer = Uuid::new_v4();
    let old = first.screen.source(peer).unwrap();
    let camera = first.video.source(peer).unwrap();
    assert!(old.submit(0, unit()));
    assert!(camera.submit(0, unit()));
    tokio::time::timeout(Duration::from_secs(5), async {
        while entered.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    has_image(&first.video).await;
    screens.toggle();
    assert!(!first.screen.state().enabled && first.video.state().enabled);
    assert!(first.video.state().rows[0].frame.is_some());
    screens.toggle();
    assert!(
        tokio::time::timeout(Duration::from_millis(30), first.close())
            .await
            .is_err()
    );
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert!(screens.state().is_some());
    let mut second = factory();
    let next = second.screen.source(peer).unwrap();
    assert!(next.submit(0, unit()));
    has_image(&second.screen).await;
    let stream = second.screen.state().rows[0].stream;
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    first.close().await.unwrap();
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    assert_eq!(screens.state().unwrap().rows[0].stream, stream);
    assert_eq!(
        screens.state().unwrap().rows[0].frame.as_ref().unwrap().rgb,
        vec![77; 768]
    );
    second.close().await.unwrap();
    assert!(screens.state().is_none() && cameras.state().is_none());
}

#[cfg(windows)]
fn encoded() -> Vec<(u32, bool, Vec<u8>)> {
    std::thread::spawn(|| {
        use crate::video_encoder::{Settings, Time, windows::Encoder};
        let settings = Settings {
            width: 320,
            height: 180,
            rate_num: 15,
            rate_den: 1,
            bitrate: 750000,
        };
        let mut encoder = Encoder::new_screen_sdr(settings).unwrap();
        let config = encoder.description().to_vec();
        let n = u16::from_be_bytes([config[6], config[7]]) as usize;
        let sps = &config[8..8 + n];
        let at = 9 + n;
        let p = u16::from_be_bytes([config[at], config[at + 1]]) as usize;
        let pps = &config[at + 2..at + 2 + p];
        let mut data = vec![90; 320 * 180];
        data.extend(vec![128; 320 * 180 / 2]);
        let mut packets = Vec::new();
        for i in 0..8 {
            encoder
                .push(
                    &data,
                    Time {
                        timestamp_us: i * 100000,
                        duration_us: 100000,
                    },
                    &mut |p| {
                        packets.push(p);
                        Ok(())
                    },
                )
                .unwrap();
        }
        encoder
            .finish(&mut |p| {
                packets.push(p);
                Ok(())
            })
            .unwrap();
        packets
            .into_iter()
            .map(|p| {
                let mut annex = Vec::new();
                if p.key {
                    for n in [sps, pps] {
                        annex.extend([0, 0, 0, 1]);
                        annex.extend(n);
                    }
                }
                let mut at = 0;
                while at < p.bytes.len() {
                    let n = u32::from_be_bytes(p.bytes[at..at + 4].try_into().unwrap()) as usize;
                    at += 4;
                    annex.extend([0, 0, 0, 1]);
                    annex.extend(&p.bytes[at..at + n]);
                    at += n;
                }
                ((p.timestamp_us * 90000 / 1000000) as u32, p.key, annex)
            })
            .collect()
    })
    .join()
    .unwrap()
}
#[cfg(windows)]
async fn feed(video: &Video, source: &port::Source, packets: &[(u32, bool, Vec<u8>)]) {
    for (stamp, key, bytes) in packets {
        tokio::time::timeout(Duration::from_secs(3), async {
            while !source.submit(
                video.state().revision,
                port::Unit {
                    timestamp: *stamp,
                    key: *key,
                    received: Instant::now(),
                    sender_time: None,
                    bytes: bytes.clone(),
                },
            ) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(110)).await;
    }
    has_image(video).await;
}
#[cfg(windows)]
#[test]
#[ignore = "Explicit Slint screen/camera models and actual MFT codec owners, synthetic input, fresh root."]
fn screen_codec_owners_update_separate_slint_views_and_callbacks() {
    use localtake_native_core::Snapshot;
    use slint::{ComponentHandle, Model};
    let root = std::path::PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_RECEIVE_ROOT").expect("fresh receive root"),
    );
    assert_eq!(
        std::fs::canonicalize(root.parent().unwrap()).unwrap(),
        std::fs::canonicalize("work").unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screen-receive-runtime-")
    );
    std::fs::create_dir(&root).unwrap();
    let packets = encoded();
    assert_eq!(packets.len(), 8);
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
        .unwrap();
    let app = crate::StudioWindow::new().unwrap();
    let cameras = Controls::default();
    let screens = ScreenControls::default();
    crate::video_display_ui::bind(&app, cameras.clone());
    crate::video_display_ui::bind_screen(&app, screens.clone());
    app.show().unwrap();
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async{
        let audio=crate::playback::factory_with(Default::default(),Arc::new(|_|panic!("muted device")));
        let mut port=attach_screen(attach_with(audio,cameras.clone(),Arc::new(||Ok(Box::new(Synthetic)))),screens.clone())();
        let peer=Uuid::new_v4();let source=port.screen.source(peer).unwrap();let camera=port.video.source(peer).unwrap();assert!(camera.submit(0,unit()));has_image(&port.video).await;feed(&port.screen,&source,&packets).await;
        let frame=port.screen.state().rows[0].frame.clone().unwrap();assert_eq!((frame.width,frame.height),(320,180));
        let mean=frame.rgb.iter().map(|v|u64::from(*v)).sum::<u64>() as f64/frame.rgb.len() as f64;
        let code=(90.-16.)/219.;let linear:f64=if code<0.081{code/4.5}else{((code+0.099)/1.099_f64).powf(1./0.45)};
        let expected=if frame.monochrome{90.}else{255.*if linear<=0.0031308{12.92*linear}else{1.055*linear.powf(1./2.4)-0.055}};assert!((mean-expected).abs()<=4.,"mean={mean} expected={expected}");
        crate::video_display_ui::render(&app,&cameras);crate::video_display_ui::render_screen(&app,&screens);
        assert!(app.get_remote_videos().row_data(0).unwrap().label.contains("Kamera"));assert!(app.get_remote_screens().row_data(0).unwrap().label.contains("Bildschirm"));
        assert!(app.get_remote_screens().row_data(0).unwrap().has_frame);
        let mut state=Snapshot::default();state.session_open=true;state.participants.push(serde_json::from_value(serde_json::json!({"id":peer,"name":"Synthetic renamed peer","role":"guest","connected":false,"ready":false})).unwrap());
        crate::video_display_ui::participants(&app,&state);
        assert_eq!(app.get_remote_screens().row_data(0).unwrap().label,"Synthetic renamed peer · Bildschirm (getrennt)");
        assert_eq!(app.get_remote_videos().row_data(0).unwrap().label,"Synthetic renamed peer · Kamera (getrennt)");
        app.invoke_toggle_remote_screen();crate::video_display_ui::render_screen(&app,&screens);
        assert!(!app.get_remote_screen_enabled()&&!app.get_remote_screens().row_data(0).unwrap().has_frame);assert!(port.video.state().enabled&&port.video.state().rows[0].frame.is_some());
        app.invoke_toggle_remote_screen();feed(&port.screen,&source,&packets).await;crate::video_display_ui::render_screen(&app,&screens);assert!(app.get_remote_screens().row_data(0).unwrap().has_frame);
        app.invoke_toggle_remote_video();assert!(!port.video.state().enabled&&port.screen.state().enabled);
        port.close().await.unwrap();assert!(screens.state().is_none()&&cameras.state().is_none());
        let proof=serde_json::json!({"scope":"Synthetic NV12 -> actual Screen SDR H264 encoder -> normal Screen decoder owner/port -> separate shown Slint model; direct callbacks, no mouse/scanout, RTC/full session/capture/device", "encodedAccessUnits":packets.len(),"width":frame.width,"height":frame.height,"monochrome":frame.monochrome,"mean":mean,"expected":expected,"separatePeerLabels":true,"screenPauseLeavesCamera":true,"cameraPauseLeavesScreen":true,"bothBindingsReleasedAfterActualOwners":true});
        let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(root.join("proof.json")).unwrap();std::io::Write::write_all(&mut file,&serde_json::to_vec_pretty(&proof).unwrap()).unwrap();file.sync_all().unwrap();
    });
    app.hide().unwrap();
}
