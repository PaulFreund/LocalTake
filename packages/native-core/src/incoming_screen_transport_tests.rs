//! Actual local ICE/DTLS/SRTP. Arrival order intentionally opposes media order.
//! Synthetic H.264-shaped access units; no capture, OS decoder or external peer.
use crate::{
    incoming_video::Video,
    live::{Camera, Screen},
    outgoing_timing::Track,
    rtc::{Event, Link, MediaSlot},
};
use ::rtc::{
    rtcp::{
        payload_feedbacks::picture_loss_indication::PictureLossIndication,
        receiver_report::ReceiverReport,
        reception_report::ReceptionReport,
    },
    rtp::{header::Header, packet::Packet},
    rtp_transceiver::rtp_sender::{RTCRtpCodecParameters, RtpCodecKind},
};
use futures_util::FutureExt;
use std::{
    sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}},
    time::{Duration, Instant},
};
use uuid::Uuid;
use webrtc::{
    media_stream::{
        track_local::TrackLocal,
        track_remote::{TrackRemote, TrackRemoteEvent},
    },
    peer_connection::{MediaEngine, RTCConfigurationBuilder, RTCPeerConnectionState},
    rtp_transceiver::RTCRtpTransceiverDirection as Dir,
};
async fn media(outputs: &[Arc<dyn TrackLocal>; 3]) -> MediaEngine {
    let mut media = MediaEngine::default();
    for (i, out) in outputs.iter().take(2).enumerate() {
        media
            .register_codec(
                RTCRtpCodecParameters {
                    rtp_codec: out.codings().await[0].codec.clone(),
                    payload_type: if i == 0 { 111 } else { 96 },
                },
                if i == 0 {
                    RtpCodecKind::Audio
                } else {
                    RtpCodecKind::Video
                },
            )
            .unwrap();
    }
    media
}
fn config() -> Vec<u8> {
    fn ue(bits: &mut Vec<u8>, n: u32) {
        let c = n + 1;
        let count = 32 - c.leading_zeros();
        bits.extend(std::iter::repeat_n(0, (count - 1) as usize));
        for i in (0..count).rev() {
            bits.push(((c >> i) & 1) as u8);
        }
    }
    let mut b = Vec::new();
    for n in [0, 0, 0, 0, 1] {
        ue(&mut b, n);
    }
    b.push(0);
    ue(&mut b, 19);
    ue(&mut b, 11);
    b.extend([1, 1, 1]);
    for n in [0, 0, 0, 6] {
        ue(&mut b, n);
    }
    b.extend([0, 1]);
    while b.len() % 8 != 0 {
        b.push(0);
    }
    let mut sps = vec![0x67, 66, 0xe0, 31];
    sps.extend(b.chunks(8).map(|c| c.iter().fold(0, |v, b| v * 2 + b)));
    assert_eq!(crate::h264_receive::dimensions(&sps), Ok((320, 180)));
    let mut config = vec![1, 66, 0xe0, 31, 0xff, 0xe1];
    config.extend((sps.len() as u16).to_be_bytes());
    config.extend(sps);
    config.extend([1, 0, 2, 0x68, 0x80]);
    config
}
fn picture(fill: u8) -> Vec<u8> {
    let mut v = 3001u32.to_be_bytes().to_vec();
    v.push(0x65);
    v.resize(3005, fill);
    v
}
async fn connect(offerer: &mut Link, answerer: &mut Link) {
    let offer = offerer.offer().await.unwrap();
    let answer = answerer.description(offer).await.unwrap().unwrap();
    offerer.description(answer).await.unwrap();
    let mut connected = [false; 2];
    while !connected.iter().all(|&ready| ready) {
        tokio::select! {
            event = offerer.next() => match event.unwrap() {
                Event::Candidate(candidate) => answerer.candidate(candidate).await.unwrap(),
                Event::State(state) => connected[0] = state == RTCPeerConnectionState::Connected,
                _ => {}
            },
            event = answerer.next() => match event.unwrap() {
                Event::Candidate(candidate) => offerer.candidate(candidate).await.unwrap(),
                Event::State(state) => connected[1] = state == RTCPeerConnectionState::Connected,
                _ => {}
            }
        }
    }
}
#[tokio::test]
async fn negotiated_receiver_identity_keeps_screen_first_camera_second_separate_in_both_roles() {
    for offerer in [true, false] {
        let camera = Camera::default();
        let screen = Screen::default();
        camera.set_enabled(true);
        screen.set_enabled(true);
        let outgoing = crate::mesh::outputs(true, false, "synthetic-role-sender");
        let incoming = crate::mesh::outputs(true, false, "synthetic-role-receiver");
        let mut sender = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&outgoing).await,
            outgoing.clone(),
            offerer,
            "127.0.0.1:0".parse().unwrap(),
            [Dir::Inactive, Dir::Sendonly, Dir::Sendonly],
        )
        .await
        .unwrap();
        let mut receiver = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&incoming).await,
            incoming,
            !offerer,
            "127.0.0.1:0".parse().unwrap(),
            [Dir::Inactive, Dir::Recvonly, Dir::Recvonly],
        )
        .await
        .unwrap();
        let video = Video::available();
        let received_screen = crate::incoming_screen::Screen::available();
        let peer = Uuid::new_v4();
        let clock_link = Uuid::new_v4();
        let mut workers = Vec::new();
        let mut readers = Vec::new();
        let mut roles = Vec::new();
        let mut seen = [0usize; 2];
        let outcome=std::panic::AssertUnwindSafe(tokio::time::timeout(Duration::from_secs(20),async {
            if offerer { connect(&mut sender, &mut receiver).await; }
            else { connect(&mut receiver, &mut sender).await; }
            for (index,feed) in [(1,(*camera).clone()),(2,(*screen).clone())]{workers.push(tokio::spawn(crate::live_rtp::send(feed,sender.slots().unwrap()[index].clone(),outgoing[index].clone(),Track::new(outgoing[index].ssrcs().await[0],90000))));}
            let mut cam=camera.source(&config()).unwrap();let mut scr=screen.source(&config()).unwrap();let mut serial=0u64;let mut phase=0;let mut ticks=tokio::time::interval(Duration::from_millis(30));
            loop{
                tokio::select!{
                    _=ticks.tick()=>{
                        serial+=1;scr.frame(serial*30000,true,&picture(0x22));
                        if phase>0{cam.frame(serial*30000,true,&picture(0x11));}
                        for (i,feed) in [(0,&video),(1,&*received_screen)]{
                            for b in feed.take(feed.state().revision).unwrap(){if let Some(unit)=b.unit{assert!(unit.key);assert!(unit.bytes.ends_with(&picture(if i==0{0x11}else{0x22})[4..]));seen[i]+=1;}}
                        }
                        if phase==0&&seen[1]>0{assert!(video.state().rows.is_empty());assert_eq!(roles,[MediaSlot::Screen]);phase=1;}
                        if seen[0]>0&&seen[1]>1{
                            received_screen.set_enabled(false);assert!(received_screen.state().rows.iter().all(|r|r.frame.is_none()));assert!(video.state().enabled);assert_eq!(video.state().revision,0);
                            println!("receiver-role-wire offerer={offerer} first=Screen second=Camera camera_units={} screen_units={} identities_distinct=true links_to_close=2",seen[0],seen[1]);break;
                        }
                    },
                    e=sender.next()=>{if let Event::Candidate(c)=e.unwrap(){receiver.candidate(c).await.unwrap();}},
                    e=receiver.next()=>match e.unwrap(){Event::Candidate(c)=>sender.candidate(c).await.unwrap(),Event::Track(track)=>{
                        let slot=receiver.remote_slot(&track).await.unwrap();roles.push(slot);assert_eq!(track.kind().await,RtpCodecKind::Video);
                        match slot{MediaSlot::Screen=>readers.push(tokio::spawn(crate::incoming_video_rtp::receive_screen(received_screen.clone(),peer,clock_link,track))),MediaSlot::Camera=>readers.push(tokio::spawn(crate::incoming_video_rtp::receive(video.clone(),peer,clock_link,track))),_=>panic!("unexpected role")}
                    },_=>{}}
                }
            }
            assert_eq!(roles,[MediaSlot::Screen,MediaSlot::Camera]);
        })).catch_unwind().await;
        camera.set_enabled(false);
        screen.set_enabled(false);
        video.close();
        received_screen.close();
        let a = sender.close().await;
        let b = receiver.close().await;
        for worker in workers {
            worker.abort();
            let _ = worker.await;
        }
        for worker in readers {
            worker.abort();
            let _ = worker.await;
        }
        a.unwrap();
        b.unwrap();
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(_)) => panic!("receiver role deadline, offerer={offerer}"),
            Err(e) => std::panic::resume_unwind(e),
        }
    }
}

