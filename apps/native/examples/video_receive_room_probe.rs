//! Normal native room/video path, with the real Microsoft decoder observed.
//! Synthetic Web input only; optional paced in-memory audio output, no endpoint.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
#[path = "support/playback_output.rs"]
mod synthetic_playback;
use frontend::{
    media_recorder, playback,
    video_display::{self, Decoder},
};
use localtake_native_core::{
    Command, Snapshot, Store,
    incoming_video::{Frame, Unit},
};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::{mpsc, watch},
};
#[derive(Default)]
struct Metrics {
    opens: u64,
    closes: u64,
    units: u64,
    bytes: u64,
    keys: u64,
    frames: u64,
    associated_frames: u64,
    timed_frames: u64,
    invalid: u64,
    errors: u64,
    last_mean: f64,
    changing: u64,
    previous: Option<Vec<u8>>,
    dimensions: Vec<(u32, u32)>,
}
impl Metrics {
    fn value(&self) -> Value {
        json!({"opens":self.opens,"closes":self.closes,"units":self.units,"bytes":self.bytes,"keys":self.keys,"frames":self.frames,"associatedFrames":self.associated_frames,"timedFrames":self.timed_frames,"invalid":self.invalid,"errors":self.errors,"lastMean":self.last_mean,"changing":self.changing,"dimensions":self.dimensions})
    }
}
struct Closed(Arc<Mutex<Metrics>>);
impl Drop for Closed {
    fn drop(&mut self) {
        self.0.lock().unwrap().closes += 1;
    }
}
struct Observed {
    inner: Box<dyn Decoder>,
    metrics: Arc<Mutex<Metrics>>,
    fail: Arc<AtomicBool>,
    // Fields drop in declaration order: count only after the actual decoder
    // (including its COM/MF runtime) has returned from destruction.
    _closed: Closed,
}
impl Decoder for Observed {
    fn decode(&mut self, unit: &Unit, display: bool) -> video_display::Result<Option<Frame>> {
        {
            let mut m = self.metrics.lock().unwrap();
            m.units += 1;
            m.bytes += unit.bytes.len() as u64;
            m.keys += u64::from(unit.key);
        }
        if self.fail.swap(false, Ordering::AcqRel) {
            self.metrics.lock().unwrap().errors += 1;
            return Err("synthetic decoder fault");
        }
        let frame = match self.inner.decode(unit, display) {
            Ok(frame) => frame,
            Err(error) => {
                self.metrics.lock().unwrap().errors += 1;
                return Err(error);
            }
        };
        if let Some(f) = &frame {
            let mut m = self.metrics.lock().unwrap();
            m.frames += 1;
            m.associated_frames += u64::from(f.timing.is_some());
            m.timed_frames += u64::from(f.timing.is_some_and(|t| t.sender_time.is_some()));
            if f.width == 0
                || f.height == 0
                || f.width > 320
                || f.height > 180
                || f.rgb.len() != f.width as usize * f.height as usize * 3
            {
                m.invalid += 1;
            }
            if !m.dimensions.contains(&(f.width, f.height)) {
                m.dimensions.push((f.width, f.height));
            }
            m.last_mean = f.rgb.iter().map(|v| f64::from(*v)).sum::<f64>() / f.rgb.len() as f64;
            if m.previous.as_ref().is_some_and(|p| p != &f.rgb) {
                m.changing += 1;
            }
            m.previous = Some(f.rgb.clone());
        }
        Ok(frame)
    }
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let av = args.len() == 3 && args[2] == "--av";
    if args.len() != 2 && !av {
        return Err(
            "usage: video_receive_room_probe DISPOSABLE_ROOT LOOPBACK_ORIGIN [--av]".into(),
        );
    }
    let root = PathBuf::from(&args[0]);
    let server = args[1].to_str().ok_or("invalid origin")?;
    if server
        .strip_prefix("http://127.0.0.1:")
        .and_then(|p| p.parse::<u16>().ok())
        .is_none_or(|p| p == 0)
    {
        return Err("literal loopback origin required".into());
    }
    let store = Arc::new(Store::open(root.join("profile"), root.join("locks"))?);
    let controls = video_display::Controls::default();
    let audio = playback::Controls::default();
    let audio_metrics = Arc::new(Mutex::new(synthetic_playback::Metrics::default()));
    let fail_output = Arc::new(AtomicBool::new(false));
    let audio_backend = if av {
        synthetic_playback::backend(audio_metrics.clone(), fail_output.clone())
    } else {
        Arc::new(|_| -> playback::Result<Box<dyn playback::Output>> {
            panic!("audio must remain muted")
        }) as playback::Backend
    };
    let metrics = Arc::new(Mutex::new(Metrics::default()));
    let fail = Arc::new(AtomicBool::new(false));
    let (m, f) = (metrics.clone(), fail.clone());
    let actual = video_display::backend();
    let factory = video_display::attach_with(
        playback::factory_with(audio.clone(), audio_backend),
        controls.clone(),
        Arc::new(move || {
            let inner = actual()?;
            m.lock().unwrap().opens += 1;
            Ok(Box::new(Observed {
                inner,
                metrics: m.clone(),
                fail: f.clone(),
                _closed: Closed(m.clone()),
            }))
        }),
    );
    let (sender, commands) = mpsc::channel(16);
    let (updates, mut snapshots) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run_with_media(
        store,
        commands,
        updates,
        media_recorder::factory(Default::default(), None),
        factory,
    ));
    let (request, mut requests) = mpsc::channel::<()>(16);
    let out_controls = controls.clone();
    let out_audio = audio.clone();
    let marked_audio = audio_metrics.clone();
    let output = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        loop {
            let video_state = out_controls.state();
            let audio_state = out_audio.state();
            let timing = |rows: &[localtake_native_core::media_clock::Timing]| {
                rows.iter().map(|t|json!({"mapped":t.mapped,"unmapped":t.unmapped,"hasTime":t.latest.is_some()})).collect::<Vec<_>>()
            };
            let mut common = 0;
            let mut decoded_common = 0;
            let mut written_common = 0;
            let mut read_common = 0;
            let mut device_common = 0;
            if let (Some(a), Some(v)) = (&audio_state, &video_state) {
                if let Some(head) = &a.head {
                    if let Some(device) = &head.device {
                        for point in &device.sources {
                            if let Some(time) = point.position.sender_time {
                                device_common += v
                                    .rows
                                    .iter()
                                    .filter(|row| {
                                        row.peer == point.peer
                                            && row
                                                .frame
                                                .as_ref()
                                                .and_then(|f| f.timing)
                                                .and_then(|t| t.sender_time)
                                                .is_some_and(|v| time.difference_us(v).is_some())
                                    })
                                    .count();
                            }
                        }
                    }
                    for point in &head.sources {
                        if let Some(time) = point.position.sender_time {
                            read_common += v
                                .rows
                                .iter()
                                .filter(|row| {
                                    row.peer == point.peer
                                        && row
                                            .frame
                                            .as_ref()
                                            .and_then(|f| f.timing)
                                            .and_then(|t| t.sender_time)
                                            .is_some_and(|v| time.difference_us(v).is_some())
                                })
                                .count();
                        }
                    }
                }
                for written in &a.written {
                    if let Some(time) = written.span.last.sender_time {
                        written_common += v
                            .rows
                            .iter()
                            .filter(|row| {
                                row.peer == written.span.peer
                                    && row
                                        .frame
                                        .as_ref()
                                        .and_then(|f| f.timing)
                                        .and_then(|t| t.sender_time)
                                        .is_some_and(|v| time.difference_us(v).is_some())
                            })
                            .count();
                    }
                }
                for audio in &a.timing {
                    if let Some(a) = audio.latest {
                        for row in &v.rows {
                            if row.peer == audio.peer
                                && row
                                    .frame
                                    .as_ref()
                                    .and_then(|f| f.timing)
                                    .and_then(|t| t.sender_time)
                                    .is_some_and(|v| a.difference_us(v).is_some())
                            {
                                decoded_common += 1;
                            }
                        }
                        for video in &v.timing {
                            if video.peer == audio.peer
                                && video.latest.is_some_and(|v| a.difference_us(v).is_some())
                            {
                                common += 1;
                            }
                        }
                    }
                }
            }
            let v=video_state.map(|s|json!({"enabled":s.enabled,"closed":s.closed,"revision":s.revision,"timing":timing(&s.timing),"rows":s.rows.iter().map(|r|json!({"stream":r.stream,"hasFrame":r.frame.is_some(),"hasSenderTime":r.frame.as_ref().and_then(|f|f.timing).is_some_and(|t|t.sender_time.is_some()),"presentation":r.frame.as_ref().and_then(|f|f.presentation).map(|p|json!({"heldUs":p.held.as_micros(),"audioDifferenceUs":p.audio_difference_us,"waitLimit":p.wait_limit})),"error":r.error})).collect::<Vec<_>>()}));
            let a=audio_state.map(|s|json!({"enabled":s.enabled,"ready":s.ready,"closed":s.closed,"revision":s.revision,"peers":s.peers,"error":s.error,"timing":timing(&s.timing),"written":synthetic_playback::written(&s),"head":synthetic_playback::head(&s)}));
            let value = json!({"state":&*snapshots.borrow_and_update(),"video":v,"metrics":metrics.lock().unwrap().value(),"playback":a,"audioMetrics":audio_metrics.lock().unwrap().value(),"commonSenderClocks":common,"decodedCommonClocks":decoded_common,"writtenCommonClocks":written_common,"readCommonClocks":read_common,"deviceCommonClocks":device_common});
            let mut line = serde_json::to_vec(&value).unwrap();
            line.push(b'\n');
            stdout.write_all(&line).await?;
            stdout.flush().await?;
            tokio::select! {changed=snapshots.changed()=>if changed.is_err(){break;},_=out_controls.changed()=>{},_=out_audio.changed()=>{},next=requests.recv()=>if next.is_none(){break;}}
        }
        Ok::<(), std::io::Error>(())
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        if line.len() > 4096 {
            return Err("command too large".into());
        }
        let v: Value = serde_json::from_str(&line)?;
        match v["type"].as_str() {
            Some("stats") => {
                request.send(()).await?;
            }
            Some("phase") if av => {
                marked_audio
                    .lock()
                    .unwrap()
                    .mark(v["name"].as_str().ok_or("phase name required")?)?;
            }
            Some("resume") => {
                sender
                    .send(Command::Resume {
                        key: v["key"].as_str().ok_or("key required")?.into(),
                    })
                    .await?;
            }
            Some("pause") => {
                if controls.state().is_some_and(|s| s.enabled) {
                    controls.toggle();
                }
            }
            Some("view") => {
                if controls.state().is_some_and(|s| !s.enabled) {
                    controls.toggle();
                }
            }
            Some("failDecoder") => {
                fail.store(true, Ordering::Release);
            }
            Some("listen") if av => {
                if audio.state().is_some_and(|s| !s.enabled) {
                    audio.toggle();
                }
            }
            Some("mute") if av => {
                if audio.state().is_some_and(|s| s.enabled) {
                    audio.toggle();
                }
            }
            Some("failOutput") if av => {
                fail_output.store(true, Ordering::Release);
            }
            Some("disconnect") => {
                sender.send(Command::Disconnect).await?;
            }
            Some("shutdown") => break,
            _ => return Err("unsupported command".into()),
        }
    }
    controls.shutdown();
    audio.shutdown();
    sender.send(Command::Shutdown).await?;
    drop(sender);
    actor.await?;
    request.send(()).await.ok();
    drop(request);
    output.await??;
    Ok(())
}
