use super::*;
use localtake_native_core::recording::{Input, Phase as Progress, RecorderSnapshot};
use std::collections::VecDeque;

impl Channel {
    /// Private ordinary Core factory, intentionally absent from normal source/UI
    /// selection. Consent and the genuine Scope survive every actual Main join.
    pub(in crate::ios_screen) fn factory(
        &self,
        selection: Selection,
        quality: Quality,
    ) -> recording::Factory {
        let channel = self.clone();
        Arc::new(move |scope| {
            let (_, mut consent) = crate::media_recorder::selected(&scope, selection.clone());
            let channel = channel.clone();
            recording::Recorder::spawn(scope, move |scope, io| async move {
                if consent.is_some() {
                    channel.run(Arc::new(scope), io, quality).await;
                }
                if let Some(consent) = &mut consent {
                    let _ = consent.close_ios_screen().await;
                }
            })
        })
    }
    pub(super) async fn run(
        &self,
        room: Arc<recording::Scope>,
        mut io: recording::Io,
        quality: Quality,
    ) {
        let mut recent = VecDeque::new();
        io.updates.send_replace(RecorderSnapshot {
            phase: Progress::Idle,
            ..Default::default()
        });
        'room: loop {
            if *io.shutdown.borrow() {
                break;
            }
            let input = tokio::select! {biased; _=io.shutdown.changed()=>break, input=io.commands.recv()=>input};
            if matches!(input, Some(Input::Clock(_))) {
                continue;
            }
            let Some(Input::Prepare {
                plan,
                quality: proposed,
            }) = input
            else {
                break;
            };
            if proposed != quality
                || plan.room_id() != room.room_id
                || plan.participant_id() != room.participant_id
                || plan.origin() != room.origin
                || recent.contains(&plan.recording_id())
            {
                break;
            }
            io.updates.send_replace(RecorderSnapshot {
                phase: Progress::Preparing,
                recording_id: Some(plan.recording_id()),
                token: Some(plan.token()),
                ..Default::default()
            });
            let preparing = self.prepare(room.clone(), plan.clone(), quality);
            tokio::pin!(preparing);
            let response = loop {
                tokio::select! {
                    biased;
                    _=io.shutdown.changed()=>break 'room,
                    input=io.commands.recv()=>{
                        if matches!(input,Some(Input::Clock(_))) { continue; }
                        if !matches!(input,Some(Input::Prepare{plan:other,quality:q}) if q==quality && other.token()==plan.token() && other.origin()==plan.origin()) {
                            break 'room;
                        }
                    }
                    response=&mut preparing=>break response,
                }
            };
            let recorder = match response {
                Ok(recorder) => recorder,
                Err(_) => break,
            };
            let mut updates = recorder.updates();
            let mut started = false;
            let mut closing = false;
            let mut terminal = false;
            loop {
                let update = updates.borrow_and_update().clone();
                io.updates.send_replace(update.snapshot);
                if update.report.is_some() {
                    break;
                }
                if !closing && *io.shutdown.borrow() {
                    closing = true;
                    terminal = true;
                    io.commands.close();
                    recorder.request_close();
                }
                tokio::select! {
                    biased;
                    _=io.shutdown.changed(),if !closing=>{closing=true;terminal=true;io.commands.close();recorder.request_close();}
                    changed=updates.changed()=>{if changed.is_err(){terminal=true;break;}}
                    input=io.commands.recv(),if !closing=>{
                        let good=match input {
                            Some(Input::Prepare{plan:other,quality:q})=>!started && q==quality && other.token()==plan.token() && other.origin()==plan.origin(),
                            Some(Input::Start(start)) if !started=>{let good=recorder.start(start).is_ok();started=good;good}
                            Some(Input::Stop(stop)) if started=>{closing=true;recorder.stop(stop).is_ok()}
                            // The deferred iOS screen draft stays unqualified;
                            // optional clock metadata must not retire it.
                            Some(Input::Clock(_))=>true,
                            _=>false,
                        };
                        if !good {closing=true;terminal=true;recorder.request_close();}
                    }
                }
            }
            // Even sender loss never returns before the actual finalizer report.
            let _ = recorder.close().await;
            if recent.len() == 32 {
                recent.pop_front();
            }
            recent.push_back(plan.recording_id());
            if terminal {
                break;
            }
        }
        io.commands.close();
    }
}
