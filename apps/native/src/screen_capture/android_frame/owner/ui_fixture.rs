//! Synthetic !Send SDK for the normal Main/room authority tests. No images,
//! hardware, Java, native dialog or codec is opened by this fixture.
use super::*;
#[path = "../../../../../../tests/windows-screen-live/android_live_only_sdk.rs"]
pub(crate) mod web_sdk;
use std::{cell::Cell, rc::Rc, thread::ThreadId};
#[derive(Default)]
struct Script {
    calls: Vec<&'static str>,
    pause_gate: bool,
    close_gate: bool,
}
#[derive(Clone, Default)]
pub(crate) struct Probe(Arc<(Mutex<Script>, Condvar)>);
impl Probe {
    pub(crate) fn hold_pause(&self, value: bool) {
        self.0.0.lock().unwrap().pause_gate = value;
        self.0.1.notify_all();
    }
    pub(crate) fn hold_close(&self, value: bool) {
        self.0.0.lock().unwrap().close_gate = value;
        self.0.1.notify_all();
    }
    pub(crate) fn count(&self, name: &str) -> usize {
        self.0
            .0
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|c| **c == name)
            .count()
    }
    fn call(&self, name: &'static str) {
        let mut s = self.0.0.lock().unwrap();
        s.calls.push(name);
        self.0.1.notify_all();
        while (name == "pause" && s.pause_gate) || (name == "drop" && s.close_gate) {
            s = self.0.1.wait(s).unwrap();
        }
    }
    pub(crate) fn owner(&self) -> Owner {
        let p = self.clone();
        let owner = Owner::spawn(move || {
            Ok(Fake {
                probe: p,
                thread: std::thread::current().id(),
                _local: Rc::new(Cell::new(0)),
            })
        })
        .unwrap();
        assert_eq!(
            owner
                .wait_prepared(Instant::now() + Duration::from_secs(5))
                .unwrap(),
            Some((16, 16))
        );
        owner
    }
}
struct Fake {
    probe: Probe,
    thread: ThreadId,
    _local: Rc<Cell<u8>>,
}
impl Device for Fake {
    fn size(&self) -> (u32, u32) {
        (16, 16)
    }
    fn check(&mut self) -> super::super::Result<()> {
        assert_eq!(self.thread, std::thread::current().id());
        Ok(())
    }
    fn start(&mut self) -> super::super::Result<()> {
        self.check()?;
        self.probe.call("start");
        Ok(())
    }
    fn start_qualified(&mut self) -> super::super::Result<()> {
        self.check()?;
        self.probe.call("qualified");
        Ok(())
    }
    fn pause(&mut self) -> super::super::Result<()> {
        self.check()?;
        self.probe.call("pause");
        Ok(())
    }
    fn next(&mut self, _timeout: u32) -> super::super::Result<Option<Frame>> {
        self.check()?;
        std::thread::sleep(Duration::from_millis(1));
        Ok(None)
    }
    fn next_qualified(&mut self, timeout: u32) -> super::super::Result<Option<Frame>> {
        self.next(timeout)
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        assert_eq!(self.thread, std::thread::current().id());
        self.probe.call("drop");
    }
}
