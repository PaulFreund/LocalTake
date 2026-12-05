use super::*;
use localtake_native_core::{
    Command, Credentials, Endpoint, SavedRoom, Snapshot, Store, originals::Archive,
};
use std::{fs, time::Duration};
use tokio::sync::mpsc;

pub(crate) struct Room {
    pub(crate) commands: mpsc::Sender<recording::Input>,
    snapshots: watch::Receiver<RecorderSnapshot>,
    shutdown: watch::Sender<bool>,
    core: mpsc::Sender<Command>,
    actor: tokio::task::JoinHandle<()>,
    _socket: tokio::net::TcpStream,
}
impl Room {
    pub(crate) async fn start(
        root: &std::path::Path,
        archive: Arc<Archive>,
        plan: PreparedTake,
        initial: Vec<Spec>,
        selections: watch::Receiver<Arc<Vec<Spec>>>,
    ) -> Self {
        let profile = root.join("profile");
        let store = Arc::new(Store::open(&profile, &root.join("locks")).unwrap());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let room = SavedRoom {
            version: 1,
            endpoint: Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap()))
                .unwrap(),
            name: "Synthetic device changes".into(),
            credentials: Credentials {
                room_id: plan.room_id(),
                participant_id: plan.participant_id(),
                token: "synthetic-only".into(),
                invite_token: None,
            },
        };
        fs::write(
            profile.join("rooms").join(format!("{}.json", room.key())),
            serde_json::to_vec(&room).unwrap(),
        )
        .unwrap();
        let (created, mut opened) = mpsc::channel(1);
        let factory: recording::Factory = Arc::new(move |mut scope| {
            scope.origin = plan.origin();
            scope.archive = Some(archive.clone());
            let (commands_tx, commands) = mpsc::channel(4);
            let (shutdown_tx, shutdown) = watch::channel(false);
            let (updates, snapshots) = watch::channel(RecorderSnapshot::default());
            assert!(
                created
                    .try_send((commands_tx, snapshots, shutdown_tx))
                    .is_ok()
            );
            let initial = initial.clone();
            let changes = selections.clone();
            Recorder::spawn(scope, move |scope, core_io| async move {
                let _core_io = core_io;
                let io = recording::Io {
                    commands,
                    shutdown,
                    updates,
                };
                run_with_sources(scope, io, initial, None, Some(changes)).await;
            })
        });
        let (core, inputs) = mpsc::channel(4);
        let (updates, _) = watch::channel(Snapshot::default());
        let actor = tokio::spawn(localtake_native_core::run_with_recorder(
            store, inputs, updates, factory,
        ));
        core.send(Command::Resume { key: room.key() })
            .await
            .unwrap();
        let (commands, snapshots, shutdown) =
            tokio::time::timeout(Duration::from_secs(5), opened.recv())
                .await
                .unwrap()
                .unwrap();
        let socket = tokio::time::timeout(Duration::from_secs(5), listener.accept())
            .await
            .unwrap()
            .unwrap()
            .0;
        Self {
            commands,
            snapshots,
            shutdown,
            core,
            actor,
            _socket: socket,
        }
    }
    pub(crate) async fn wait(
        &mut self,
        ready: impl FnMut(&RecorderSnapshot) -> bool,
    ) -> RecorderSnapshot {
        let snapshot = tokio::time::timeout(Duration::from_secs(5), self.snapshots.wait_for(ready))
            .await
            .ok()
            .and_then(Result::ok)
            .map(|state| state.clone());
        snapshot.unwrap_or_else(|| {
            panic!(
                "synthetic recorder snapshot: {:?}",
                *self.snapshots.borrow()
            )
        })
    }
    pub(crate) async fn close(self) {
        self.shutdown.send_replace(true);
        self.core.send(Command::Shutdown).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), self.actor)
            .await
            .unwrap()
            .unwrap();
    }
}

pub(crate) fn record_pcm(
    control: audio_source::Control,
    settings: crate::audio_worker::Settings,
    check: impl Fn() -> audio_source::Result<()>,
) -> audio_source::Result<()> {
    check()?;
    control.prepared(audio_source::Format::float(settings)?)?;
    let Some(start) = control.wait_start() else {
        return Ok(());
    };
    let first =
        control.plan.origin() + Duration::from_secs_f64(start.take.local_start_ms() / 1000.);
    let clock = crate::audio_worker::SampleClock::new(&start.take, settings, 0, first)?;
    if !control.wait_until(first) || !control.running()? {
        return Ok(());
    }
    let frames = u64::from(settings.sample_rate / 100);
    for block in 0..500 {
        if !control.wait_until(first + Duration::from_millis((block + 1) * 10)) {
            return Ok(());
        }
        check()?;
        start.samples.samples(
            &clock,
            block * frames,
            vec![0.1; frames as usize * usize::from(settings.channels)],
        )?;
    }
    Err(audio_source::Error::Timeout)
}
