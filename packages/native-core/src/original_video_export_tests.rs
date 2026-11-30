use super::*;
use crate::original_tests::{audio, epoch, fixture, video_fixture};
use std::sync::atomic::Ordering;
fn part(a: &Archive, r: &Recording, t: &Track, c: &[u8], seq: u32, start: u64) -> Segment {
    let mut w = a.avc(r, t, seq, start, c).unwrap();
    let mut at = start;
    for (i, duration) in [33333, 50001, 16667].into_iter().enumerate() {
        w.packet(
            at,
            duration,
            i == 0,
            vec![0, 0, 0, 2, if i == 0 { 0x65 } else { 0x41 }, 0x80 + i as u8].into(),
        )
        .unwrap();
        at += u64::from(duration);
    }
    w.finish(|_| {}).unwrap()
}
fn export(a: &Archive, r: &Recording, d: &Path) -> Result<VideoExport> {
    a.export_video(
        r.recording_id,
        r.participant_id,
        d,
        &AtomicBool::new(false),
        |_| {},
    )
}
fn marker(d: &Path) -> bool {
    fs::read_dir(d)
        .unwrap()
        .any(|p| p.unwrap().path().join("video-timeline.json").is_file())
}
fn bytes(e: &VideoExport, n: usize) -> Vec<u8> {
    fs::read(e.directory.join(&e.timeline.outputs[n].file)).unwrap()
}
#[test]
fn video_export_merges_exact_vfr_access_units_and_keeps_source_clock_and_scope() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, t, c) = video_fixture();
    part(&a, &r, &t, &c, 0, 250000);
    part(&a, &r, &t, &c, 1, 350001);
    let e = export(&a, &r, dest.path()).unwrap();
    assert_eq!(e.timeline.outputs.len(), 1);
    assert_eq!(e.timeline.scope, "video");
    assert!(!e.timeline.source_complete && !e.timeline.auxiliary_copied);
    assert_eq!(e.timeline.tracks[0].clock, t.clock);
    let o = &e.timeline.outputs[0];
    assert_eq!(
        (o.media_start_us, o.duration_us, o.frame_count),
        (250000, 200002, 6)
    );
    let f = File::open(e.directory.join(&o.file)).unwrap();
    let size = f.metadata().unwrap().len();
    let mut reader = mp4::Mp4Reader::read_header(f, size).unwrap();
    let mut at = 0;
    for i in 0..6 {
        let s = reader.read_sample(1, i + 1).unwrap().unwrap();
        let d = [33333, 50001, 16667][i as usize % 3];
        assert_eq!(
            (s.start_time, s.duration, s.rendering_offset, s.is_sync),
            (at, d, 0, i % 3 == 0)
        );
        assert_eq!(
            s.bytes.as_ref(),
            [
                0,
                0,
                0,
                2,
                if i % 3 == 0 { 0x65 } else { 0x41 },
                0x80 + (i % 3) as u8
            ]
        );
        at += u64::from(d);
    }
    assert_eq!(o.sha256, format!("{:x}", Sha256::digest(bytes(&e, 0))));
}
#[test]
fn video_export_splits_gaps_sequences_configs_epochs_and_screen_without_filling_time() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (mut r, t, c) = video_fixture();
    let mut screen = t.clone();
    screen.track_id = Uuid::new_v4();
    screen.epoch_id = Uuid::new_v4();
    screen.clock.id = Uuid::new_v4();
    screen.kind = Kind::Screen;
    r.track_ids.push(screen.track_id);
    part(&a, &r, &t, &c, 0, 0);
    part(&a, &r, &t, &c, 1, 200000);
    part(&a, &r, &t, &c, 3, 300001);
    let mut changed = c.clone();
    changed[16] = 0x81;
    part(&a, &r, &t, &changed, 4, 400002);
    let mut later = t.clone();
    later.epoch_id = Uuid::new_v4();
    later.clock.id = Uuid::new_v4();
    part(&a, &r, &later, &c, 0, 500000);
    part(&a, &r, &screen, &c, 0, 600000);
    let e = export(&a, &r, dest.path()).unwrap();
    assert_eq!(e.timeline.outputs.len(), 6);
    let mut times = e
        .timeline
        .outputs
        .iter()
        .map(|o| o.media_start_us)
        .collect::<Vec<_>>();
    times.sort();
    assert_eq!(times, [0, 200000, 300001, 400002, 500000, 600000]);
    assert!(
        e.timeline
            .outputs
            .iter()
            .all(|o| o.duration_us == 100001 && o.frame_count == 3)
    );
    assert_eq!(
        e.timeline
            .outputs
            .iter()
            .map(|o| &o.decoder_configuration_sha256)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        2
    );
}
#[test]
fn video_export_overlap_is_rejected_before_target_creation_and_audio_is_explicitly_omitted() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (mut r, t, c) = video_fixture();
    let (_, mut audio_track) = fixture();
    r.track_ids.push(audio_track.track_id);
    audio_track.clock.id = Uuid::new_v4();
    audio(&a, &r, &audio_track, 0, 0, &[0.25; 40]).unwrap();
    part(&a, &r, &t, &c, 0, 0);
    let e = export(&a, &r, dest.path()).unwrap();
    assert_eq!(e.timeline.omitted_tracks, [audio_track.track_id]);
    part(&a, &r, &t, &c, 1, 99999);
    let other = tempfile::tempdir().unwrap();
    assert_eq!(export(&a, &r, other.path()).unwrap_err(), Error::Conflict);
    assert_eq!(fs::read_dir(other.path()).unwrap().count(), 0);
}
fn rewrite(
    src: &Path,
    a: &Archive,
    r: &Recording,
    t: &Track,
    s: &Segment,
    mutate: impl FnOnce(&mut Vec<u8>),
) {
    let base = epoch(src, r, t);
    let p = base.join(&s.file_name);
    let mut b = fs::read(&p).unwrap();
    mutate(&mut b);
    fs::write(&p, &b).unwrap();
    let mut s = s.clone();
    s.sha256 = format!("{:x}", Sha256::digest(&b));
    s.byte_length = b.len() as u64;
    fs::write(base.join(s.receipt_name()), serde_json::to_vec(&s).unwrap()).unwrap();
    assert_eq!(
        a.scan(r.recording_id, r.participant_id)
            .unwrap()
            .segments
            .len(),
        1
    );
}
fn field(b: &[u8], kind: &[u8; 4]) -> usize {
    b.windows(4).position(|v| v == kind).unwrap() + 4
}
#[test]
fn video_export_hash_valid_malformed_tables_offsets_dimensions_and_configuration_fail_closed() {
    for which in 0..14 {
        let src = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let a = Archive::open(src.path()).unwrap();
        let (r, t, c) = video_fixture();
        let s = part(&a, &r, &t, &c, 0, 0);
        rewrite(src.path(), &a, &r, &t, &s, |b| {
            let (at, value) = match which {
                0 => (field(b, b"stsz") + 4, 16 * 1024 * 1024 + 1),
                1 => (field(b, b"stsz") + 8, u32::MAX),
                2 => (field(b, b"stts") + 4, u32::MAX),
                3 => (field(b, b"stts") + 8, u32::MAX),
                4 => (field(b, b"stts") + 12, 0),
                5 => (field(b, b"stsc") + 8, 0),
                6 => (field(b, b"stsc") + 12, u32::MAX),
                7 => (field(b, b"stco") + 8, u32::MAX),
                8 => (field(b, b"stss") + 8, 2),
                9 => (field(b, b"tkhd") + 40, 0),
                10 => (field(b, b"mdhd") + 12, 90000),
                11 => (field(b, b"hdlr") + 8, u32::from_be_bytes(*b"soun")),
                12 => {
                    let p = field(b, b"avcC") + 4;
                    b[p] = 0xfc;
                    return;
                }
                _ => (field(b, b"avc1") + 24, (321 << 16) | 180),
            };
            b[at..at + 4].copy_from_slice(&value.to_be_bytes());
        });
        assert!(
            export(&a, &r, dest.path()).is_err(),
            "malformed field {which}"
        );
        assert!(!marker(dest.path()));
    }
}