#[tokio::test]
async fn late_video_peer_receives_a_fresh_keyframe_for_each_native_slot() {
    for offerer in [true, false] {
        let camera = Camera::default();
        let screen = Screen::default();
        let feeds = [camera.feed(), screen.feed()];
        let received = [Video::available(), Video::available()];
        let peer = Uuid::new_v4();
        let clock_link = Uuid::new_v4();
        for feed in &feeds {
            feed.set_enabled(true);
        }
        let revisions = feeds.each_ref().map(|feed| feed.capture_revision().unwrap());
        let mut sources = feeds.each_ref().map(|feed| feed.source(&config()).unwrap());
        for source in &mut sources {
            source.frame(1, true, &picture(0x11));
            let mut delta = picture(0x22);
            delta[4] = 0x41;
            source.frame(25_000, false, &delta);
        }
        let outgoing = crate::mesh::outputs(true, false, "late-video-sender");
        let incoming = crate::mesh::outputs(true, false, "late-video-receiver");
        let mut sender = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&outgoing).await,
            outgoing.clone(),
            offerer,
            "127.0.0.1:0".parse().unwrap(),
            [Dir::Inactive, Dir::Sendonly, Dir::Sendonly],
        )
        .await
        .unwrap();
        let mut receiver = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&incoming).await,
            incoming,
            !offerer,
            "127.0.0.1:0".parse().unwrap(),
            [Dir::Inactive, Dir::Recvonly, Dir::Recvonly],
        )
        .await
        .unwrap();
        let mut tasks = Vec::new();
        let outcome = std::panic::AssertUnwindSafe(tokio::time::timeout(
            Duration::from_secs(8),
            async {
                if offerer {
                    connect(&mut sender, &mut receiver).await;
                } else {
                    connect(&mut receiver, &mut sender).await;
                }
                let slots = sender.slots().unwrap();
                let timing = [
                    Track::new(outgoing[1].ssrcs().await[0], 90_000),
                    Track::new(outgoing[2].ssrcs().await[0], 90_000),
                ];
                let joined = Instant::now();
                for (i, feed) in feeds.iter().enumerate() {
                    tasks.push(tokio::spawn(crate::live_rtp::send(
                        feed.clone(), slots[i + 1].clone(), outgoing[i + 1].clone(), timing[i],
                    ).map(|_| ())));
                }
                let mut tick = 1u64;
                let mut ticks = tokio::time::interval(Duration::from_millis(25));
                let mut requested = [None; 2];
                let mut first = [None; 2];
                loop {
                    tokio::select! {
                        _ = ticks.tick() => {
                            tick += 1;
                            for (i, feed) in received.iter().enumerate() {
                                for batch in feed.take(feed.state().revision).unwrap() {
                                    let Some(unit) = batch.unit else { continue };
                                    if first[i].is_none() {
                                        assert!(unit.key);
                                        assert_eq!(Some(unit.timestamp), requested[i]);
                                        assert!(unit.bytes.ends_with(&picture(0x30 + i as u8)[4..]));
                                        first[i] = Some(unit.received.duration_since(joined));
                                    }
                                }
                            }
                            if let [Some(camera), Some(screen)] = first {
                                assert!(camera.max(screen) < Duration::from_millis(800));
                                println!("late-video offerer={offerer} camera={camera:?} screen={screen:?}");
                                break;
                            }
                            for (i, source) in sources.iter_mut().enumerate() {
                                // The encoder has no periodic IDR during this test.
                                let key = source.take_keyframe_request(revisions[i]);
                                if key {
                                    assert!(requested[i].is_none(), "duplicate request for slot {i}");
                                    requested[i] = Some(timing[i].timestamp(tick * 2_250));
                                }
                                let mut bytes = picture(0x30 + i as u8);
                                if !key { bytes[4] = 0x41; }
                                source.frame(tick * 25_000, key, &bytes);
                            }
                        },
                        event = sender.next() => {
                            if let Event::Candidate(candidate) = event.unwrap() {
                                receiver.candidate(candidate).await.unwrap();
                            }
                        },
                        event = receiver.next() => match event.unwrap() {
                            Event::Candidate(candidate) => sender.candidate(candidate).await.unwrap(),
                            Event::Track(track) => {
                                let i = match receiver.remote_slot(&track).await.unwrap() {
                                    MediaSlot::Camera => 0,
                                    MediaSlot::Screen => 1,
                                    _ => panic!("unexpected media role"),
                                };
                                tasks.push(tokio::spawn(crate::incoming_video_rtp::receive_role(
                                    received[i].clone(), peer, clock_link, track, i == 1, None,
                                )));
                            },
                            _ => {}
                        },
                    }
                }
            },
        )).catch_unwind().await;
        for feed in &feeds {
            feed.set_enabled(false);
        }
        for feed in &received {
            feed.close();
        }
        sender.close().await.unwrap();
        receiver.close().await.unwrap();
        for task in tasks {
            task.abort();
            let _ = task.await;
        }
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(_)) => panic!("late video loopback deadline, offerer={offerer}"),
            Err(error) => std::panic::resume_unwind(error),
        }
    }
}

