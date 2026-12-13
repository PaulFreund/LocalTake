use super::*;
fn image(received: Instant) -> Frame {
    Frame {
        width: 320,
        height: 180,
        rgb: vec![70; 320 * 180 * 3],
        monochrome: true,
        timing: Some(port::FrameTiming {
            timestamp: 7,
            received,
            sender_time: None,
        }),
        presentation: None,
    }
}
fn source(video: &Video) -> port::Source {
    let source = video.source(Uuid::new_v4()).unwrap();
    assert!(source.submit(
        video.state().revision,
        port::Unit {
            timestamp: 7,
            key: true,
            received: Instant::now(),
            sender_time: None,
            bytes: vec![1]
        }
    ));
    source
}
fn stamped(timestamp: u32) -> Frame {
    let mut f = image(Instant::now());
    f.timing.as_mut().unwrap().timestamp = timestamp;
    f
}
#[test]
fn conversion_budget_leaves_a_full_wait_window_for_each_peer() {
    let video = Video::available();
    let _sources: Vec<_> = (0..3).map(|_| source(&video)).collect();
    let batches = video.take(0).unwrap();
    let mut pending = Pending::default();
    for batch in &batches {
        for _ in 0..DEPTH {
            let (width, height) = pending
                .conversion_size(batch.peer, (1920, 1080), batches.len())
                .unwrap();
            assert!(width < 1920 && height < 1080);
            let mut frame = image(Instant::now());
            frame.width = width;
            frame.height = height;
            frame.rgb.resize((width * height * 3) as usize, 0);
            assert!(pending.insert(batch, frame));
        }
        assert!(
            pending
                .conversion_size(batch.peer, (1920, 1080), 3)
                .is_none()
        );
    }
    assert!(pending.bytes() <= BUDGET);
}

