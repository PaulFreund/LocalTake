//! Normal UI retry callbacks reach the actual shared live worker; codec/SDK fake.
use super::*;
use crate::live_camera::{Worker, codec::Test};
use crate::video_encoder;
struct Release(Test);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.hold_push(false);
        self.0.hold_drop(false);
    }
}
#[test]
fn normal_android_pause_and_resume_recreate_failed_live_without_changing_original_authority() {
    ui_test(|clock| {
        let f = Fixture::new(clock);
        let _devices = device_ui::bind_with_selection(&f.app, f.selection.clone());
        let (scope, channel, screen) = super::live_tests::room(&f);
        let settings = video_encoder::Settings {
            width: 16,
            height: 16,
            rate_num: 30,
            rate_den: 1,
            bitrate: 8_000_000,
        };
        let codec = Test::default();
        codec.fail_push(true);
        let (mut worker, input) =
            Worker::spawn_screen_test(screen.clone(), settings, channel.origin(), codec.clone())
                .unwrap();
        let _release = Release(codec.clone());
        let bytes = vec![128; settings.frame_bytes().unwrap()];
        input.frame(settings, 1, &bytes);
        std::thread::sleep(Duration::from_millis(75));
        input.frame(settings, 2, &bytes);
        f.clock.until(|| !screen.state().error.is_empty());
        assert!(channel.ready());
        assert!(!f.lease().closing());
        let old = screen.capture_revision().unwrap();
        f.app.invoke_toggle_screen_live();
        assert!(!screen.state().enabled);
        codec.fail_push(false);
        f.app.invoke_toggle_screen_live();
        assert!(screen.state().enabled);
        assert_ne!(screen.capture_revision(), Some(old));
        input.frame(settings, 3, &bytes);
        std::thread::sleep(Duration::from_millis(75));
        input.frame(settings, 4, &bytes);
        f.clock.until(|| screen.state().active);
        assert!(screen.state().error.is_empty());
        assert_eq!(codec.snapshot().attempts, 2);
        assert!(f.app.get_screen_live_requested());
        assert!(channel.ready());
        assert!(
            f.activity.probe.count("qualified") >= 1,
            "room Live now starts the idle SDK consumer"
        );
        f.app.invoke_choose_screen_live(false);
        assert!(!screen.state().enabled);
        assert!(channel.ready());
        assert!(!f.lease().closing());
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(worker.close());
        assert_eq!(codec.snapshot().created, codec.snapshot().drops);
        super::live_tests::close(&f, scope);
    });
}
