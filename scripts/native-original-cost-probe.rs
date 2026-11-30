//! Separate synthetic NativeActivity fixture, never part of the product APK.
//! No permission, sensor, network, user path or command input. Three finite
//! two-second WAVs through the real Archive API; actual owner joins on destroy.
use localtake_native_core::{
    original_profiling::{PHASES, Profile},
    originals::{Archive, Clock, Codec, Kind, Recording, Track},
};
use serde_json::json;
use std::{
    ffi::{CStr, c_void},
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::Mutex,
    thread::JoinHandle,
    time::Instant,
};
use uuid::Uuid;

struct Owner {
    thread: JoinHandle<()>,
    run: PathBuf,
}
static OWNER: Mutex<Option<Owner>> = Mutex::new(None);
const VARIANT: &str = env!("LOCALTAKE_COST_VARIANT");
fn write_new(path: PathBuf, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
fn execute(root: &std::path::Path) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let archive_root = root.join("archive");
    fs::create_dir(&archive_root)?;
    let archive = Archive::open(&archive_root)?;
    let track_id = Uuid::parse_str("33333333-3333-4333-8333-333333333333")?;
    let recording = Recording {
        format_version: 1,
        recording_id: Uuid::parse_str("11111111-1111-4111-8111-111111111111")?,
        participant_id: Uuid::parse_str("22222222-2222-4222-8222-222222222222")?,
        participant_name: "Synthetic storage cost".into(),
        created_at: "2026-11-06T00:00:00.000Z".into(),
        app_version: "original-cost-probe".into(),
        track_ids: vec![track_id],
        room_id: None,
        session_name: None,
        session_started_at: None,
        purpose: Some("recording".into()),
    };
    let track = Track {
        format_version: 1,
        track_id,
        epoch_id: Uuid::parse_str("44444444-4444-4444-8444-444444444444")?,
        label: "Synthetic F32 stereo".into(),
        kind: Kind::Audio,
        codec: Codec::PcmF32,
        width: None,
        height: None,
        frame_rate: None,
        bitrate: None,
        sample_rate: Some(48000),
        channels: Some(2),
        local_start_ms: 0.,
        clock: Clock {
            id: Uuid::parse_str("55555555-5555-4555-8555-555555555555")?,
            epoch: "synthetic-cost-clock".into(),
            local_ms: 0.,
            offset_ms: 0.,
            drift: 1.,
            uncertainty_ms: 0.,
            samples: 8,
        },
        settings: Default::default(),
    };
    // The same exactly representable values and packet boundaries in every
    // variant; generation is outside all reported write/finalization times.
    let pcm = (0..96000)
        .flat_map(|frame| {
            let v = ((frame % 257) as i32 - 128) as f32 / 256.;
            [v, -v * 0.5]
        })
        .collect::<Vec<_>>();
    let lease = archive.capture_lease(&recording)?;
    let mut segments = Vec::new();
    for sequence in 0..3 {
        let open_at = Instant::now();
        let mut writer =
            archive.audio(&recording, &track, sequence, u64::from(sequence) * 96000)?;
        let open_us = open_at.elapsed().as_micros();
        let write_at = Instant::now();
        for block in pcm.chunks(2048) {
            writer.samples(block)?;
        }
        let write_us = write_at.elapsed().as_micros();
        let profile = Profile::begin().ok_or("profile already active")?;
        let finish_at = Instant::now();
        let mut stages = Vec::new();
        let segment = writer.finish(|stage| stages.push(format!("{stage:?}")))?;
        let finish_us = finish_at.elapsed().as_micros();
        let costs = profile.finish();
        segments.push(json!({"segment":segment,"openUs":open_us,"writeUs":write_us,"finishUs":finish_us,"costs":costs,"stages":stages}));
    }
    drop(lease);
    Ok(
        json!({"ok":true,"formatVersion":1,"variant":VARIANT,"syntheticOnly":true,
        "capture":false,"recording":recording,"track":track,"phases":PHASES,
        "segments":segments,"sampleRate":48000,"channels":2,"framesPerSegment":96000,
        "completeTakeClaim":false,"optimizedReleasePerformanceClaim":false}),
    )
}
unsafe extern "C" fn destroy(_: *mut ndk_sys::ANativeActivity) {
    if let Ok(mut owner) = OWNER.lock() {
        if let Some(owner) = owner.take() {
            if owner.thread.join().is_ok() {
                let _ = write_new(owner.run.join("joined"), b"joined\n");
            }
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ANativeActivity_onCreate(
    activity: *mut ndk_sys::ANativeActivity,
    _: *mut c_void,
    _: usize,
) {
    if activity.is_null() {
        return;
    }
    // Only Android's own private files directory for this fixture package.
    let path = unsafe { (*activity).internalDataPath };
    if path.is_null() {
        return;
    }
    let Ok(path) = unsafe { CStr::from_ptr(path) }.to_str() else {
        return;
    };
    let root = PathBuf::from(path);
    if !root.starts_with("/data/user/0/org.localtake.originalcost")
        && !root.starts_with("/data/data/org.localtake.originalcost")
    {
        return;
    }
    let Ok(mut owner) = OWNER.lock() else {
        return;
    };
    if owner.is_some() {
        return;
    }
    unsafe {
        (*(*activity).callbacks).onDestroy = Some(destroy);
    }
    let activity_address = activity as usize;
    let run = root.join(format!("cost-{}", Uuid::new_v4()));
    let joined_run = run.clone();
    *owner = std::thread::Builder::new()
        .name("synthetic-original-cost".into())
        .spawn(move || {
            if fs::create_dir(&run).is_ok() {
                let outcome = std::panic::catch_unwind(|| execute(&run));
                let value = match outcome {
                    Ok(Ok(value)) => value,
                    Ok(Err(error)) => {
                        json!({"ok":false,"variant":VARIANT,"error":error.to_string()})
                    }
                    Err(_) => json!({"ok":false,"variant":VARIANT,"error":"synthetic probe panic"}),
                };
                if let Ok(bytes) = serde_json::to_vec(&value) {
                    if write_new(run.join("result.json"), &bytes).is_ok() {
                        let _ = write_new(run.join("complete"), b"complete\n");
                    }
                }
            }
            // NDK posts this request to the main thread. onDestroy joins this
            // actual owner before Android releases the Activity structure.
            unsafe {
                ndk_sys::ANativeActivity_finish(activity_address as *mut _);
            }
        })
        .ok()
        .map(|thread| Owner {
            thread,
            run: joined_run,
        });
    if owner.is_none() {
        unsafe {
            ndk_sys::ANativeActivity_finish(activity);
        }
    }
}
