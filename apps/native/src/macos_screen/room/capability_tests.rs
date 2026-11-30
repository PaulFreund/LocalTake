//! Late explicit send consent must update the existing actual mesh without
//! reopening the session or manufacturing a capture/original permission.
use super::*;

#[test]
fn native_peer_late_screen_consent_rebuilds_without_resume_or_implicit_pick() {
    pump::headless(|clock| {
        let room = connected(false);
        let (main, p, lease) = room.setup(false);
        let peer = Peer::new(&room);
        let initial = peer.linked(&room, clock);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert!(main.request(request(&room)).is_err());
            assert_eq!(p.picks(), 0);
            room.choices
                .lock()
                .unwrap()
                .choose_macos_screen_live(true)
                .unwrap();
            peer.until(&room, clock, "automatic late Screen capability", || {
                let s = peer.state.borrow();
                s.links.len() == 1
                    && s.links[0].link_id.is_some_and(|id| id != initial)
                    && s.links[0].control_open
                    && s.links[0].files_open
            });
            let link = peer.linked(&room, clock);
            assert_ne!(link, initial);
            assert!(room.leased() && peer.leased() && !lease.closed());
            room.unchanged();
            peer.unchanged();
            assert_eq!(p.picks(), 0);
            assert!(p.0.borrow().probes.is_empty() && p.0.borrow().factories.is_empty());
            assert!(!room.state.borrow().recorder.source_ready);
            assert!(!room.root.path().join("archive").exists());
            live(&room, &main, &p, 0, clock);
            peer.unit(&room, &p, 0, &p.factory(0), clock);
            assert_eq!(peer.linked(&room, clock), link);
            assert_eq!(p.picks(), 1);
            assert_eq!(p.factory(0).creates(), 1);
        }));
        peer.close(clock);
        room.close(main, lease, clock);
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
        assert_eq!(p.probe(0).disposed.load(Ordering::Acquire), 1);
        assert_eq!(p.factory(0).drops(), 1);
    });
}
