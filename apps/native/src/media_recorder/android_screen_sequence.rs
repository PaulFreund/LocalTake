//! One real SourcePlan, Take and Archive across successive source grants.
use super::super::*;
use localtake_native_core::originals::{Archive, Report};
pub(crate) struct Sequence {
    sources: SourcePlan,
    take: Take,
    archive: Arc<Archive>,
    updates: watch::Sender<RecorderSnapshot>,
    _root: tempfile::TempDir,
}
impl Sequence {
    pub(crate) fn new(changes: watch::Receiver<Arc<Vec<Spec>>>) -> Self {
        let root = tempfile::tempdir().unwrap();
        Self {
            sources: SourcePlan::new((**changes.borrow()).clone(), Some(changes.clone())).unwrap(),
            take: Take::default(),
            archive: Arc::new(Archive::open(root.path()).unwrap()),
            updates: watch::channel(RecorderSnapshot::default()).0,
            _root: root,
        }
    }
    pub(crate) async fn prepare(&mut self, plan: PreparedTake) {
        let mut audio = IdleAudio::new(&self.sources.applied);
        let mut video = IdleVideo::new(&self.sources.applied, None);
        let mut screen = IdleScreen::new(&self.sources.applied);
        assert!(
            self.sources
                .reconcile_idle(
                    &mut audio,
                    &mut video,
                    &mut screen,
                    None,
                    &self.updates,
                    || true
                )
                .await
        );
        let specs = self.sources.pin().unwrap();
        assert!(specs.iter().all(Spec::source_ready));
        self.sources.applied = specs.clone();
        self.take
            .begin(plan.clone(), Quality::P720, &specs, None)
            .unwrap();
        let worker = media_take::Take::prepare(
            self.archive.clone(),
            plan,
            "Synthetic repeated screen".into(),
            self.take.tracks().unwrap().unwrap(),
        )
        .await
        .unwrap();
        self.take
            .attach(worker, &Default::default(), &Default::default())
            .unwrap();
    }
    pub(crate) fn prepared(&self) -> bool {
        self.take.prepared()
    }
    pub(crate) fn start(&mut self, start: StartedTake) {
        self.take.start(start).unwrap();
    }
    pub(crate) async fn finish(&mut self, plan: &PreparedTake, stop: StoppedTake) -> Report {
        self.take
            .finish(&self.updates, Some(stop), String::new(), true)
            .await;
        assert_eq!(self.updates.borrow().phase, Phase::Finished);
        assert!(
            !self.updates.borrow().source_ready,
            "one-shot source remains consumed"
        );
        self.report(plan)
    }
    pub(crate) fn report(&self, plan: &PreparedTake) -> Report {
        self.archive
            .scan(plan.recording_id(), plan.participant_id())
            .unwrap()
    }
}
