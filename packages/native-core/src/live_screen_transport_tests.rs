//! Actual loopback third-slot ICE/DTLS/SRTP/SRTCP; synthetic AVC-shaped payloads,
//! no encoder/decoder/capture/device, external room or peer.
use crate::{
    live::{Camera, Screen},
    outgoing_timing::{Clock, Config, Track},
    rtc::{Event, Link},
};
use ::rtc::{
    rtcp::{
        sender_report::SenderReport,
        source_description::{SdesType, SourceDescription},
    },
    rtp::packet::Packet,
    rtp_transceiver::rtp_sender::{RTCRtpCodecParameters, RtpCodecKind},
};
use futures_util::FutureExt;
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use webrtc::{
    media_stream::{
        track_local::TrackLocal,
        track_remote::{TrackRemote, TrackRemoteEvent},
    },
    peer_connection::{MediaEngine, RTCConfigurationBuilder, RTCPeerConnectionState},
    rtp_transceiver::RTCRtpTransceiverDirection as Direction,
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
fn direction(sdp: &str, wanted: &str) {
    let sections: Vec<_> = sdp.split("\r\nm=").skip(1).collect();
    assert!(sections.len() >= 3);
    assert!(sections[0].lines().any(|line| line == "a=inactive"));
    assert!(sections[1].lines().any(|line| line == "a=inactive"));
    assert!(sections[2].lines().any(|line| line == wanted.trim_end()));
}
fn config() -> Vec<u8> {
    vec![
        1, 66, 0xe0, 31, 0xff, 0xe1, 0, 4, 0x67, 66, 0xe0, 31, 1, 0, 2, 0x68, 1,
    ]
}
fn picture(fill: u8) -> Vec<u8> {
    let mut b = 3001u32.to_be_bytes().to_vec();
    b.push(0x65);
    b.resize(3005, fill);
    b
}
#[derive(Default)]
struct Picture {
    stamp: Option<u32>,
    nals: Vec<Vec<u8>>,
    fragment: Vec<u8>,
}
impl Picture {
    fn packet(&mut self, p: &Packet) -> Option<(u32, Vec<Vec<u8>>)> {
        if self.stamp != Some(p.header.timestamp) {
            self.stamp = Some(p.header.timestamp);
            self.nals.clear();
            self.fragment.clear();
        }
        let b = &p.payload;
        assert!(!b.is_empty());
        if b[0] & 31 == 28 {
            assert!(b.len() > 2);
            if b[1] & 0x80 != 0 {
                self.fragment = vec![(b[0] & 0xe0) | (b[1] & 31)];
            }
            assert!(!self.fragment.is_empty());
            self.fragment.extend_from_slice(&b[2..]);
            if b[1] & 0x40 != 0 {
                self.nals.push(std::mem::take(&mut self.fragment));
            }
        } else {
            self.nals.push(b.to_vec());
        }
        p.header
            .marker
            .then(|| (p.header.timestamp, std::mem::take(&mut self.nals)))
    }
}
#[tokio::test]
async fn third_screen_slot_sends_pauses_resumes_and_closes_in_both_sdp_roles() {
    for offerer in [true, false] {
        let camera = Camera::default();
        let screen = Screen::default();
        screen.set_enabled(true);
        let clock = Clock::new(Instant::now());
        let outputs = crate::mesh::outputs(true, false, &clock.cname.to_string());
        let remote_outputs = crate::mesh::outputs(true, false, "synthetic-screen-receiver");
        let track = Track::new(outputs[2].ssrcs().await[0], 90_000);
        let timing = Config {
            clock,
            tracks: [None, None],
            screen: Some(track),
        };
        let mut sender = Link::open_with_timing(
            RTCConfigurationBuilder::new().build(),
            media(&outputs).await,
            outputs.clone(),
            offerer,
            "127.0.0.1:0".parse().unwrap(),
            [
                Direction::Inactive,
                Direction::Inactive,
                Direction::Sendonly,
            ],
            Some(timing),
        )
        .await
        .unwrap();
        let mut receiver = Link::open_with_directions(
            RTCConfigurationBuilder::new().build(),
            media(&remote_outputs).await,
            remote_outputs,
            !offerer,
            "127.0.0.1:0".parse().unwrap(),
            [
                Direction::Inactive,
                Direction::Inactive,
                Direction::Recvonly,
            ],
        )
        .await
        .unwrap();
        let mut worker = None;
        let result=std::panic::AssertUnwindSafe(tokio::time::timeout(Duration::from_secs(20),async{
   if offerer{let offer=sender.offer().await.unwrap();direction(&offer.sdp,"a=sendonly\r\n");let answer=receiver.description(offer).await.unwrap().unwrap();sender.description(answer).await.unwrap();}else{let offer=receiver.offer().await.unwrap();direction(&offer.sdp,"a=recvonly\r\n");let answer=sender.description(offer).await.unwrap().unwrap();direction(&answer.sdp,"a=sendonly\r\n");receiver.description(answer).await.unwrap();}
   let mut connected=[false;2];while !connected.into_iter().all(|v|v){tokio::select!{e=sender.next()=>match e.unwrap(){Event::Candidate(c)=>receiver.candidate(c).await.unwrap(),Event::State(s)=>connected[0]=s==RTCPeerConnectionState::Connected,_=>{}},e=receiver.next()=>match e.unwrap(){Event::Candidate(c)=>sender.candidate(c).await.unwrap(),Event::State(s)=>connected[1]=s==RTCPeerConnectionState::Connected,_=>{}}}}
   worker=Some(tokio::spawn(crate::live_rtp::send(screen.feed(),sender.slots().unwrap()[2].clone(),outputs[2].clone(),track)));
   let revision=screen.capture_revision().unwrap();let mut source=screen.source_at_revision(revision,&config()).unwrap();let old_stop=source.stopper();let mut current_revision=revision;
   let mut remote:Option<Arc<dyn TrackRemote>>=None;let mut ticks=tokio::time::interval(Duration::from_millis(40));let mut positions=HashMap::new();let mut pictures=Picture::default();let mut phase=0;let mut serial=0u64;let mut reports=0;let mut cname=false;let mut rtp_packets=0;let mut saw_resumed=false;
   loop {tokio::select!{
    _=ticks.tick()=>{serial+=1;let at=if phase==0{1_000_000+serial*40_000}else{3_000_000+serial*40_000};positions.insert(track.timestamp(at*90_000/1_000_000),(at,if phase==0{0x11}else{0x22}));source.frame_at_revision(current_revision,at,true,&picture(if phase==0{0x11}else{0x22}));assert!(!camera.state().allowed&&!camera.state().active);},
    e=sender.next()=>{if let Event::Candidate(c)=e.unwrap(){receiver.candidate(c).await.unwrap();}},
    e=receiver.next()=>match e.unwrap(){Event::Candidate(c)=>sender.candidate(c).await.unwrap(),Event::Track(t)=>{assert!(remote.is_none());assert_eq!(t.kind().await,RtpCodecKind::Video);remote=Some(t);},_=>{}},
    e=async{remote.as_ref().unwrap().poll().await},if remote.is_some()=>match e.unwrap(){
     TrackRemoteEvent::OnRtpPacket(p)=>{assert_eq!(p.header.ssrc,track.ssrc);assert_eq!(p.header.payload_type,96);assert!(p.payload.len()<=1200);rtp_packets+=1;if let Some((stamp,nals))=pictures.packet(&p){let (_,fill)=positions.get(&stamp).unwrap();assert_eq!(nals[0],[0x67,66,0xe0,31]);assert_eq!(nals[1],[0x68,1]);assert_eq!(nals[2],picture(*fill)[4..]);if phase==0{screen.set_enabled(false);assert!(!screen.state().active);source.frame_at_revision(revision,2_000_000,true,&picture(0x33));screen.set_enabled(true);source.frame_at_revision(revision,2_000_001,true,&picture(0x33));assert!(!screen.state().active);current_revision=screen.capture_revision().unwrap();let next=screen.source_at_revision(current_revision,&config()).unwrap();source=next;old_stop.close();phase=1;}else if *fill==0x22{saw_resumed=true;}}},
     TrackRemoteEvent::OnRtcpPacket(ps)=>for p in ps{if let Some(sr)=p.as_any().downcast_ref::<SenderReport>(){assert_eq!(sr.ssrc,track.ssrc);reports+=1;}if let Some(sd)=p.as_any().downcast_ref::<SourceDescription>(){cname|=sd.chunks.iter().any(|c|c.source==track.ssrc&&c.items.iter().any(|i|i.sdes_type==SdesType::SdesCname&&i.text.as_ref()==clock.cname.to_string().as_bytes()));}},_=>{}
    }
   }
   // Congestion control: the link's GCC estimate (TWCC feedback from the
   // receiver) must reach the shared feed, within the library's bounds.
   let target=screen.link_target_bps();
   if saw_resumed&&reports>=1&&cname&&target.is_some(){let target=target.unwrap();assert!((150_000..=20_000_000).contains(&target),"{target}");assert!(camera.link_target_bps().is_none());println!("screen-wire offerer={offerer} slot=2 rtp_packets={rtp_packets} reports={reports} cname=true resumed=true camera_allowed=false target_bps={target}");break;}}
  })).catch_unwind().await;
        screen.set_enabled(false);
        let a = sender.close().await;
        let b = receiver.close().await;
        if let Some(worker) = worker {
            worker.abort();
            let _ = worker.await;
        }
        a.unwrap();
        b.unwrap();
        match result {
            Ok(Ok(())) => {}
            Ok(Err(_)) => panic!("screen transport deadline, offerer={offerer}"),
            Err(p) => std::panic::resume_unwind(p),
        }
    }
}