#[tokio::test]
async fn native_pli_recovers_the_lost_video_slot_while_audio_and_other_video_continue() {
    for (lost, offerer) in [(0, true), (1, false), (0, false), (1, true)] {
        let camera = Camera::default();
        let screen = Screen::default();
        let feeds = [camera.feed(), screen.feed()];
        let received = [Video::available(), Video::available()];
        let peer = Uuid::new_v4();
        let clock_link = Uuid::new_v4();
        for feed in &feeds {
            feed.set_enabled(true);
        }
        let outgoing = crate::mesh::outputs(true, true, "pli-test-sender");
        let incoming = crate::mesh::outputs(true, true, "pli-test-receiver");
        let mut sender = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&outgoing).await,
            outgoing.clone(),
            offerer,
            "127.0.0.1:0".parse().unwrap(),
            [Dir::Sendonly; 3],
        )
        .await
        .unwrap();
        let mut receiver = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&incoming).await,
            incoming,
            !offerer,
            "127.0.0.1:0".parse().unwrap(),
            [Dir::Recvonly; 3],
        )
        .await
        .unwrap();
        let mut tasks = Vec::new();
        let outcome = std::panic::AssertUnwindSafe(tokio::time::timeout(
            Duration::from_secs(8),
            async {
                if offerer {
                    connect(&mut sender, &mut receiver).await;
                } else {
                    connect(&mut receiver, &mut sender).await;
                }
                let slots = sender.slots().unwrap();
                let timing = [
                    Track::new(outgoing[1].ssrcs().await[0], 90_000),
                    Track::new(outgoing[2].ssrcs().await[0], 90_000),
                ];
                for (i, feed) in feeds.iter().enumerate() {
                    tasks.push(tokio::spawn(crate::live_rtp::send(
                        feed.clone(), slots[i + 1].clone(), outgoing[i + 1].clone(), timing[i],
                    ).map(|_| ())));
                }
                let mut sources = feeds.each_ref().map(|feed| feed.source(&config()).unwrap());
                let revisions = feeds.each_ref().map(|feed| feed.capture_revision().unwrap());
                let audio_ssrc = outgoing[0].ssrcs().await[0];
                let audio_received = Arc::new(AtomicUsize::new(0));
                let dropped_at = Arc::new(Mutex::new(None::<Instant>));
                let mut warm = [false; 2];
                let mut ticks = tokio::time::interval(Duration::from_millis(25));
                // A delayed test worker must not simulate an extra loss by
                // feeding several pictures at once to the real sender.
                ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                let mut tick = 0u32;
                let mut other_delta = false;
                let mut pre_loss_audio = None;
                let mut forced = None;
                let mut received_idr = None;
                loop {
                    tokio::select! {
                        _ = ticks.tick() => {
                            tick += 1;
                            outgoing[0].write_rtp(Packet {
                                header: Header {
                                    version: 2, payload_type: 111, sequence_number: tick as u16,
                                    timestamp: tick * 1_200, ssrc: audio_ssrc, ..Default::default()
                                },
                                payload: bytes::Bytes::from_static(&[0xf8, 0xff, 0xfe]),
                            }).await.unwrap();
                            let mut idr = [false; 2];
                            for (i, feed) in received.iter().enumerate() {
                                for batch in feed.take(feed.state().revision).unwrap() {
                                    let Some(unit) = batch.unit else { continue };
                                    warm[i] |= unit.key;
                                    other_delta |= i != lost && !unit.key;
                                    if i == lost && unit.key && Some(unit.timestamp) == forced {
                                        received_idr = Some(unit.received);
                                    }
                                }
                                let recovery = sources[i].take_keyframe_request(revisions[i]);
                                if recovery {
                                    assert_eq!(i, lost);
                                    assert!(dropped_at.lock().unwrap().is_some(), "PLI on intact startup");
                                    assert!(forced.is_none(), "duplicate recovery request");
                                    forced = Some(timing[i].timestamp(u64::from(tick) * 2_250));
                                }
                                idr[i] = !warm[i] || recovery;
                            }
                            let audio_count = audio_received.load(Ordering::Relaxed);
                            if let Some(at) = *dropped_at.lock().unwrap() {
                                let before = *pre_loss_audio.get_or_insert(audio_count);
                                if let Some(idr_at) = received_idr
                                    && other_delta && audio_count >= before + 3
                                {
                                    let delay = idr_at.duration_since(at);
                                    assert!(delay < Duration::from_millis(800), "{delay:?}");
                                    println!("pli slot={lost} offerer={offerer} recovery={delay:?}");
                                    break;
                                }
                            }
                            for (i, source) in sources.iter_mut().enumerate() {
                                let mut bytes = picture(i as u8 + 0x11);
                                if !idr[i] { bytes[4] = 0x41; }
                                source.frame(u64::from(tick) * 25_000, idr[i], &bytes);
                            }
                        },
                        event = sender.next() => {
                            if let Event::Candidate(candidate) = event.unwrap() {
                                receiver.candidate(candidate).await.unwrap();
                            }
                        },
                        event = receiver.next() => match event.unwrap() {
                            Event::Candidate(candidate) => sender.candidate(candidate).await.unwrap(),
                            Event::Track(track) => match receiver.remote_slot(&track).await.unwrap() {
                                MediaSlot::Audio => {
                                    let received = audio_received.clone();
                                    tasks.push(tokio::spawn(async move {
                                        while let Some(event) = track.poll().await {
                                            if matches!(event, TrackRemoteEvent::OnRtpPacket(_)) {
                                                received.fetch_add(1, Ordering::Relaxed);
                                            }
                                        }
                                    }));
                                }
                                slot => {
                                    let i = usize::from(slot == MediaSlot::Screen);
                                    let feed = received[i].clone();
                                    let dropped_at = dropped_at.clone();
                                    tasks.push(tokio::spawn(async move {
                                        let mut drop_middle = |packet: &Packet| {
                                            let bytes = &packet.payload;
                                            if i != lost || bytes.len() < 3 || bytes[0] & 31 != 28
                                                || bytes[1] != 1
                                            {
                                                return false;
                                            }
                                            let mut dropped = dropped_at.lock().unwrap();
                                            if dropped.is_some() {
                                                return false;
                                            }
                                            *dropped = Some(Instant::now());
                                            true
                                        };
                                        crate::incoming_video_rtp::receive_role(
                                            feed, peer, clock_link, track, i == 1, Some(&mut drop_middle),
                                        ).await;
                                    }));
                                }
                            },
                            _ => {}
                        },
                    }
                }
            },
        )).catch_unwind().await;
        for feed in &feeds {
            feed.set_enabled(false);
        }
        for feed in &received {
            feed.close();
        }
        sender.close().await.unwrap();
        receiver.close().await.unwrap();
        for task in tasks {
            task.abort();
            let _ = task.await;
        }
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(_)) => panic!("PLI loopback deadline for slot {lost}, offerer={offerer}"),
            Err(error) => std::panic::resume_unwind(error),
        }
    }
}

