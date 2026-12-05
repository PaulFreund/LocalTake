//! Actual native actor/decoder/mixer with a paced synthetic output. No physical
//! source, render device, recording archive or original-file work is opened.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod frontend;
#[path = "support/playback_output.rs"]
mod synthetic_playback;
use frontend::{media_recorder, playback};
#[cfg(windows)]
use frontend::{devices, mmcss, video_source};
use localtake_native_core::{Command, Snapshot, Store};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use synthetic_playback::Metrics;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::{mpsc, watch},
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: playback_room_probe DISPOSABLE_ROOT LOOPBACK_ORIGIN".into());
    }
    let root = PathBuf::from(&args[0]);
    let server = args[1].to_str().ok_or("invalid origin")?.to_owned();
    if server
        .strip_prefix("http://127.0.0.1:")
        .and_then(|p| p.parse::<u16>().ok())
        .is_none_or(|p| p == 0)
    {
        return Err("literal loopback origin required".into());
    }
    let store = Arc::new(Store::open(root.join("profile"), root.join("locks"))?);
    let controls = playback::Controls::default();
    let metrics = Arc::new(Mutex::new(Metrics::default()));
    let fail = Arc::new(AtomicBool::new(false));
    let output = playback::factory_with(
        controls.clone(),
        synthetic_playback::backend(metrics.clone(), fail.clone()),
    );
    let (sender, commands) = mpsc::channel(16);
    let (updates, mut snapshots) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run_with_media(
        store,
        commands,
        updates,
        media_recorder::factory(Default::default(), None),
        output,
    ));
    let (request, mut requests) = mpsc::channel::<()>(16);
    let out_controls = controls.clone();
    let marked = metrics.clone();
    let output = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        loop {
            let p=out_controls.state().map(|s|json!({"enabled":s.enabled,"ready":s.ready,"closed":s.closed,"revision":s.revision,"peers":s.peers,"error":s.error,"written":synthetic_playback::written(&s),"head":synthetic_playback::head(&s)}));
            let value = json!({"state":&*snapshots.borrow_and_update(),"playback":p,"metrics":metrics.lock().unwrap().value()});
            let mut line = serde_json::to_vec(&value).unwrap();
            line.push(b'\n');
            stdout.write_all(&line).await?;
            stdout.flush().await?;
            tokio::select! { changed=snapshots.changed()=>if changed.is_err(){break;}, _=out_controls.changed()=>{}, next=requests.recv()=>if next.is_none(){break;} }
        }
        Ok::<(), std::io::Error>(())
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        if line.len() > 4096 {
            return Err("probe command too large".into());
        }
        let value: Value = serde_json::from_str(&line)?;
        match value["type"].as_str() {
            Some("stats") => {
                request.send(()).await?;
            }
            Some("phase") => {
                marked
                    .lock()
                    .unwrap()
                    .mark(value["name"].as_str().ok_or("phase name required")?)?;
            }
            Some("resume") => {
                sender
                    .send(Command::Resume {
                        key: value["key"].as_str().ok_or("key required")?.into(),
                    })
                    .await?;
            }
            Some("listen") => {
                if !controls.state().is_some_and(|s| s.enabled) {
                    controls.toggle();
                }
            }
            Some("mute") => {
                if controls.state().is_some_and(|s| s.enabled) {
                    controls.toggle();
                }
            }
            Some("failOutput") => {
                fail.store(true, Ordering::Release);
            }
            Some("disconnect") => {
                sender.send(Command::Disconnect).await?;
            }
            Some("shutdown") => break,
            _ => return Err("unsupported probe command".into()),
        }
    }
    controls.shutdown();
    sender.send(Command::Shutdown).await?;
    drop(sender);
    actor.await?;
    request.send(()).await.ok();
    drop(request);
    output.await??;
    Ok(())
}
