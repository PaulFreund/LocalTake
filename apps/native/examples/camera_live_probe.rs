// Diagnosis for one named camera through the production live path (Media
// Foundation, DirectShow fallback): opens it, counts frames for a few seconds,
// reports sizes and timing and discards every picture. Nothing is stored.
// camera_live_probe <part of the camera name> [seconds]
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
#[allow(unused_imports)]
use frontend::video_source;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
struct Seen {
    frames: u64,
    first_us: Option<u64>,
    last_us: u64,
    size: (u32, u32),
    color: String,
}
struct Counter(Mutex<Seen>);
impl frontend::video_source::Observer for Counter {
    fn frame(
        &self,
        settings: frontend::video_encoder::Settings,
        color: frontend::video_source::Color,
        at_us: u64,
        _bytes: &[u8],
    ) {
        let mut seen = self.0.lock().unwrap();
        seen.frames += 1;
        seen.first_us.get_or_insert(at_us);
        seen.last_us = at_us;
        seen.size = (settings.width, settings.height);
        seen.color = format!("{color:?}");
    }
    fn close(&self) {}
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let wanted = args.next().ok_or("camera name part")?.to_lowercase();
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(4);
    let list = frontend::devices::query(&AtomicBool::new(false));
    let device = list
        .devices
        .iter()
        .find(|d| d.kind == frontend::devices::Kind::Camera && d.label.to_lowercase().contains(&wanted))
        .ok_or("camera not listed")?;
    println!("camera {}", device.label);
    let factory = frontend::video_source::Camera::selected(device.id.clone())?.live_factory();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(async move {
        let origin = Instant::now();
        let (mut source, mut state) = factory(origin)?;
        let counter = Arc::new(Counter(Mutex::new(Seen::default())));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let current = *state.borrow_and_update();
            match current {
                frontend::video_source::State::Prepared => {
                    source.start_live(counter.clone())?;
                    break;
                }
                frontend::video_source::State::Ended(result) => {
                    println!("ended before start: {result:?}");
                    return Ok::<(), Box<dyn std::error::Error>>(());
                }
                _ => {}
            }
            if Instant::now() > deadline {
                println!("not prepared within 10 s");
                break;
            }
            let _ = tokio::time::timeout(Duration::from_millis(500), state.changed()).await;
        }
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        let ended = *state.borrow();
        source.request_close();
        let closed = source.close().await;
        let seen = counter.0.lock().unwrap();
        let span = seen.last_us.saturating_sub(seen.first_us.unwrap_or(0));
        let fps = if seen.frames > 1 { (seen.frames - 1) as f64 * 1e6 / span.max(1) as f64 } else { 0.0 };
        println!(
            "frames={} size={}x{} fps={fps:.2} color={} state={ended:?} close={closed:?}",
            seen.frames, seen.size.0, seen.size.1, seen.color
        );
        Ok(())
    })?;
    Ok(())
}