#[test]
fn video_export_accepts_checked_co64_offsets_without_a_giant_media_file() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, t, c) = video_fixture();
    let s = part(&a, &r, &t, &c, 0, 0);
    rewrite(src.path(), &a, &r, &t, &s, |b| {
        let at = field(b, b"stco");
        let count = u32::from_be_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
        let old = 16 + count * 4;
        let new = 16 + count * 8;
        let delta = (new - old) as u32;
        let mut replacement = Vec::new();
        replacement.extend_from_slice(&(new as u32).to_be_bytes());
        replacement.extend_from_slice(b"co64");
        replacement.extend_from_slice(&b[at..at + 8]);
        for i in 0..count {
            replacement.extend_from_slice(
                &u64::from(u32::from_be_bytes(
                    b[at + 8 + i * 4..at + 12 + i * 4].try_into().unwrap(),
                ))
                .to_be_bytes(),
            );
        }
        for kind in [b"moov", b"trak", b"mdia", b"minf", b"stbl"] {
            let at = field(b, kind) - 8;
            let n = u32::from_be_bytes(b[at..at + 4].try_into().unwrap());
            b[at..at + 4].copy_from_slice(&(n + delta).to_be_bytes());
        }
        b.splice(at - 8..at - 8 + old, replacement);
    });
    let result = export(&a, &r, dest.path()).unwrap();
    assert_eq!(result.timeline.outputs[0].frame_count, 3);
    assert_eq!(result.timeline.outputs[0].duration_us, 100001);
}

