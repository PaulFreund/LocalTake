use super::*;
fn packet(index: u64, bytes: usize) -> Packet {
    Packet {
        timestamp_us: index * 33333,
        duration_us: 33333,
        key: index == 0,
        bytes: vec![index as u8; bytes],
    }
}
#[test]
fn held_storage_accepts_a_bounded_encoded_prefix_and_drains_every_byte_in_order_on_close() {
    std::thread::scope(|scope| {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let held = gate.clone();
        let mut owner = Owner::start(scope, move |m| {
            let mut released = held.0.lock().unwrap();
            while !*released {
                released = held.1.wait(released).unwrap();
            }
            drop(released);
            let mut index = 0;
            while let Some(p) = m.next().unwrap() {
                assert_eq!(p.timestamp_us, index * 33333);
                assert_eq!(p.duration_us, 33333);
                assert_eq!(p.key, index == 0);
                assert!(p.bytes.iter().all(|b| *b == index as u8));
                index += 1;
            }
            Output {
                frames: index,
                ..Default::default()
            }
        })
        .unwrap();
        struct Release(Arc<(Mutex<bool>, Condvar)>);
        impl Drop for Release {
            fn drop(&mut self) {
                *self.0.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
                self.0.1.notify_all();
            }
        }
        let release = Release(gate);
        for n in 0..MAX_PICTURES {
            owner.push(packet(n as u64, 1024)).unwrap();
        }
        owner.mailbox.close();
        let late = owner.push(packet(121, 1024));
        drop(release);
        let result = owner.close().unwrap();
        assert_eq!(late, Err(Error::State));
        assert_eq!(owner.push(packet(121, 1024)), Err(Error::State));
        assert_eq!(result.frames, 120);
        assert!(result.error.is_none());
    });
}
#[test]
fn descriptor_and_byte_overflow_preserve_only_the_accepted_prefix_and_storage_fault_retires_producer()
 {
    let m = Mailbox::default();
    for n in 0..MAX_PICTURES {
        m.push(packet(n as u64, 1)).unwrap();
    }
    assert_eq!(m.push(packet(120, 1)), Err(Error::StorageCapacity));
    for n in 0..MAX_PICTURES {
        assert_eq!(m.next().unwrap().unwrap().timestamp_us, n as u64 * 33333);
    }
    assert!(matches!(m.next(), Err(Error::StorageCapacity)));
    let m = Mailbox::default();
    m.push(packet(0, MAX_BYTES / 2)).unwrap();
    m.push(packet(1, MAX_BYTES / 2)).unwrap();
    assert_eq!(m.push(packet(2, 1)), Err(Error::StorageCapacity));
    assert_eq!(m.next().unwrap().unwrap().bytes.len(), MAX_BYTES / 2);
    assert_eq!(m.next().unwrap().unwrap().bytes.len(), MAX_BYTES / 2);
    assert!(matches!(m.next(), Err(Error::StorageCapacity)));
    let m = Mailbox::default();
    m.push(packet(0, 1)).unwrap();
    m.abort(Error::Archive(super::super::OriginalError::Storage));
    assert!(matches!(m.next(), Err(Error::Archive(_))));
    assert!(m.push(packet(1, 1)).is_err());
    assert!(m.queue.lock().unwrap().packets.is_empty());
}
#[test]
fn owner_drop_joins_the_actual_storage_thread_after_closing_input() {
    use std::sync::atomic::AtomicBool;
    std::thread::scope(|scope| {
        let ended = Arc::new(AtomicBool::new(false));
        let done = ended.clone();
        let owner = Owner::start(scope, move |m| {
            assert!(m.next().unwrap().is_none());
            done.store(true, Ordering::Release);
            Output::default()
        })
        .unwrap();
        drop(owner);
        assert!(ended.load(Ordering::Acquire));
    });
}

#[test]
fn panicking_storage_owner_retires_input_and_releases_archive_only_after_actual_join() {
    let root = tempfile::tempdir().unwrap();
    let archive = Arc::new(Archive::open(root.path()).unwrap());
    std::thread::scope(|scope| {
        let keep = archive.clone();
        let mut owner = Owner::start(scope, move |m| {
            let _archive = keep;
            assert!(m.next().unwrap().is_some());
            panic!("synthetic storage owner panic");
        })
        .unwrap();
        drop(archive);
        let held = matches!(
            Archive::open(root.path()),
            Err(localtake_native_core::originals::OriginalError::Busy)
        );
        let admitted = owner.push(packet(0, 1));
        let joined = owner.close();
        assert!(held);
        assert!(admitted.is_ok());
        assert!(matches!(joined, Err(Error::Thread)));
        assert_eq!(owner.push(packet(1, 1)), Err(Error::Thread));
        assert!(Archive::open(root.path()).is_ok());
    });
}
