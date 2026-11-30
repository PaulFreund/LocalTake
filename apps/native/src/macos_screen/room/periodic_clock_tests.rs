//! Real coordinator/SessionClock, normal recorder factory and real file owner;
//! only OS pixels/picker and the codec are synthetic. No window/sensor opens.
use super::*;
use localtake_native_core::originals::ClockObservation;

fn observations(dir: &Path) -> Vec<ClockObservation> {
    let events = dir.join("events");
    if !events.is_dir() {
        return vec![];
    }
    fs::read_dir(events)
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter_map(|p| serde_json::from_slice(&fs::read(p).unwrap()).ok())
        .collect()
}

#[test]
fn periodic_clock_runtime_reaches_native_owner_and_exports_later_segments_with_exact_witnesses() {
    pump::headless(|clock| {
        let mut room = Connected::new(true);
        let (main, platform, lease) = room.setup(false);
        let codec = Factory::new(settings());
        codec.periodic_idr();
        let (_, channel) = room.arm(&main, &codec);
        let id = room.prepare(&channel, clock);
        platform.complete(0, Ok(()));
        room.recording(&codec, &platform, 0, clock);
        let began = Instant::now();
        // Real room-clock probes/heartbeat must progress. Accelerating only
        // the Slint service clock would not exercise periodic measurements.
        while began.elapsed() < Duration::from_secs(21) {
            let _ = platform.probe(0).emit([10, 20, 30, 255], Color::Srgb);
            clock.step(Duration::from_millis(25));
            thread::sleep(Duration::from_millis(25));
        }
        let actual_seconds = began.elapsed().as_secs_f64();
        room.stop(id, &channel, clock);
        let observed = observations(&room.directory(id));
        assert!(
            observed.len() >= 2,
            "actual periodic observations: {}",
            observed.len()
        );
        let completion = room.completion(id);
        assert_eq!(completion.sources[0].state, SourceState::Saved);
        assert!(completion.issues.is_empty(), "{:?}", completion.issues);
        room.send(Command::Disconnect);
        clock.until(|| !room.leased());
        // Disconnect retains the selected archive for offline work. End this
        // fixture's actual Core/server owner before reopening its file lease.
        room.send(Command::Shutdown);
        clock.until(|| room.worker.as_ref().unwrap().is_finished());
        room.worker.take().unwrap().join().unwrap();
        assert!(lease.closed());
        let archive_root = room.root.path().join("archive");
        let source_before = take_bytes(&archive_root);
        let modified_before: BTreeMap<_, _> = source_before
            .keys()
            .map(|p| {
                (
                    p.clone(),
                    fs::metadata(archive_root.join(p))
                        .unwrap()
                        .modified()
                        .unwrap(),
                )
            })
            .collect();
        let archive = Archive::open(&archive_root).unwrap();
        let report = archive
            .scan(id, room.saved.credentials.participant_id)
            .unwrap();
        assert!(report.complete, "{:?}", report.issues);
        let track = &report.tracks[0];
        assert!(observed.iter().all(|e| e.recording_id == id
            && e.participant_id == report.recording.participant_id
            && e.track_id == track.track_id
            && e.epoch_id == track.epoch_id
            && e.anchor_clock_id == track.clock.id));
        assert!(
            report
                .segments
                .iter()
                .all(|s| s.clock_mapping_id == track.clock.id)
        );
        let destination = room.root.path().join("export");
        fs::create_dir(&destination).unwrap();
        let output = archive
            .export_session(id, &destination, &AtomicBool::new(false), |_| {})
            .unwrap();
        let evidence = output.manifest.clock_evidence.as_ref().unwrap();
        let supplementary = evidence
            .segments
            .iter()
            .filter(|s| s.observation.is_some())
            .count();
        assert!(
            supplementary > 0,
            "the later intervals must exercise the bound fallback"
        );
        assert_eq!(evidence.format_version, 2);
        assert!(evidence.all_segments_mapped);
        assert_eq!(evidence.unmapped_segments, 0);
        assert_eq!(evidence.mapped_segments, report.segments.len());
        assert_eq!(evidence.policy.projection_radius_ms, 15_000.);
        assert!(
            !evidence.policy.sample_freshness_verified
                && !evidence.policy.input_latency_calibrated
                && !evidence.policy.drift_correction_applied
        );
        assert!(!output.manifest.timeline_aligned && !output.manifest.retirement_allowed);
        let package = output.manifest.participants[0].package.as_ref().unwrap();
        let child: localtake_native_core::originals::RecordingExportManifest =
            serde_json::from_slice(&fs::read(output.directory.join(&package.file)).unwrap())
                .unwrap();
        for segment in &evidence.segments {
            assert_eq!(segment.clock_mapping_id, track.clock.id);
            if let Some(witness) = &segment.observation {
                let copied = child
                    .metadata
                    .iter()
                    .find(|m| m.path == witness.metadata_path)
                    .unwrap();
                assert!(copied.valid);
                let Some(localtake_native_core::originals::StructuredMetadata::Event(event)) =
                    &copied.parsed
                else {
                    panic!("missing copied witness")
                };
                let observation: ClockObservation = serde_json::from_value(event.clone()).unwrap();
                assert_eq!(observation.mapping_id, witness.clock_mapping_id);
                assert!(observed.contains(&observation));
            }
        }
        // The reader we reopened also holds archive.lock. Its real return/drop
        // precedes the second independent byte/mtime inventory.
        drop(archive);
        assert_eq!(take_bytes(&archive_root), source_before);
        for (path, modified) in modified_before {
            assert_eq!(
                fs::metadata(archive_root.join(path))
                    .unwrap()
                    .modified()
                    .unwrap(),
                modified
            );
        }
        println!(
            "{}",
            serde_json::json!({"periodicClockRuntime":{"syntheticOsAndCodecOnly":true,"realCoordinatorClockAndNormalFactory":true,"actualSeconds":actual_seconds,"observations":observed.len(),"segments":report.segments.len(),"mapped":evidence.mapped_segments,"supplementary":supplementary,"unmapped":evidence.unmapped_segments,"projectionRadiusMs":evidence.policy.projection_radius_ms,"originalBytesAndMtimesUnchanged":true,"noAlignmentOrRetirementUpgrade":true}})
        );
        room.unchanged();
        assert!(!room.choices.lock().unwrap().locked());
        assert!(room.choices.lock().unwrap().macos_screen_origin().is_none());
        pump::end(main, clock);
    });
}