#[test]
fn video_export_version_one_duration_headers_preserve_long_integer_time_without_large_media() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, t, c) = video_fixture();
    let mut s = part(&a, &r, &t, &c, 0, 0);
    let config = index::Config {
        width: 320,
        height: 180,
        sps: c[8..12].to_vec(),
        pps: c[15..17].to_vec(),
        color: None,
    };
    let mut writer = mp4::Mp4Writer::write_start(
        std::io::Cursor::new(Vec::new()),
        &mp4::Mp4Config {
            major_brand: "isom".parse().unwrap(),
            minor_version: 512,
            compatible_brands: vec!["isom".parse().unwrap()],
            timescale: 1_000_000,
        },
    )
    .unwrap();
    let mut tc = mp4::TrackConfig::from(config.mp4());
    tc.timescale = 1_000_000;
    writer.add_track(&tc).unwrap();
    for i in 0..3 {
        writer
            .write_sample(
                1,
                &mp4::Mp4Sample {
                    start_time: i * 1_500_000_000,
                    duration: 1_500_000_000,
                    rendering_offset: 0,
                    is_sync: i == 0,
                    bytes: vec![0, 0, 0, 2, if i == 0 { 0x65 } else { 0x41 }, 0x80 + i as u8]
                        .into(),
                },
            )
            .unwrap();
    }
    writer.write_end().unwrap();
    let b = writer.into_writer().into_inner();
    for kind in [b"mvhd", b"tkhd", b"mdhd"] {
        assert_eq!(b[field(&b, kind)], 1);
    }
    s.media_duration_us = 4_500_000_000;
    s.byte_length = b.len() as u64;
    s.sha256 = format!("{:x}", Sha256::digest(&b));
    let base = epoch(src.path(), &r, &t);
    fs::write(base.join(&s.file_name), &b).unwrap();
    fs::write(base.join(s.receipt_name()), serde_json::to_vec(&s).unwrap()).unwrap();
    let result = export(&a, &r, dest.path()).unwrap();
    assert_eq!(result.timeline.outputs[0].duration_us, 4_500_000_000);
    assert_eq!(result.timeline.outputs[0].frame_count, 3);
}
#[test]
fn video_export_rejects_fragmented_top_level_and_invalid_or_changed_inband_nals() {
    for which in 0..4 {
        let src = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let a = Archive::open(src.path()).unwrap();
        let (r, t, c) = video_fixture();
        let s = part(&a, &r, &t, &c, 0, 0);
        rewrite(src.path(), &a, &r, &t, &s, |b| {
            if which == 0 {
                b.extend_from_slice(&[0, 0, 0, 8, b'm', b'o', b'o', b'f']);
            } else {
                let p = field(b, b"mdat") + 8;
                match which {
                    1 => b[p + 4] = 0x41,
                    2 => b[p..p + 4].copy_from_slice(&u32::MAX.to_be_bytes()),
                    _ => b[p + 4] = 0x67,
                }
            }
        });
        assert!(export(&a, &r, dest.path()).is_err());
        assert!(!marker(dest.path()));
    }
}
#[test]
fn video_export_cancellation_retries_every_boundary_and_final_commit_wins_late_cancel() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, t, c) = video_fixture();
    part(&a, &r, &t, &c, 0, 0);
    for stage in [
        VideoExportStage::SourceVerified,
        VideoExportStage::OutputSynced,
        VideoExportStage::OutputPublished,
        VideoExportStage::TimelineSynced,
        VideoExportStage::TimelinePublished,
    ] {
        let dest = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let result = a.export_video(
            r.recording_id,
            r.participant_id,
            dest.path(),
            &cancel,
            |s| {
                if s == stage {
                    cancel.store(true, Ordering::Release);
                }
            },
        );
        if stage == VideoExportStage::TimelinePublished {
            assert!(result.is_ok());
            assert!(marker(dest.path()));
        } else {
            assert_eq!(result.unwrap_err(), Error::Cancelled);
            assert!(!marker(dest.path()));
        }
        let e = export(&a, &r, dest.path()).unwrap();
        assert_eq!(e.timeline.outputs.len(), 1);
    }
}
#[test]
fn video_export_repeat_checks_files_and_preserves_modified_media_and_marker_conflicts() {
    let src = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, t, c) = video_fixture();
    part(&a, &r, &t, &c, 0, 0);
    for media in [true, false] {
        let dest = tempfile::tempdir().unwrap();
        let e = export(&a, &r, dest.path()).unwrap();
        let output = e.directory.join(&e.timeline.outputs[0].file);
        let time = fs::metadata(&output).unwrap().modified().unwrap();
        assert_eq!(export(&a, &r, dest.path()).unwrap().timeline, e.timeline);
        assert_eq!(fs::metadata(&output).unwrap().modified().unwrap(), time);
        let p = if media {
            output
        } else {
            e.directory.join("video-timeline.json")
        };
        let mut b = fs::read(&p).unwrap();
        b[0] ^= 1;
        fs::write(&p, &b).unwrap();
        assert_eq!(export(&a, &r, dest.path()).unwrap_err(), Error::Conflict);
        assert_eq!(fs::read(p).unwrap(), b);
    }
}
#[test]
fn video_export_rechecks_snapshot_hash_and_report_after_publication_before_marker() {
    for media in [true, false] {
        let src = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let a = Archive::open(src.path()).unwrap();
        let (r, t, c) = video_fixture();
        let s = part(&a, &r, &t, &c, 0, 0);
        let result = a.export_video(
            r.recording_id,
            r.participant_id,
            dest.path(),
            &AtomicBool::new(false),
            |stage| {
                if media && stage == VideoExportStage::SourceVerified {
                    let p = epoch(src.path(), &r, &t).join(&s.file_name);
                    let mut b = fs::read(&p).unwrap();
                    b[0] ^= 1;
                    fs::write(p, b).unwrap();
                }
                if !media && stage == VideoExportStage::OutputPublished {
                    let p = src
                        .path()
                        .join("local")
                        .join(r.recording_id.to_string())
                        .join(r.participant_id.to_string())
                        .join("recording.json");
                    let mut changed = r.clone();
                    changed.participant_name = "Changed after output".into();
                    fs::write(p, serde_json::to_vec(&changed).unwrap()).unwrap();
                }
            },
        );
        assert_eq!(
            result.unwrap_err(),
            if media {
                Error::Checksum
            } else {
                Error::Conflict
            }
        );
        assert!(!marker(dest.path()));
    }
}
#[test]
fn video_export_source_destination_leases_and_empty_scope_do_not_retire_originals() {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, t, c) = video_fixture();
    let s = part(&a, &r, &t, &c, 0, 0);
    let capture = a.capture_lease(&r).unwrap();
    assert_eq!(export(&a, &r, dest.path()).unwrap_err(), Error::Busy);
    drop(capture);
    assert_eq!(export(&a, &r, src.path()).unwrap_err(), Error::Invalid);
    let e = export(&a, &r, dest.path()).unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(e.directory.join("export.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert_eq!(export(&a, &r, dest.path()).unwrap_err(), Error::Busy);
    drop(lock);
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(fs::read(epoch(src.path(), &r, &t).join(s.file_name)).unwrap())
        ),
        s.sha256
    );
    let (ar, at) = fixture();
    audio(&a, &ar, &at, 0, 0, &[0.; 20]).unwrap();
    assert_eq!(export(&a, &ar, dest.path()).unwrap_err(), Error::Empty);
}
#[test]
fn video_export_group_budgets_split_before_dependency_chunk_or_table_growth() {
    let dir = tempfile::tempdir().unwrap();
    let (_, _, c) = video_fixture();
    let config = index::Config {
        width: 320,
        height: 180,
        sps: c[8..12].to_vec(),
        pps: c[15..17].to_vec(),
        color: None,
    };
    let mut g = Group::new(dir.path(), config.clone(), 0).unwrap();
    let part = index::Index {
        config,
        samples: vec![index::Sample {
            offset: 0,
            size: 6,
            duration: 1,
            key: true,
        }],
        payload: 6,
        duration: 1,
    };
    assert!(g.fits(&part));
    g.payload = index::MAX_PAYLOAD - 5;
    assert!(!g.fits(&part));
    g.payload = 0;
    g.proofs = (0..index::MAX_FRAMES)
        .map(|_| Proof {
            hash: [0; 32],
            size: 6,
            duration: 1,
            key: true,
        })
        .collect();
    assert!(!g.fits(&part));
}

