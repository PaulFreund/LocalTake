use super::*;
struct Gate(Arc<(Mutex<bool>, Condvar)>);
impl Drop for Gate {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}
fn held(plan: PreparedTake) -> (Source, Gate) {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let held = gate.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let (source, _) = Source::spawn(plan, move |commands, updates| {
        commands.lock().unwrap().prepared = true;
        updates.send_replace(State::Prepared);
        tx.send(()).unwrap();
        let mut done = held.0.lock().unwrap();
        while !*done {
            let (pair, timeout) = held.1.wait_timeout(done, Duration::from_secs(5)).unwrap();
            done = pair;
            if timeout.timed_out() {
                return Completion::empty(Err(Error::Thread));
            }
        }
        Completion::empty(Ok(()))
    })
    .unwrap();
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    (source, Gate(gate))
}
#[tokio::test(flavor = "current_thread")]
async fn cancelled_close_keeps_actual_source_join_and_repeated_close_result() {
    let (_, plan, _, _) = crate::media_take::tests::plans();
    let (mut source, gate) = held(plan);
    let proof = source.join_proof();
    assert!(
        tokio::time::timeout(Duration::from_millis(5), source.close())
            .await
            .is_err()
    );
    assert!(source.thread.is_none() && source.joining.is_some());
    assert!(proof.0.lock().unwrap().is_none());
    drop(gate);
    let out = source.close().await.unwrap();
    assert!(out.end.is_ok() && out.actual_source_thread_joined && out.capture.is_none());
    assert!(source.close().await.unwrap().actual_source_thread_joined);
}
#[tokio::test(flavor = "current_thread")]
async fn start_and_stop_require_the_pinned_plan_and_exact_started_boundary() {
    let (clock, plan, start, stop) = crate::media_take::tests::plans();
    let (_, _, foreign, foreign_stop) = crate::media_take::tests::plans();
    let (mut source, gate) = held(plan.clone());
    assert_eq!(source.start(foreign), Err(Error::Input));
    source.start(start.clone()).unwrap();
    assert_eq!(source.start(start.clone()), Err(Error::Input));
    assert_eq!(source.finish(foreign_stop), Err(Error::Input));
    source.finish(stop.clone()).unwrap();
    source.finish(stop).unwrap();
    let other = start
        .stop(plan.recording_id(), start.server_start_ms() + 3010., &clock)
        .unwrap();
    assert_eq!(source.finish(other), Err(Error::Input));
    source.request_close();
    assert_eq!(
        source.finish(
            start
                .stop(plan.recording_id(), start.server_start_ms() + 3000., &clock)
                .unwrap()
        ),
        Err(Error::Input)
    );
    drop(gate);
    source.close().await.unwrap();
}
#[test]
fn drop_joins_a_retained_source_thread_after_await_cancellation() {
    let (_, plan, _, _) = crate::media_take::tests::plans();
    let (source, gate) = held(plan);
    let proof = source.join_proof();
    let thread = std::thread::spawn(move || drop(source));
    assert!(proof.0.lock().unwrap().is_none());
    drop(gate);
    thread.join().unwrap();
    assert!(proof.0.lock().unwrap().unwrap().actual_source_thread_joined);
}
#[tokio::test(flavor = "current_thread")]
async fn valid_stop_remains_idempotent_after_actual_source_exit() {
    let (_, plan, start, stop) = crate::media_take::tests::plans();
    let (mut source, gate) = held(plan);
    source.start(start).unwrap();
    source.finish(stop.clone()).unwrap();
    drop(gate);
    assert!(source.close().await.unwrap().actual_source_thread_joined);
    assert!(source.commands.lock().unwrap().ended);
    source.finish(stop).unwrap();
}
