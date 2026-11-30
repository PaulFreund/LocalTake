use super::super::super::media_take::tests::{plans, prepared_plan, start_plan};
use super::super::{
    Source, State,
    timeline::{
        DISCONTINUITY, SILENT, TIMESTAMP_ERROR,
        tests::{first_at, float_format, writer},
    },
};
use super::*;
use ::windows::{
    Win32::Media::Audio::{
        AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT,
        AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, IAudioCaptureClient_Impl,
    },
    core::{HRESULT, implement},
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use tokio::sync::watch;

struct Data {
    bytes: Vec<u8>,
    frames: u32,
    flags: u32,
    position: u64,
    qpc: u64,
    null: bool,
}
struct FakeState {
    packets: Mutex<VecDeque<Data>>,
    borrowed: Mutex<Option<Data>>,
    released: Mutex<Vec<u32>>,
    thread: std::thread::ThreadId,
    fail_release: bool,
}
#[implement(IAudioCaptureClient)]
struct FakeCapture(Arc<FakeState>);
impl IAudioCaptureClient_Impl for FakeCapture_Impl {
    fn GetNextPacketSize(&self) -> ::windows::core::Result<u32> {
        assert_eq!(self.0.thread, std::thread::current().id());
        assert!(self.0.borrowed.lock().unwrap().is_none());
        Ok(self
            .0
            .packets
            .lock()
            .unwrap()
            .front()
            .map_or(0, |p| p.frames))
    }
    fn GetBuffer(
        &self,
        data: *mut *mut u8,
        frames: *mut u32,
        flags: *mut u32,
        position: *mut u64,
        qpc: *mut u64,
    ) -> ::windows::core::Result<()> {
        assert_eq!(self.0.thread, std::thread::current().id());
        let mut borrowed = self.0.borrowed.lock().unwrap();
        assert!(borrowed.is_none());
        *borrowed = self.0.packets.lock().unwrap().pop_front();
        let packet = borrowed.as_ref().unwrap();
        unsafe {
            *data = if packet.null {
                std::ptr::null_mut()
            } else {
                packet.bytes.as_ptr().cast_mut()
            };
            *frames = packet.frames;
            *flags = packet.flags;
            *position = packet.position;
            *qpc = packet.qpc;
        }
        Ok(())
    }
    fn ReleaseBuffer(&self, frames: u32) -> ::windows::core::Result<()> {
        assert_eq!(self.0.thread, std::thread::current().id());
        let packet = self.0.borrowed.lock().unwrap().take().unwrap();
        assert_eq!(frames, packet.frames);
        self.0.released.lock().unwrap().push(frames);
        if self.0.fail_release {
            Err(::windows::core::Error::from_hresult(HRESULT(
                0x80004005u32 as i32,
            )))
        } else {
            Ok(())
        }
    }
}
#[tokio::test(flavor = "current_thread")]
async fn real_com_buffer_contract_releases_on_timestamp_pcm_pointer_and_release_errors() {
    assert_eq!(
        DISCONTINUITY,
        AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32
    );
    assert_eq!(SILENT, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
    assert_eq!(
        TIMESTAMP_ERROR,
        AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32
    );
    let format = float_format(48000, 1);
    for mode in 0..6 {
        let (clock, plan, wire) = prepared_plan();
        let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
        // Do not spend the Start deadline on durable fixture preparation.
        let (start, _) = start_plan(&clock, &plan, wire);
        take.start(start.clone()).unwrap();
        let at = first_at(&start, format);
        let qpc = 8_000_000_000;
        let timeline = Timeline::new(
            start,
            format,
            Correlation::new(plan.origin(), at, qpc, at).unwrap(),
        )
        .unwrap();
        let state = Arc::new(FakeState {
            packets: Mutex::new(VecDeque::from([Data {
                bytes: vec![if mode == 2 { f32::NAN } else { 0.25 }; 480]
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect(),
                frames: 480,
                flags: match mode {
                    1 => TIMESTAMP_ERROR,
                    4 => SILENT,
                    _ => DISCONTINUITY,
                },
                position: 54321,
                qpc,
                null: mode == 3 || mode == 4,
            }])),
            borrowed: Mutex::new(None),
            released: Mutex::new(vec![]),
            thread: std::thread::current().id(),
            fail_release: mode == 5,
        });
        let capture: IAudioCaptureClient = FakeCapture(state.clone()).into();
        let mut feed = Feed::Recording(timeline, samples);
        let result = drain(&capture, format, 480, &mut feed, || at);
        assert_eq!(*state.released.lock().unwrap(), [480]);
        assert!(state.borrowed.lock().unwrap().is_none());
        assert!(state.packets.lock().unwrap().is_empty());
        match mode {
            0 | 4 => assert_eq!(result, Ok(480)),
            1 => assert_eq!(result, Err(Error::Timestamp)),
            2 | 3 => assert_eq!(result, Err(Error::Input)),
            _ => assert_eq!(
                result,
                Err(Error::Platform(
                    "Audiopaket freigeben",
                    0x80004005u32 as i32
                ))
            ),
        }
        let report = take.close(None).await.unwrap();
        assert_eq!(
            report.segments.len(),
            if [0, 4, 5].contains(&mode) { 1 } else { 0 }
        );
        assert!(!report.complete);
    }
}
#[tokio::test(flavor = "current_thread")]
async fn source_shutdown_wakes_the_actual_windows_event_wait_without_polling() {
    let (_, plan, start, _) = plans();
    assert!(correlation(plan.origin()).is_ok());
    let format = float_format(48000, 1);
    let (_root, _archive, mut take, samples) = writer(plan.clone(), format).await;
    let (observed, mut observation) = watch::channel(false);
    let (mut source, mut state) = Source::spawn(plan, move |control| {
        let event = Event::new(false)?;
        control.prepared(format)?;
        if control.wait_start().is_some() {
            control.running()?;
            observed.send_replace(true);
            assert!(!wait_audio(&control, &event, 30_000)?);
        }
        Ok(())
    })
    .unwrap();
    state
        .wait_for(|s| matches!(s, State::Prepared(_)))
        .await
        .unwrap();
    source.start(start, samples).unwrap();
    observation.wait_for(|s| *s).await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), source.close())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(*state.borrow(), State::Ended(Ok(())));
    take.close(None).await.unwrap();
}