fn web_part(a: &Archive, src: &Path, r: &Recording, t: &Track, c: &[u8]) -> Segment {
    let s = part(a, r, t, c, 0, 0);
    rewrite(src, a, r, t, &s, |b| {
        for kind in [b"mvhd", b"mdhd"] {
            let at = field(b, kind);
            b[at + 12..at + 16].copy_from_slice(&57600u32.to_be_bytes());
            b[at + 16..at + 20].copy_from_slice(&5760u32.to_be_bytes());
        }
        let at = field(b, b"tkhd");
        b[at + 20..at + 24].copy_from_slice(&5760u32.to_be_bytes());
        let at = field(b, b"stts");
        for (i, n) in [1920u32, 2880, 960].iter().enumerate() {
            b[at + 12 + i * 8..at + 16 + i * 8].copy_from_slice(&n.to_be_bytes());
        }
        let mut tmp = NamedTempFile::new().unwrap();
        tmp.write_all(b).unwrap();
        color::write(
            tmp.as_file_mut(),
            Some(*b"nclx\0\x01\0\x0d\0\x01\0"),
            &AtomicBool::new(false),
        )
        .unwrap();
        *b = fs::read(tmp.path()).unwrap();
    });
    serde_json::from_slice(&fs::read(epoch(src, r, t).join(s.receipt_name())).unwrap()).unwrap()
}
#[test]
fn video_export_web_timebase_preserves_aus_color_and_exact_committed_endpoint_without_rounding_drift()
 {
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let a = Archive::open(src.path()).unwrap();
    let (r, t, c) = video_fixture();
    web_part(&a, src.path(), &r, &t, &c);
    let result = export(&a, &r, dest.path()).unwrap();
    let b = bytes(&result, 0);
    let at = field(&b, b"colr");
    assert_eq!(&b[at..at + 11], b"nclx\0\x01\0\x0d\0\x01\0");
    let mut reader = mp4::Mp4Reader::read_header(std::io::Cursor::new(&b), b.len() as u64).unwrap();
    let mut at = 0;
    for (i, d) in [33333u32, 50000, 16668].into_iter().enumerate() {
        let s = reader.read_sample(1, i as u32 + 1).unwrap().unwrap();
        assert_eq!((s.start_time, s.duration), (at, d));
        assert_eq!(
            s.bytes.as_ref(),
            [0, 0, 0, 2, if i == 0 { 0x65 } else { 0x41 }, 0x80 + i as u8]
        );
        at += u64::from(d);
    }
    assert_eq!(at, 100001);
    assert_eq!(result.timeline.outputs[0].duration_us, 100001);
    assert_eq!(result.timeline.outputs[0].frame_count, 3);
    assert_eq!(
        export(&a, &r, dest.path()).unwrap().timeline,
        result.timeline
    );
}
#[test]
fn video_export_web_timebase_rejects_unbounded_or_disagreeing_time_and_malformed_color() {
    for which in 0..9 {
        let src = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let a = Archive::open(src.path()).unwrap();
        let (r, t, c) = video_fixture();
        let s = web_part(&a, src.path(), &r, &t, &c);
        rewrite(src.path(), &a, &r, &t, &s, |b| match which {
            0 | 1 => {
                let at = field(b, b"mvhd") + 12;
                b[at..at + 4]
                    .copy_from_slice(&(if which == 0 { 0u32 } else { 1_000_001 }).to_be_bytes());
            }
            2 => {
                let at = field(b, b"mdhd") + 12;
                b[at..at + 4].copy_from_slice(&90000u32.to_be_bytes());
            }
            3 => {
                let at = field(b, b"tkhd") + 20;
                b[at..at + 4].copy_from_slice(&5759u32.to_be_bytes());
            }
            4 => {
                let at = field(b, b"stts") + 12;
                b[at..at + 4].copy_from_slice(&1922u32.to_be_bytes());
            }
            5 => {
                let at = field(b, b"colr");
                b[at..at + 4].copy_from_slice(b"prof");
            }
            6 => {
                let at = field(b, b"colr") + 10;
                b[at] = 1;
            }
            7 => {
                for kind in [b"mvhd", b"mdhd"] {
                    let at = field(b, kind) + 16;
                    b[at..at + 4].copy_from_slice(&6000u32.to_be_bytes());
                }
            }
            _ => {
                let at = field(b, b"mvhd") + 12;
                b[at..at + 4].copy_from_slice(&999u32.to_be_bytes());
            }
        });
        assert!(
            export(&a, &r, dest.path()).is_err(),
            "bad Web field {which}"
        );
        assert!(!marker(dest.path()));
    }
}