async fn picture_end(track: &dyn TrackRemote, timestamp: u32) -> u32 {
    loop {
        if let TrackRemoteEvent::OnRtpPacket(packet) = track.poll().await.unwrap()
            && packet.header.marker
            && packet.header.timestamp == timestamp
        {
            return packet.header.ssrc;
        }
    }
}

#[tokio::test]
async fn delayed_native_pli_cannot_request_a_keyframe_for_the_replacement_on_the_same_ssrc() {
    for (index, offerer) in [(1, true), (2, false), (1, false), (2, true)] {
        let feed = if index == 1 {
            Camera::default().feed()
        } else {
            Screen::default().feed()
        };
        feed.set_enabled(true);
        let outgoing = crate::mesh::outputs(true, false, "pli-switch-sender");
        let incoming = crate::mesh::outputs(true, false, "pli-switch-receiver");
        let mut send = [Dir::Inactive; 3];
        let mut recv = [Dir::Inactive; 3];
        send[index] = Dir::Sendonly;
        recv[index] = Dir::Recvonly;
        let mut sender = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&outgoing).await,
            outgoing.clone(),
            offerer,
            "127.0.0.1:0".parse().unwrap(),
            send,
        )
        .await
        .unwrap();
        let mut receiver = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&incoming).await,
            incoming,
            !offerer,
            "127.0.0.1:0".parse().unwrap(),
            recv,
        )
        .await
        .unwrap();
        let mut worker = None;
        let outcome = std::panic::AssertUnwindSafe(tokio::time::timeout(
            Duration::from_secs(8),
            async {
                if offerer {
                    connect(&mut sender, &mut receiver).await;
                } else {
                    connect(&mut receiver, &mut sender).await;
                }
                let timing = Track::new(outgoing[index].ssrcs().await[0], 90_000);
                worker = Some(tokio::spawn(crate::live_rtp::send(
                    feed.clone(), sender.slots().unwrap()[index].clone(), outgoing[index].clone(), timing,
                )));
                let mut a = feed.source(&config()).unwrap();
                let mut tick = 0;
                let mut cadence = tokio::time::interval(Duration::from_millis(30));
                let track = loop {
                    tokio::select! {
                        _ = cadence.tick() => {
                            tick += 1;
                            a.frame(tick * 30_000, true, &picture(0x33));
                        }
                        event = receiver.next() => match event.unwrap() {
                            Event::Candidate(candidate) => sender.candidate(candidate).await.unwrap(),
                            Event::Track(track) => break track,
                            _ => {}
                        }
                    }
                };
                assert_eq!(receiver.remote_slot(&track).await.unwrap(),
                    if index == 1 { MediaSlot::Camera } else { MediaSlot::Screen });
                let old_timestamp = timing.timestamp(tick * 2700);
                let ssrc = picture_end(track.as_ref(), old_timestamp).await;
                let mut delayed = crate::rtcp_timing::picture_loss(ssrc, old_timestamp);

                let revision = feed.capture_revision().unwrap();
                let mut b = feed.source(&config()).unwrap();
                tick += 1;
                b.frame(tick * 30_000, true, &picture(0x44));
                let timestamp = timing.timestamp(tick * 2700);
                assert_eq!(picture_end(track.as_ref(), timestamp).await, ssrc);

                // The bitrate update confirms that the sender already handled
                // the preceding PLI in this same RTCP compound.
                delayed.push(Box::new(ReceiverReport {
                    ssrc: 0,
                    reports: vec![ReceptionReport {
                        ssrc, fraction_lost: 255, ..Default::default()
                    }],
                    ..Default::default()
                }));
                track.write_rtcp(delayed).await.unwrap();
                while feed.link_target_bps().is_none_or(|target| target >= 3_000_000) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                assert!(!b.take_keyframe_request(revision), "previous publication triggered a request");

                let loss_detected = Instant::now();
                track.write_rtcp(crate::rtcp_timing::picture_loss(ssrc, timestamp)).await.unwrap();
                while !b.take_keyframe_request(revision) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                let recovery_request = loss_detected.elapsed();

                let mut c = feed.source(&config()).unwrap();
                tick += 1;
                c.frame(tick * 30_000, true, &picture(0x55));
                assert_eq!(picture_end(track.as_ref(), timing.timestamp(tick * 2700)).await, ssrc);
                track.write_rtcp(vec![Box::new(PictureLossIndication {sender_ssrc: 0, media_ssrc: ssrc})]).await.unwrap();
                while !c.take_keyframe_request(revision) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                println!("delayed pli slot={index} offerer={offerer} current_request={recovery_request:?} plain_pli_request=true");
            },
        )).catch_unwind().await;
        feed.set_enabled(false);
        sender.close().await.unwrap();
        receiver.close().await.unwrap();
        if let Some(worker) = worker {
            worker.abort();
            let _ = worker.await;
        }
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(_)) => panic!("publication switch deadline for slot {index}, offerer={offerer}"),
            Err(error) => std::panic::resume_unwind(error),
        }
    }
}