#[test]
fn early_pictures_queue_per_source_without_copying_or_replacing_then_publish_the_decision() {
    let video = Video::available();
    let _sources: Vec<_> = (0..3).map(|_| source(&video)).collect();
    let batches = video.take(0).unwrap();
    let mut pending = Pending::default();
    for b in &batches {
        pending.insert(b, image(Instant::now()));
    }
    assert_eq!(pending.bytes(), 518400);
    let ptr = pending.0[&batches[0].peer][0].frame.rgb.as_ptr();
    pending.insert(&batches[0], image(Instant::now()));
    // The waiting picture stays in place; the next one queues behind it.
    assert_eq!(pending.0[&batches[0].peer][0].frame.rgb.as_ptr(), ptr);
    assert_eq!(pending.0[&batches[0].peer].len(), 2);
    pending.present_with(&video, 0, |_, _| VideoPlan::Wait);
    assert_eq!(pending.0.len(), 3);
    assert!(video.state().rows.iter().all(|r| r.frame.is_none()));
    pending.present_with(&video, 0, |_, _| VideoPlan::Present(Some(-4000)));
    assert!(pending.is_empty());
    let state = video.state();
    assert_eq!(state.rows.len(), 3);
    for row in state.rows {
        let p = row.frame.unwrap().presentation.unwrap();
        assert_eq!(p.audio_difference_us, Some(-4000));
        assert!(!p.wait_limit);
    }
}
/// B42 (27.11., web/native pair test): one slot per source let a 30 fps
/// camera show ~7 pictures/s, because nothing newer was prepared while a
/// picture waited for the audio. Pictures now queue (bounded) and each is
/// released at its own time, oldest first; only the newest due one is shown.
#[test]
fn queued_pictures_are_released_in_order_at_their_own_time_within_depth_and_budget() {
    let video = Video::available();
    let _source = source(&video);
    let b = video.take(0).unwrap().pop().unwrap();
    let mut pending = Pending::default();
    for t in 0..DEPTH as u32 + 2 {
        assert_eq!(pending.has_room(b.peer), (t as usize) < DEPTH);
        pending.insert(&b, stamped(t));
    }
    assert_eq!(pending.0[&b.peer].len(), DEPTH);
    // Pictures up to timestamp 2 are due: 2 is shown, 0 and 1 are skipped.
    let due = |_: Uuid, f: &Frame| {
        if f.timing.unwrap().timestamp <= 2 {
            VideoPlan::Present(Some(0))
        } else {
            VideoPlan::Wait
        }
    };
    pending.present_with(&video, 0, due);
    let shown = |video: &Video| video.state().rows[0].frame.as_ref().unwrap().timing.unwrap();
    assert_eq!(shown(&video).timestamp, 2);
    let left: Vec<u32> = pending.0[&b.peer]
        .iter()
        .map(|p| p.frame.timing.unwrap().timestamp)
        .collect();
    assert_eq!(left, (3..DEPTH as u32).collect::<Vec<_>>());
    assert!(pending.has_room(b.peer));
    // The next one is released by itself when its time comes.
    pending.present_with(&video, 0, |_, f| {
        if f.timing.unwrap().timestamp == 3 {
            VideoPlan::Present(None)
        } else {
            VideoPlan::Wait
        }
    });
    assert_eq!(shown(&video).timestamp, 3);
    // All pixels together stay within six full display pictures.
    let big = |t| Frame {
        width: port::DISPLAY_WIDTH,
        height: port::DISPLAY_HEIGHT,
        rgb: vec![70; (port::DISPLAY_WIDTH * port::DISPLAY_HEIGHT * 3) as usize],
        ..stamped(t)
    };
    let mut pending = Pending::default();
    let sources: Vec<_> = (0..2).map(|_| source(&video)).collect();
    let batches = video.take(0).unwrap();
    for t in 0..4 {
        for b in &batches {
            pending.insert(b, big(t));
        }
    }
    assert_eq!(pending.bytes(), BUDGET);
    drop(sources);
}
#[test]
fn wait_limit_and_unknown_clock_publish_but_original_age_and_size_are_never_refreshed() {
    let video = Video::available();
    let _source = source(&video);
    let b = video.take(0).unwrap().pop().unwrap();
    let mut pending = Pending::default();
    pending.insert(&b, image(Instant::now()));
    pending.0.get_mut(&b.peer).unwrap()[0].decoded -= LIMIT;
    pending.present_with(&video, 0, |_, _| VideoPlan::Wait);
    let p = video.state().rows[0]
        .frame
        .as_ref()
        .unwrap()
        .presentation
        .unwrap();
    assert!(p.wait_limit && p.held >= LIMIT && p.audio_difference_us.is_none());
    let original = Instant::now();
    pending.insert(&b, image(original));
    pending.present_with(&video, 0, |_, _| VideoPlan::Present(None));
    let state = video.state();
    let f = state.rows[0].frame.as_ref().unwrap();
    assert_eq!(f.timing.unwrap().received, original);
    assert!(!f.presentation.unwrap().wait_limit);
    pending.insert(&b, image(Instant::now()));
    pending
        .0
        .get_mut(&b.peer)
        .unwrap()[0]
        .frame
        .timing
        .as_mut()
        .unwrap()
        .received -= Duration::from_millis(251);
    pending.present_with(&video, 0, |_, _| VideoPlan::Wait);
    assert!(pending.is_empty());
    let mut invalid = image(Instant::now());
    invalid.rgb.push(0);
    pending.insert(&b, invalid);
    pending.insert(&b, image(Instant::now() + Duration::from_secs(1)));
    assert!(pending.is_empty());
}
/// Regression (found 25.11.): since B23 the decoders return pictures up to the
/// preview size, but the room accepted only 320x180, so every larger remote
/// picture was dropped without an error. A 4K source decodes to a 1080p
/// display picture; that must reach the room, and anything larger must not.
#[test]
fn display_pictures_up_to_the_preview_size_are_published_larger_ones_refused() {
    let video = Video::available();
    let _source = source(&video);
    let b = video.take(0).unwrap().pop().unwrap();
    let mut pending = Pending::default();
    let sized = |w: u32, h: u32| Frame {
        width: w,
        height: h,
        rgb: vec![70; (w * h * 3) as usize],
        ..image(Instant::now())
    };
    use crate::preview::{PREVIEW_HEIGHT as H, PREVIEW_WIDTH as W};
    pending.insert(&b, sized(W + 2, H));
    assert!(pending.is_empty());
    pending.insert(&b, sized(W, H));
    pending.present_with(&video, 0, |_, _| VideoPlan::Present(None));
    let state = video.state();
    let f = state.rows[0].frame.as_ref().unwrap();
    assert_eq!((f.width, f.height), (1920, 1080));
}
#[test]
fn dependency_epoch_replacement_pause_and_close_discard_pending_pixels() {
    let video = Video::available();
    let source = source(&video);
    let b = video.take(0).unwrap().pop().unwrap();
    let mut pending = Pending::default();
    pending.insert(&b, image(Instant::now()));
    source.lost();
    pending.retain(&video.take(0).unwrap());
    assert!(pending.is_empty());
    pending.insert(&b, image(Instant::now()));
    let _replacement = video.source(b.peer).unwrap();
    pending.retain(&video.take(0).unwrap());
    assert!(pending.is_empty());
    pending.insert(&b, image(Instant::now()));
    video.set_enabled(false);
    video.set_enabled(true);
    pending.present_with(&video, 0, |_, _| VideoPlan::Present(None));
    assert!(pending.is_empty() && video.state().rows.iter().all(|r| r.frame.is_none()));
    pending.insert(&b, image(Instant::now()));
    video.close();
    pending.present_with(&video, 0, |_, _| VideoPlan::Present(None));
    assert!(pending.is_empty() && video.state().rows.is_empty());
}
