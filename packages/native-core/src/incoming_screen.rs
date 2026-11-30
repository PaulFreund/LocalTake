//! Distinct room-owned Screen reception capability. Shares bounded disposable
//! video mechanics with camera reception, never its feed instance or slot.
#[derive(Clone, Default)]
pub struct Screen(crate::incoming_video::Video);
impl Screen {
    pub fn available() -> Self {
        Self(crate::incoming_video::Video::available())
    }
    pub(crate) fn feed(&self) -> crate::incoming_video::Video {
        self.0.clone()
    }
}
impl std::ops::Deref for Screen {
    type Target = crate::incoming_video::Video;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::incoming_video::{Frame, Unit, Video};
    use std::time::Instant;
    use uuid::Uuid;
    fn unit() -> Unit {
        Unit {
            timestamp: 1,
            key: true,
            received: Instant::now(),
            sender_time: None,
            bytes: vec![1],
        }
    }
    #[test]
    fn screen_and_camera_revisions_rows_replacement_and_retirement_are_independent() {
        assert!(!Screen::default().offered());
        let screen = Screen::available();
        let camera = Video::available();
        let peer = Uuid::new_v4();
        let old = screen.source(peer).unwrap();
        let cam = camera.source(peer).unwrap();
        assert!(old.submit(0, unit()) && cam.submit(0, unit()));
        let batch = screen.take(0).unwrap().pop().unwrap();
        screen.set_enabled(false);
        screen.set_enabled(true);
        screen.publish(
            peer,
            batch.stream,
            0,
            batch.epoch,
            Frame {
                width: 16,
                height: 16,
                rgb: vec![1; 768],
                monochrome: false,
                timing: None,
                presentation: None,
            },
        );
        assert!(screen.state().rows[0].frame.is_none());
        assert_eq!(camera.state().revision, 0);
        assert!(camera.state().enabled);
        assert!(camera.take(0).unwrap()[0].unit.is_some());
        let next = screen.source(peer).unwrap();
        drop(old);
        assert!(next.submit(screen.state().revision, unit()));
        screen.close();
        assert!(screen.state().rows.is_empty() && screen.state().closed);
        assert!(camera.state().enabled && camera.state().rows.len() == 1);
        camera.close();
    }
    #[tokio::test]
    async fn port_signals_audio_camera_screen_before_a_cancelled_join_and_awaits_all_owners() {
        let screen = Screen::available();
        let video = Video::available();
        let (release, held) = tokio::sync::oneshot::channel();
        let (screen_done, done) = tokio::sync::oneshot::channel();
        let mut port = crate::playback::Port::spawn(Default::default(), |_, mut stop| async move {
            stop.wait_for(|v| *v).await.ok();
            held.await.ok();
        })
        .with_video(video.clone(), |v, mut stop| async move {
            stop.wait_for(|v| *v).await.ok();
            assert!(v.state().closed);
        })
        .with_screen(screen.clone(), |s, mut stop| async move {
            stop.wait_for(|v| *v).await.ok();
            assert!(s.state().closed);
            screen_done.send(()).ok();
        });
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), port.close())
                .await
                .is_err()
        );
        assert!(screen.state().closed && video.state().closed);
        done.await.unwrap();
        release.send(()).unwrap();
        port.close().await.unwrap();
    }
}