#[test]
fn video_export_web_independent_header_and_sample_rounding_accepts_one_checked_tick_only() {
    for adjust in [-1i32, 1] {
        let src = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let a = Archive::open(src.path()).unwrap();
        let (r, t, c) = video_fixture();
        let s = web_part(&a, src.path(), &r, &t, &c);
        rewrite(src.path(), &a, &r, &t, &s, |b| {
            let at = field(b, b"stts") + 12 + 2 * 8;
            b[at..at + 4].copy_from_slice(&((960 + adjust) as u32).to_be_bytes());
        });
        let e = export(&a, &r, dest.path()).unwrap();
        assert_eq!(e.timeline.outputs[0].duration_us, 100001);
        assert_eq!(e.timeline.outputs[0].frame_count, 3);
    }
}

#[test]
#[ignore = "Explicit replay of own retained mixed fixture only; copies bounded source files before any archive operation."]
fn video_export_owned_mixed_web_fixture_replay() {
    let source = PathBuf::from(
        std::env::var_os("LOCALTAKE_SCREEN_ORIGINAL_REPLAY_SOURCE").expect("own fixture root"),
    );
    let source = fs::canonicalize(source).unwrap();
    let work = fs::canonicalize(std::env::current_dir().unwrap().join("work")).unwrap();
    let relative = source.strip_prefix(&work).unwrap();
    assert!(
        relative
            .components()
            .next()
            .unwrap()
            .as_os_str()
            .to_str()
            .unwrap()
            .starts_with("screen-original-mixed-runtime-")
    );
    assert!(source.ends_with("native-host/native/original"));
    fn copy(source: &Path, target: &Path, count: &mut usize, total: &mut u64) {
        for entry in fs::read_dir(source).unwrap() {
            let p = entry.unwrap().path();
            let m = fs::symlink_metadata(&p).unwrap();
            assert!(!m.is_symlink());
            let to = target.join(p.file_name().unwrap());
            if m.is_dir() {
                fs::create_dir(&to).unwrap();
                copy(&p, &to, count, total);
            } else if !p.file_name().unwrap().to_str().unwrap().ends_with(".lock") {
                *count += 1;
                *total += m.len();
                assert!(
                    *count <= 1024 && *total <= 64 * 1024 * 1024 && m.len() <= 16 * 1024 * 1024
                );
                fs::copy(&p, &to).unwrap();
                assert_eq!(fs::read(&p).unwrap(), fs::read(&to).unwrap());
            }
        }
    }
    let src = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let (mut count, mut total) = (0, 0);
    copy(&source, src.path(), &mut count, &mut total);
    let a = Archive::open(src.path()).unwrap();
    let ids = fs::read_dir(src.path().join("local"))
        .unwrap()
        .filter_map(|e| Uuid::parse_str(e.unwrap().file_name().to_str().unwrap()).ok())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 1);
    let e = a
        .export_session(ids[0], dest.path(), &AtomicBool::new(false), |_| {})
        .unwrap();
    assert!(
        e.manifest.source_complete && e.manifest.roster_verified && !e.manifest.retirement_allowed
    );
    assert_eq!(e.manifest.participants.len(), 2);
    assert_eq!(
        e.manifest
            .participants
            .iter()
            .map(|p| p.media_files)
            .sum::<usize>(),
        6
    );
    assert_eq!(
        a.export_session(ids[0], dest.path(), &AtomicBool::new(false), |_| {})
            .unwrap()
            .manifest,
        e.manifest
    );
    println!(
        "Own copied production Web/native fixture: two complete participants, six published media files, repeat manifest stable; source files {count}/{total} bytes copied read-only."
    );
}
