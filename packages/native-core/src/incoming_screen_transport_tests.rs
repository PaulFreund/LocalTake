//! Actual local ICE/DTLS/SRTP. Arrival order intentionally opposes media order.
//! Synthetic H.264-shaped access units; no capture, OS decoder or external peer.
use crate::{
    incoming_video::Video,
    live::{Camera, Screen},
    outgoing_timing::Track,
    rtc::{Event, Link, MediaSlot},
};
use ::rtc::rtp_transceiver::rtp_sender::{RTCRtpCodecParameters, RtpCodecKind};
use futures_util::FutureExt;
use std::{sync::Arc, time::Duration};
use uuid::Uuid;
use webrtc::{
    media_stream::track_local::TrackLocal,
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
            if offerer{let offer=sender.offer().await.unwrap();let answer=receiver.description(offer).await.unwrap().unwrap();sender.description(answer).await.unwrap();}
            else{let offer=receiver.offer().await.unwrap();let answer=sender.description(offer).await.unwrap().unwrap();receiver.description(answer).await.unwrap();}
            let mut connected=[false;2];while !connected.into_iter().all(|v|v){tokio::select!{e=sender.next()=>match e.unwrap(){Event::Candidate(c)=>receiver.candidate(c).await.unwrap(),Event::State(s)=>connected[0]=s==RTCPeerConnectionState::Connected,_=>{}},e=receiver.next()=>match e.unwrap(){Event::Candidate(c)=>sender.candidate(c).await.unwrap(),Event::State(s)=>connected[1]=s==RTCPeerConnectionState::Connected,_=>{}}}}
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
