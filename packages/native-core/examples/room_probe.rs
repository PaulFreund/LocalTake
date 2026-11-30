//! Isolated test driver for the actual native core. No media is opened. Invite
//! and session tokens are deliberately omitted from stdout snapshots.
use localtake_native_core::{Command, Quality, Snapshot, Store};
use serde::Deserialize;
use std::{path::PathBuf, sync::Arc};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::{mpsc, watch},
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Input {
    Create {
        server: String,
        name: String,
        #[serde(rename = "roomName")]
        room_name: String,
    },
    Join {
        link: String,
        name: String,
    },
    Resume {
        key: String,
    },
    Chat {
        text: String,
    },
    Quality {
        quality: Quality,
    },
    Disconnect,
    Reconnect,
    #[cfg(all(feature = "rtc", feature = "originals"))]
    Archive {
        directory: Option<PathBuf>,
    },
    #[cfg(all(feature = "rtc", feature = "originals"))]
    SyncArchive,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args.len() != 2 {
        return Err("usage: room_probe DISPOSABLE_PROFILE SHARED_TEST_LOCKS".into());
    }
    let store = Arc::new(Store::open(&args[0], &args[1])?);
    let (sender, commands) = mpsc::channel(16);
    let (state, mut snapshots) = watch::channel(Snapshot::default());
    let actor = tokio::spawn(localtake_native_core::run(store, commands, state));
    let input = tokio::spawn(async move {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        while let Some(line) = lines.next_line().await? {
            if line.len() > 32_768 {
                return Err("driver input too large".into());
            }
            let command =
                match serde_json::from_str::<Input>(&line).map_err(|_| "invalid driver command")? {
                    Input::Create {
                        server,
                        name,
                        room_name,
                    } => Command::Create {
                        server,
                        name,
                        room_name,
                    },
                    Input::Join { link, name } => Command::Join { link, name },
                    Input::Resume { key } => Command::Resume { key },
                    Input::Chat { text } => Command::Chat(text),
                    Input::Quality { quality } => Command::Quality(quality),
                    Input::Disconnect => Command::Disconnect,
                    Input::Reconnect => Command::Reconnect,
                    #[cfg(all(feature = "rtc", feature = "originals"))]
                    Input::Archive { directory } => Command::Archive { directory },
                    #[cfg(all(feature = "rtc", feature = "originals"))]
                    Input::SyncArchive => Command::SyncArchive,
                };
            sender
                .send(command)
                .await
                .map_err(|_| "native core stopped")?;
        }
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });
    let output = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while snapshots.changed().await.is_ok() {
            let mut line = serde_json::to_vec(&*snapshots.borrow_and_update())?;
            line.push(b'\n');
            stdout.write_all(&line).await?;
            stdout.flush().await?;
        }
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });
    input.await?.map_err(|_| "driver input failed")?;
    actor.await?;
    output.await?.map_err(|_| "driver output failed")?;
    Ok(())
}
