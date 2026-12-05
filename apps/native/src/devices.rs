//! Read-only device inventory. Device identities stay in memory: neither room
//! snapshots, profile files nor diagnostic output contain them. No source opens.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};

#[cfg(windows)]
#[path = "devices/windows.rs"]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{endpoint_id, endpoint_name};

#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[path = "devices/macos.rs"]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::{default_output, output_info};

pub(crate) const MAX_PER_KIND: usize = 128;
pub(crate) const MAX_TEXT: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Input,
    Output,
    Camera,
}

impl Kind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Input => "Audioeingang",
            Self::Output => "Audioausgang",
            Self::Camera => "Kamera",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    Pcm,
    Float,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AudioFormat {
    pub(crate) channels: u16,
    pub(crate) sample_rate: u32,
    pub(crate) container_bits: u16,
    pub(crate) valid_bits: u16,
    pub(crate) sample: Sample,
}

impl std::fmt::Display for AudioFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sample = match self.sample {
            Sample::Pcm => "PCM",
            Sample::Float => "Float",
        };
        let channels = if self.channels == 1 {
            "Kanal"
        } else {
            "Kanäle"
        };
        write!(
            f,
            "{} Hz · {} {channels} · {sample} {} Bit",
            self.sample_rate, self.channels, self.container_bits
        )?;
        if self.valid_bits != self.container_bits {
            write!(f, " ({} gültig)", self.valid_bits)?;
        }
        Ok(())
    }
}

// Intentionally no Debug/Serialize: opaque endpoint and camera IDs are private.
pub(crate) struct Device {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) kind: Kind,
    pub(crate) is_default: bool,
    pub(crate) audio_format: Option<AudioFormat>,
    pub(crate) issue: Option<String>,
}

#[derive(Default)]
pub(crate) struct Inventory {
    pub(crate) devices: Vec<Device>,
    pub(crate) issues: Vec<String>,
}

impl Inventory {
    pub(crate) fn failure(message: impl Into<String>) -> Self {
        Self {
            devices: vec![],
            issues: vec![message.into()],
        }
    }
    pub(crate) fn push(&mut self, mut device: Device) -> Result<(), &'static str> {
        if device.id.is_empty() || device.id.encode_utf16().count() > MAX_TEXT {
            return Err("Gerätekennung fehlt oder ist zu lang.");
        }
        if self
            .devices
            .iter()
            .any(|d| d.kind == device.kind && d.id == device.id)
        {
            return Ok(());
        }
        if self.count(device.kind) >= MAX_PER_KIND {
            return Err("Zu viele Geräte; Geräteliste gekürzt.");
        }
        device.label = device
            .label
            .chars()
            .take(256)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if device.label.trim().is_empty() {
            device.label = device.kind.label().into();
        }
        self.devices.push(device);
        Ok(())
    }
    pub(crate) fn count(&self, kind: Kind) -> usize {
        self.devices.iter().filter(|d| d.kind == kind).count()
    }
    pub(crate) fn finish(&mut self) {
        self.devices
            .sort_by_cached_key(|d| (d.kind, !d.is_default, d.label.to_lowercase()));
    }
    pub(crate) fn summary(&self) -> String {
        let input = self.count(Kind::Input);
        let output = self.count(Kind::Output);
        let camera = self.count(Kind::Camera);
        let inputs = if input == 1 {
            "Audioeingang"
        } else {
            "Audioeingänge"
        };
        let outputs = if output == 1 {
            "Audioausgang"
        } else {
            "Audioausgänge"
        };
        let cameras = if camera == 1 { "Kamera" } else { "Kameras" };
        let counts = format!("{input} {inputs} · {output} {outputs} · {camera} {cameras}.");
        if self.issues.is_empty() && self.devices.iter().all(|d| d.issue.is_none()) {
            counts
        } else {
            format!("{counts} Liste unvollständig oder eingeschränkt; Hinweise unten.")
        }
    }
    pub(crate) fn rows(&self) -> Vec<String> {
        self.devices
            .iter()
            .map(|d| {
                let default = if d.is_default {
                    " · Systemstandard"
                } else {
                    ""
                };
                let detail = match d.kind {
                    Kind::Camera => "Kameraformate noch nicht geprüft.".into(),
                    _ => d
                        .audio_format
                        .map(|f| format!("Gemeldetes Audioformat: {f}"))
                        .unwrap_or_else(|| "Audioformat nicht bestätigt.".into()),
                };
                let issue = d.issue.as_deref().unwrap_or("");
                format!(
                    "{} · {}{default}\n{detail} {issue}",
                    d.kind.label(),
                    d.label
                )
            })
            .chain(self.issues.iter().cloned())
            .collect()
    }
}

