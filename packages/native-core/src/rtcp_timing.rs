//! Run after the default report/NACK/TWCC interceptors. Forward bounded clock
//! data, loss reports and picture loss indications to the media workers.
use ::rtc::{
    interceptor::{Attribute, Interceptor, Packet, StreamInfo, TaggedPacket},
    rtcp::{
        payload_feedbacks::picture_loss_indication::PictureLossIndication,
        receiver_report::ReceiverReport,
        sender_report::SenderReport,
        source_description::{SdesType, SourceDescription, SourceDescriptionChunk},
    },
    sansio::Protocol,
    shared::error::Error,
};
use std::{collections::VecDeque, time::Instant};

#[derive(Default)]
pub(crate) struct Tap {
    read: VecDeque<TaggedPacket>,
    write: VecDeque<TaggedPacket>,
}
fn media_feedback(packets: &[Box<dyn ::rtc::rtcp::Packet>]) -> Vec<Box<dyn ::rtc::rtcp::Packet>> {
    let mut selected: Vec<Box<dyn ::rtc::rtcp::Packet>> = Vec::with_capacity(8);
    for packet in packets.iter().take(64) {
        if selected.len() == 8 {
            break;
        }
        if let Some(report) = packet.as_any().downcast_ref::<SenderReport>() {
            selected.push(Box::new(SenderReport {
                ssrc: report.ssrc,
                ntp_time: report.ntp_time,
                rtp_time: report.rtp_time,
                ..Default::default()
            }));
        } else if let Some(report) = packet.as_any().downcast_ref::<ReceiverReport>() {
            // Loss feedback about this endpoint's own sent streams; the live
            // sender adapts its rate to it (live_rtp). Report blocks only.
            if !report.reports.is_empty() {
                selected.push(Box::new(ReceiverReport {
                    ssrc: report.ssrc,
                    reports: report.reports.iter().take(8).cloned().collect(),
                    ..Default::default()
                }));
            }
        } else if let Some(pli) = packet.as_any().downcast_ref::<PictureLossIndication>() {
            if !selected.iter().any(|packet| {
                packet
                    .as_any()
                    .downcast_ref::<PictureLossIndication>()
                    .is_some_and(|previous| previous.media_ssrc == pli.media_ssrc)
            }) {
                selected.push(Box::new(pli.clone()));
            }
        } else if let Some(description) = packet.as_any().downcast_ref::<SourceDescription>() {
            let chunks: Vec<_> = description
                .chunks
                .iter()
                .take(8)
                .filter_map(|chunk| {
                    let item = chunk.items.iter().take(8).find(|i| {
                        i.sdes_type == SdesType::SdesCname
                            && !i.text.is_empty()
                            && i.text.len() <= 255
                    })?;
                    Some(SourceDescriptionChunk {
                        source: chunk.source,
                        items: vec![item.clone()],
                    })
                })
                .collect();
            if !chunks.is_empty() {
                selected.push(Box::new(SourceDescription { chunks }));
            }
        }
    }
    selected
}
impl Protocol<TaggedPacket, TaggedPacket, ()> for Tap {
    type Rout = TaggedPacket;
    type Wout = TaggedPacket;
    type Eout = ();
    type Error = Error;
    type Time = Instant;
    fn handle_read(&mut self, mut msg: TaggedPacket) -> Result<(), Error> {
        if let Packet::Rtcp(packets) = &mut msg.message.packet {
            // Defaults already consumed the complete compound. Keep at most
            // eight relevant packets for the existing bounded track event path.
            *packets = media_feedback(packets);
            if !packets.is_empty() {
                msg.message.add(Attribute::DeliverToApplication);
            }
            // Empty RTCP is the library's reserved attribute carrier. Preserve
            // it so BWE/control attributes still reach the endpoint handler;
            // that handler consumes the attributes and discards the empty body.
        }
        if self.read.len() == 8 {
            return Err(Error::Other("RTCP timing read queue full".into()));
        }
        self.read.push_back(msg);
        Ok(())
    }
    fn poll_read(&mut self) -> Option<Self::Rout> {
        self.read.pop_front()
    }
    fn handle_write(&mut self, msg: TaggedPacket) -> Result<(), Error> {
        if self.write.len() == 8 {
            return Err(Error::Other("RTCP timing write queue full".into()));
        }
        self.write.push_back(msg);
        Ok(())
    }
    fn poll_write(&mut self) -> Option<Self::Wout> {
        self.write.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::rtc::rtcp::{receiver_report::ReceiverReport, source_description::SourceDescriptionItem};
    fn tagged(packet: Packet) -> TaggedPacket {
        TaggedPacket {
            now: Instant::now(),
            transport: Default::default(),
            message: ::rtc::interceptor::AttributedPacket::new(packet),
        }
    }
    #[test]
    fn rtp_outbound_packets_and_reserved_attribute_carriers_pass_without_an_unbounded_queue() {
        let mut tap = Tap::default();
        let packet = Packet::Rtp(::rtc::rtp::packet::Packet::default());
        tap.handle_read(tagged(packet.clone())).unwrap();
        assert_eq!(tap.poll_read().unwrap().message.packet, packet);
        tap.handle_write(tagged(packet.clone())).unwrap();
        assert_eq!(tap.poll_write().unwrap().message.packet, packet);
        tap.handle_read(tagged(Packet::Rtcp(vec![]))).unwrap();
        assert!(matches!(tap.poll_read().unwrap().message.packet, Packet::Rtcp(p) if p.is_empty()));
        for _ in 0..8 {
            tap.handle_read(tagged(packet.clone())).unwrap();
        }
        assert!(tap.handle_read(tagged(packet.clone())).is_err());
        for _ in 0..8 {
            assert!(tap.poll_read().is_some());
        }
        assert!(tap.poll_read().is_none());
        for _ in 0..8 {
            tap.handle_write(tagged(packet.clone())).unwrap();
        }
        assert!(tap.handle_write(tagged(packet)).is_err());
    }
    #[test]
    fn application_clock_data_is_bounded_and_discards_unneeded_sdes_and_report_fields() {
        let mut packets: Vec<Box<dyn ::rtc::rtcp::Packet>> =
            vec![Box::new(ReceiverReport::default())];
        packets.push(Box::new(SourceDescription {
            chunks: vec![SourceDescriptionChunk {
                source: 17,
                items: vec![
                    SourceDescriptionItem {
                        sdes_type: SdesType::SdesName,
                        text: b"not forwarded".as_slice().into(),
                    },
                    SourceDescriptionItem {
                        sdes_type: SdesType::SdesCname,
                        text: b"synthetic".as_slice().into(),
                    },
                ],
            }],
        }));
        for n in 0..20 {
            packets.push(Box::new(SenderReport {
                ssrc: n,
                ntp_time: 123,
                rtp_time: 456,
                packet_count: 789,
                ..Default::default()
            }));
        }
        let selected = media_feedback(&packets);
        assert_eq!(selected.len(), 8);
        let description = selected[0]
            .as_any()
            .downcast_ref::<SourceDescription>()
            .unwrap();
        assert_eq!(description.chunks.len(), 1);
        assert_eq!(description.chunks[0].items.len(), 1);
        assert_eq!(
            description.chunks[0].items[0].sdes_type,
            SdesType::SdesCname
        );
        let report = selected[1].as_any().downcast_ref::<SenderReport>().unwrap();
        assert_eq!((report.ntp_time, report.rtp_time), (123, 456));
        assert_eq!(report.packet_count, 0);
        assert!(media_feedback(&[Box::new(ReceiverReport::default())]).is_empty());
        // Loss reports about this endpoint's streams reach the live sender.
        let block = ::rtc::rtcp::reception_report::ReceptionReport {
            ssrc: 99,
            fraction_lost: 64,
            ..Default::default()
        };
        let selected = media_feedback(&[Box::new(ReceiverReport {
            ssrc: 7,
            reports: vec![block; 12],
            ..Default::default()
        })]);
        let forwarded = selected[0].as_any().downcast_ref::<ReceiverReport>().unwrap();
        assert_eq!(forwarded.reports.len(), 8);
        assert_eq!((forwarded.reports[0].ssrc, forwarded.reports[0].fraction_lost), (99, 64));
    }
    #[test]
    fn picture_loss_feedback_keeps_each_media_ssrc_once_per_compound() {
        let packets = [100, 100, 200, 100, 200]
            .into_iter()
            .map(|media_ssrc| {
                Box::new(PictureLossIndication { sender_ssrc: 7, media_ssrc })
                    as Box<dyn ::rtc::rtcp::Packet>
            })
            .collect();
        let mut tap = Tap::default();
        tap.handle_read(tagged(Packet::Rtcp(packets))).unwrap();
        let forwarded = tap.poll_read().unwrap();
        assert!(forwarded.message.has(&Attribute::DeliverToApplication));
        let Packet::Rtcp(packets) = forwarded.message.packet else {
            panic!("expected RTCP");
        };
        let destinations: Vec<_> = packets
            .iter()
            .flat_map(|packet| packet.destination_ssrc())
            .collect();
        assert_eq!(destinations, [100, 200]);
    }
}
impl Interceptor for Tap {
    fn bind_local_stream(&mut self, _: &StreamInfo) {}
    fn unbind_local_stream(&mut self, _: &StreamInfo) {}
    fn bind_remote_stream(&mut self, _: &StreamInfo) {}
    fn unbind_remote_stream(&mut self, _: &StreamInfo) {}
}
pub(crate) fn update(
    mapper: &mut crate::media_clock::Mapper,
    packets: &[Box<dyn ::rtc::rtcp::Packet>],
) {
    let now = Instant::now();
    for packet in packets.iter().take(8) {
        if let Some(report) = packet.as_any().downcast_ref::<SenderReport>() {
            mapper.report(report.ssrc, report.ntp_time, report.rtp_time, now);
        } else if let Some(description) = packet.as_any().downcast_ref::<SourceDescription>() {
            for chunk in description.chunks.iter().take(8) {
                for item in chunk.items.iter().take(8) {
                    if item.sdes_type == SdesType::SdesCname {
                        mapper.cname(chunk.source, &item.text);
                    }
                }
            }
        }
    }
}
