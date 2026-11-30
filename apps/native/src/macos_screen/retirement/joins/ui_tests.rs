use super::*;
use crate::macos_screen::retirement::joins::Thread as JoinedThread;
#[test]
fn worker_outside_controller_blocks_close_after_picker_and_pump_end() {
    headless(|clock| {
        let (pump, _, screen) = setup_pump();
        let proof = pump.retirement();
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = JoinedThread::spawn(thread::Builder::new(), Some(&proof), move || {
            rx.recv().unwrap();
            Ok(())
        })
        .unwrap();
        let ui = adapter(pump.clone(), screen);
        ui.request_close().unwrap();
        clock.until(|| pump.observe().snapshot().ended);
        let status = ui.close_status().unwrap();
        assert!(
            status.picker_retired
                && status.screen_drained
                && status.external_retired
                && status.room.worker_joined
        );
        assert!(!status.workers_joined && !status.ready);
        let joiner = thread::spawn(move || worker.join());
        tx.send(()).unwrap();
        clock.until(|| ui.close_status().unwrap().ready);
        joiner.join().unwrap().unwrap().unwrap();
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn finished_worker_cannot_unlock_ui_until_actual_join() {
    headless(|clock| {
        let (pump, _, screen) = setup_pump();
        let proof = pump.retirement();
        let worker = JoinedThread::spawn(thread::Builder::new(), Some(&proof), || Ok(())).unwrap();
        clock.until(|| worker.is_finished());
        let ui = adapter(pump.clone(), screen);
        ui.request_close().unwrap();
        clock.until(|| pump.observe().snapshot().ended);
        assert!(!ui.close_status().unwrap().ready);
        let joiner = thread::spawn(move || worker.join());
        clock.until(|| ui.close_status().unwrap().ready);
        joiner.join().unwrap().unwrap().unwrap();
        drop(ui);
        end(pump, clock);
    });
}
#[test]
fn lost_join_permission_leaves_ui_cleanup_unconfirmed() {
    headless(|clock| {
        let (pump, _, screen) = setup_pump();
        let proof = pump.retirement();
        let worker = JoinedThread::spawn(thread::Builder::new(), Some(&proof), || Ok(())).unwrap();
        clock.until(|| worker.is_finished());
        drop(worker);
        let ui = adapter(pump.clone(), screen);
        ui.request_close().unwrap();
        clock.until(|| pump.observe().snapshot().ended);
        assert!(!ui.close_status().unwrap().workers_joined);
        assert!(!ui.close_status().unwrap().ready);
        drop(ui);
        end(pump, clock);
    });
}