/// Stored shared-mode endpoint format, not a list of supported capture formats
/// and not IAudioClient's internal processing/mix format. Parse bytes to avoid
/// unaligned access to packed WAVEFORMATEX/WAVEFORMATEXTENSIBLE structures.
pub(crate) fn parse_audio_format(bytes: &[u8]) -> Result<AudioFormat, &'static str> {
    const INVALID: &str = "Ungültiges Windows-Audioformat.";
    const UNSUPPORTED: &str = "Windows-Audioformat noch nicht unterstützt.";
    if !(18..=4096).contains(&bytes.len()) {
        return Err(INVALID);
    }
    let word = |i| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let dword = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    let (tag, channels, rate, average, align, bits, extra) = (
        word(0),
        word(2),
        dword(4),
        dword(8),
        word(12),
        word(14),
        word(16),
    );
    if 18 + usize::from(extra) > bytes.len()
        || !(1..=32).contains(&channels)
        || !(8000..=384000).contains(&rate)
        || bits == 0
        || bits > 64
        || bits % 8 != 0
    {
        return Err(INVALID);
    }
    let (sample, valid_bits) = match tag {
        1 => (Sample::Pcm, bits),
        3 => (Sample::Float, bits),
        0xfffe => {
            if extra < 22 {
                return Err(INVALID);
            }
            let valid = word(18);
            let mask = dword(20);
            if valid == 0 || valid > bits || (mask != 0 && mask.count_ones() != u32::from(channels))
            {
                return Err(INVALID);
            }
            if bytes[28..40] != [0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113] {
                return Err(UNSUPPORTED);
            }
            let sample = match dword(24) {
                1 => Sample::Pcm,
                3 => Sample::Float,
                _ => return Err(UNSUPPORTED),
            };
            (sample, valid)
        }
        _ => return Err(UNSUPPORTED),
    };
    if (sample == Sample::Float && (bits != 32 && bits != 64 || valid_bits != bits))
        || (sample == Sample::Pcm && ![8, 16, 24, 32, 64].contains(&bits))
    {
        return Err(UNSUPPORTED);
    }
    let expected_align = u32::from(channels) * u32::from(bits / 8);
    if u32::from(align) != expected_align
        || average != rate.checked_mul(expected_align).ok_or(INVALID)?
    {
        return Err(INVALID);
    }
    Ok(AudioFormat {
        channels,
        sample_rate: rate,
        container_bits: bits,
        valid_bits,
        sample,
    })
}

pub(crate) fn supported() -> bool {
    cfg!(any(windows, target_os = "android", target_os = "macos"))
}

pub(crate) fn source_selection_supported(kind: Kind) -> bool {
    match kind {
        Kind::Input => cfg!(any(windows, target_os = "android")),
        Kind::Camera => cfg!(windows),
        Kind::Output => false,
    }
}

pub(crate) fn query(stop: &AtomicBool) -> Inventory {
    #[cfg(windows)]
    {
        windows::query(stop, false)
    }
    #[cfg(target_os = "android")]
    {
        super::android_platform::inventory(stop)
    }
    #[cfg(target_os = "macos")]
    {
        macos::query(stop)
    }
    #[cfg(not(any(windows, target_os = "android", target_os = "macos")))]
    {
        let _ = stop;
        Inventory::failure("Die Geräteabfrage ist auf dieser Plattform noch nicht verfügbar.")
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn query_outputs(stop: &AtomicBool) -> Inventory {
    #[cfg(windows)]
    return windows::query(stop, true);
    #[cfg(target_os = "macos")]
    return macos::query_outputs(stop);
}

struct Running {
    stop: Arc<AtomicBool>,
    result: mpsc::Receiver<Inventory>,
    thread: JoinHandle<()>,
}

/// One owned query and one bounded result. Shutdown suppresses late delivery;
/// join still waits for the actual native call to finish, with no detach/abort.
#[derive(Default)]
pub(crate) struct QueryWorker {
    running: Option<Running>,
    closing: bool,
}

impl QueryWorker {
    pub(crate) fn start(&mut self) -> Result<bool, std::io::Error> {
        self.start_with(query)
    }
    pub(crate) fn start_with(
        &mut self,
        query: impl FnOnce(&AtomicBool) -> Inventory + Send + 'static,
    ) -> Result<bool, std::io::Error> {
        if self.closing || self.running.is_some() {
            return Ok(false);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("localtake-devices".into())
            .spawn(move || {
                let result = query(&cancelled);
                if !cancelled.load(Ordering::Acquire) {
                    let _ = tx.try_send(result);
                }
            })?;
        self.running = Some(Running {
            stop,
            result: rx,
            thread,
        });
        Ok(true)
    }
    pub(crate) fn poll(&mut self) -> Option<Inventory> {
        if !self.running.as_ref()?.thread.is_finished() {
            return None;
        }
        let running = self.running.take()?;
        let joined = running.thread.join();
        if self.closing {
            return None;
        }
        Some(if joined.is_err() {
            Inventory::failure("Die Geräteabfrage wurde unerwartet beendet.")
        } else {
            running
                .result
                .try_recv()
                .unwrap_or_else(|_| Inventory::failure("Die Geräteabfrage lieferte kein Ergebnis."))
        })
    }
    pub(crate) fn shutdown(&mut self) {
        self.closing = true;
        if let Some(running) = &self.running {
            running.stop.store(true, Ordering::Release);
        }
    }
    pub(crate) fn join(&mut self) {
        self.shutdown();
        if let Some(running) = self.running.take() {
            let _ = running.thread.join();
        }
    }
}
impl Drop for QueryWorker {
    fn drop(&mut self) {
        self.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{Barrier, Condvar, Mutex},
        time::{Duration, Instant},
    };

    fn format(tag: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let align = channels * (bits / 8);
        [
            tag.to_le_bytes().as_slice(),
            &channels.to_le_bytes(),
            &rate.to_le_bytes(),
            &(rate * u32::from(align)).to_le_bytes(),
            &align.to_le_bytes(),
            &bits.to_le_bytes(),
            &0u16.to_le_bytes(),
        ]
        .concat()
    }
    fn extended() -> Vec<u8> {
        let mut bytes = format(0xfffe, 2, 48000, 32);
        bytes[16..18].copy_from_slice(&22u16.to_le_bytes());
        bytes.extend(24u16.to_le_bytes());
        bytes.extend(3u32.to_le_bytes());
        bytes.extend([1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
        bytes
    }
    #[test]
    fn reads_pcm_float_and_extensible_valid_bits_without_alignment_assumptions() {
        assert_eq!(
            parse_audio_format(&format(1, 1, 44100, 16)).unwrap().sample,
            Sample::Pcm
        );
        assert_eq!(
            parse_audio_format(&format(3, 2, 48000, 32)).unwrap().sample,
            Sample::Float
        );
        let mut unaligned = vec![99];
        unaligned.extend(extended());
        let parsed = parse_audio_format(&unaligned[1..]).unwrap();
        assert_eq!(
            (
                parsed.channels,
                parsed.sample_rate,
                parsed.container_bits,
                parsed.valid_bits
            ),
            (2, 48000, 32, 24)
        );
    }
    #[test]
    fn rejects_truncated_corrupt_and_unsupported_formats() {
        let bytes = extended();
        for length in 0..bytes.len() {
            assert!(parse_audio_format(&bytes[..length]).is_err());
        }
        for (offset, value) in [(2, 0u16), (2, 33), (12, 7), (14, 15), (16, 65535), (18, 33)] {
            let mut changed = bytes.clone();
            changed[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
            assert!(parse_audio_format(&changed).is_err(), "offset {offset}");
        }
        for offset in [4, 8, 20, 24, 28, 39] {
            let mut changed = bytes.clone();
            changed[offset] ^= 1;
            assert!(parse_audio_format(&changed).is_err(), "offset {offset}");
        }
        assert!(parse_audio_format(&format(3, 2, 48000, 16)).is_err());
        assert!(parse_audio_format(&vec![0; 4097]).is_err());
    }
    #[test]
    fn inventory_bounds_deduplicates_and_keeps_identity_out_of_display() {
        let mut list = Inventory::default();
        let make = |id: String, default| Device {
            id,
            label: "Synthetic\nÄΩ 😀".into(),
            kind: Kind::Input,
            is_default: default,
            audio_format: None,
            issue: None,
        };
        list.push(make("private-id".into(), false)).unwrap();
        list.push(make("private-id".into(), false)).unwrap();
        for i in 1..MAX_PER_KIND {
            list.push(make(format!("private-id-{i}"), i == 1)).unwrap();
        }
        assert!(list.push(make("overflow".into(), false)).is_err());
        list.finish();
        assert!(list.devices[0].is_default);
        assert_eq!(list.count(Kind::Input), MAX_PER_KIND);
        let rows = list.rows().join("\n");
        assert!(!rows.contains("private-id"));
        assert!(rows.contains("Synthetic ÄΩ 😀"));
    }
    #[test]
    fn held_query_cannot_overlap_and_shutdown_waits_for_real_completion() {
        let entered = Arc::new(Barrier::new(2));
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let mut worker = QueryWorker::default();
        let (entry, held) = (entered.clone(), gate.clone());
        worker
            .start_with(move |stop| {
                entry.wait();
                let (lock, cv) = &*held;
                let mut ready = lock.lock().unwrap();
                while !*ready {
                    ready = cv.wait(ready).unwrap();
                }
                assert!(stop.load(Ordering::Acquire));
                Inventory::failure("late result")
            })
            .unwrap();
        entered.wait();
        assert!(
            !worker
                .start_with(|_| panic!("must not start a second query"))
                .unwrap()
        );
        worker.shutdown();
        assert!(worker.poll().is_none());
        let (done, finished) = mpsc::channel();
        let joiner = thread::spawn(move || {
            worker.join();
            assert!(worker.poll().is_none());
            assert!(!worker.start_with(|_| panic!("closed")).unwrap());
            done.send(()).unwrap();
        });
        assert!(finished.recv_timeout(Duration::from_millis(30)).is_err());
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_one();
        finished.recv_timeout(Duration::from_secs(2)).unwrap();
        joiner.join().unwrap();
    }
    #[test]
    fn completed_query_can_refresh_and_panics_become_an_error() {
        fn poll(worker: &mut QueryWorker) -> Inventory {
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                if let Some(result) = worker.poll() {
                    return result;
                }
                assert!(Instant::now() < until);
                thread::sleep(Duration::from_millis(1));
            }
        }
        let mut worker = QueryWorker::default();
        for _ in 0..2 {
            assert!(worker.start_with(|_| Inventory::default()).unwrap());
            assert!(poll(&mut worker).issues.is_empty());
        }
        worker
            .start_with(|_| panic!("synthetic worker failure"))
            .unwrap();
        assert_eq!(poll(&mut worker).issues.len(), 1);
    }
}
